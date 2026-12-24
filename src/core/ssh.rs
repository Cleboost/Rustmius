use crate::storage::known_hosts::{
    HostKeyCheckResult, KnownHostEntry, extract_key_info, upsert_os_known_host, verify_host_key,
};
use crate::storage::{AuthMethod, Host, OsKind};
use anyhow::{Context, Result};
use russh::client::{self, Handle};
use russh::keys::{PrivateKeyWithHashAlg, load_secret_key};
use russh::{ChannelMsg, Disconnect};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug)]
pub enum SshCommand {
    Data(Vec<u8>),
    Resize { cols: u32, rows: u32 },
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyDecision {
    TrustAndSave,
    AllowOnce,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct HostKeyPrompt {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub public_key_b64: String,
    pub fingerprint_sha256: String,
    pub status: HostKeyCheckResult,
}

#[derive(Debug, Clone)]
pub enum CredentialKind {
    Password,
    KeyPassphrase { key_path: String },
}

#[derive(Debug, Clone)]
pub struct CredentialPrompt {
    pub host: String,
    pub username: String,
    pub kind: CredentialKind,
}

#[derive(Debug)]
pub enum SshEvent {
    Connected,
    OsDetected(OsKind),
    Output(Vec<u8>),
    ExitStatus(u32),
    Error(String),
    Closed,
    HostKeyVerification(
        HostKeyPrompt,
        Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<HostKeyDecision>>>>,
    ),
    CredentialPrompt(
        CredentialPrompt,
        Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<Option<String>>>>>,
    ),
}

const SSH_EVENT_CHANNEL_CAPACITY: usize = 256;
const REPAINT_COALESCE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(8);

pub struct SshSession {
    pub cmd_tx: mpsc::UnboundedSender<SshCommand>,
    pub evt_rx: mpsc::Receiver<SshEvent>,
    pub(crate) abort_handle: tokio::task::AbortHandle,
}

impl SshSession {
    pub fn abort(&self) {
        self.abort_handle.abort();
    }
}

pub(crate) struct ClientHandler {
    host: String,
    port: u16,
    vault_known_hosts: Vec<KnownHostEntry>,
    evt_tx: mpsc::Sender<SshEvent>,
    ctx: egui::Context,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let status = verify_host_key(
            &self.host,
            self.port,
            server_public_key,
            &self.vault_known_hosts,
        );
        if matches!(status, HostKeyCheckResult::Trusted) {
            return Ok(true);
        }

        let (algorithm, public_key_b64, fingerprint_sha256) = extract_key_info(server_public_key);
        let prompt = HostKeyPrompt {
            host: self.host.clone(),
            port: self.port,
            algorithm: algorithm.clone(),
            public_key_b64: public_key_b64.clone(),
            fingerprint_sha256,
            status,
        };

        let (tx, rx) = tokio::sync::oneshot::channel();
        let reply = Arc::new(std::sync::Mutex::new(Some(tx)));
        if self
            .evt_tx
            .send(SshEvent::HostKeyVerification(prompt, reply))
            .await
            .is_err()
        {
            return Ok(false);
        }
        self.ctx.request_repaint();

        match rx.await {
            Ok(HostKeyDecision::TrustAndSave) => {
                if let Err(err) =
                    upsert_os_known_host(&self.host, self.port, &algorithm, &public_key_b64)
                {
                    tracing::warn!("Failed to update ~/.ssh/known_hosts: {err:#}");
                }
                Ok(true)
            }
            Ok(HostKeyDecision::AllowOnce) => Ok(true),
            Ok(HostKeyDecision::Cancel) | Err(_) => Ok(false),
        }
    }
}

pub fn spawn_ssh_session(
    rt: &tokio::runtime::Handle,
    host: Host,
    cols: u32,
    rows: u32,
    vault_known_hosts: Vec<KnownHostEntry>,
    keychain_key: Option<crate::storage::keychain::SshKeyEntry>,
    ctx: egui::Context,
) -> SshSession {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (evt_tx, evt_rx) = mpsc::channel(SSH_EVENT_CHANNEL_CAPACITY);

    let join_handle = rt.spawn(async move {
        if let Err(err) = run_ssh(
            host,
            cols,
            rows,
            vault_known_hosts,
            keychain_key,
            cmd_rx,
            evt_tx.clone(),
            ctx.clone(),
        )
        .await
        {
            let _ = evt_tx.send(SshEvent::Error(format!("{err:#}"))).await;
            ctx.request_repaint();
        }
        let _ = evt_tx.send(SshEvent::Closed).await;
        ctx.request_repaint();
    });

    SshSession {
        cmd_tx,
        evt_rx,
        abort_handle: join_handle.abort_handle(),
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/")
        && let Some(dirs) = directories::UserDirs::new()
    {
        return dirs.home_dir().join(stripped);
    }
    PathBuf::from(path)
}

async fn try_agent_auth<S>(
    session: &mut Handle<ClientHandler>,
    username: &str,
    agent: &mut russh::keys::agent::client::AgentClient<S>,
) -> Result<bool>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let Ok(identities) = agent.request_identities().await else {
        return Ok(false);
    };
    let hash_alg = session.best_supported_rsa_hash().await?.flatten();
    for pubkey in identities {
        if let Ok(res) = session
            .authenticate_publickey_with(
                username,
                pubkey.public_key().into_owned(),
                hash_alg,
                agent,
            )
            .await
            && res.success()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn needs_password_prompt(password: Option<&str>) -> bool {
    password.is_none_or(|p| p.is_empty())
}

async fn request_credential(
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &egui::Context,
    prompt: CredentialPrompt,
) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let reply = Arc::new(std::sync::Mutex::new(Some(tx)));
    if evt_tx
        .send(SshEvent::CredentialPrompt(prompt, reply))
        .await
        .is_err()
    {
        return None;
    }
    ctx.request_repaint();
    rx.await.ok().flatten()
}

async fn load_key_with_passphrase(
    key_path: &std::path::Path,
    host: &Host,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &egui::Context,
) -> Result<russh::keys::PrivateKey> {
    match load_secret_key(key_path, None) {
        Ok(k) => Ok(k),
        Err(first_err) => {
            let msg = first_err.to_string().to_ascii_lowercase();
            let looks_encrypted =
                msg.contains("passphrase") || msg.contains("encrypted") || msg.contains("decrypt");
            if !looks_encrypted {
                return Err(first_err)
                    .with_context(|| format!("Failed to load private key {}", key_path.display()));
            }
            let prompt = CredentialPrompt {
                host: host.hostname.clone(),
                username: host.username.clone(),
                kind: CredentialKind::KeyPassphrase {
                    key_path: key_path.display().to_string(),
                },
            };
            let Some(passphrase) = request_credential(evt_tx, ctx, prompt).await else {
                anyhow::bail!("Passphrase prompt cancelled for {}", key_path.display());
            };
            load_secret_key(key_path, Some(&passphrase))
                .with_context(|| format!("Failed to decrypt private key {}", key_path.display()))
        }
    }
}

async fn authenticate(
    session: &mut Handle<ClientHandler>,
    host: &Host,
    keychain_key: Option<&crate::storage::keychain::SshKeyEntry>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &egui::Context,
) -> Result<bool> {
    match &host.auth {
        AuthMethod::Password => {
            let password = if needs_password_prompt(host.password.as_deref()) {
                let prompt = CredentialPrompt {
                    host: host.hostname.clone(),
                    username: host.username.clone(),
                    kind: CredentialKind::Password,
                };
                let Some(pw) = request_credential(evt_tx, ctx, prompt).await else {
                    return Ok(false);
                };
                pw
            } else {
                host.password.clone().unwrap_or_default()
            };
            let res = session
                .authenticate_password(&host.username, &password)
                .await?;
            Ok(res.success())
        }
        AuthMethod::PrivateKey { path } => {
            let key_path = expand_tilde(path);
            let key_pair = load_key_with_passphrase(&key_path, host, evt_tx, ctx).await?;
            let res = session
                .authenticate_publickey(
                    &host.username,
                    PrivateKeyWithHashAlg::new(
                        Arc::new(key_pair),
                        session.best_supported_rsa_hash().await?.flatten(),
                    ),
                )
                .await?;
            Ok(res.success())
        }
        AuthMethod::Keychain { key_id } => {
            let Some(entry) = keychain_key else {
                return Err(anyhow::anyhow!("Keychain key {key_id} not found in vault"));
            };
            let key_pair = match crate::storage::keychain::decode_keychain_secret_key(
                &entry.private_key_pem,
                entry.passphrase.as_deref(),
            ) {
                Ok(k) => k,
                Err(_) => {
                    let prompt = CredentialPrompt {
                        host: host.hostname.clone(),
                        username: host.username.clone(),
                        kind: CredentialKind::KeyPassphrase {
                            key_path: entry.display_label().to_string(),
                        },
                    };
                    let Some(pw) = request_credential(evt_tx, ctx, prompt).await else {
                        return Ok(false);
                    };
                    crate::storage::keychain::decode_keychain_secret_key(
                        &entry.private_key_pem,
                        Some(&pw),
                    )?
                }
            };
            let res = session
                .authenticate_publickey(
                    &host.username,
                    PrivateKeyWithHashAlg::new(
                        Arc::new(key_pair),
                        session.best_supported_rsa_hash().await?.flatten(),
                    ),
                )
                .await?;
            Ok(res.success())
        }
        AuthMethod::Agent => {
            // 1. Try system SSH agent (SSH_AUTH_SOCK) then Bitwarden SSH agent socket (Unix only)
            #[cfg(unix)]
            {
                if let Ok(mut agent) = russh::keys::agent::client::AgentClient::connect_env().await
                    && try_agent_auth(session, &host.username, &mut agent).await?
                {
                    return Ok(true);
                }
                let bw_sock = expand_tilde("~/.bitwarden-ssh-agent.sock");
                if bw_sock.exists()
                    && let Ok(mut agent) =
                        russh::keys::agent::client::AgentClient::connect_uds(&bw_sock).await
                    && try_agent_auth(session, &host.username, &mut agent).await?
                {
                    return Ok(true);
                }
            }

            // 2. Fall back to local keys in ~/.ssh/
            let candidates = ["~/.ssh/id_ed25519", "~/.ssh/id_rsa", "~/.ssh/id_ecdsa"];
            for candidate in candidates {
                let key_path = expand_tilde(candidate);
                if key_path.exists()
                    && let Ok(key_pair) =
                        load_key_with_passphrase(&key_path, host, evt_tx, ctx).await
                {
                    let hash_alg = session.best_supported_rsa_hash().await?.flatten();
                    if let Ok(res) = session
                        .authenticate_publickey(
                            &host.username,
                            PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg),
                        )
                        .await
                        && res.success()
                    {
                        return Ok(true);
                    }
                }
            }
            if let Some(pw) = &host.password
                && !pw.is_empty()
            {
                let res = session.authenticate_password(&host.username, pw).await?;
                return Ok(res.success());
            }
            Ok(false)
        }
    }
}

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
const KEEPALIVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;

fn ssh_client_config() -> client::Config {
    client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        nodelay: true,
        ..Default::default()
    }
}

/// Processes a single SSH channel message. Returns `false` when the channel
/// has closed and the session loop should exit.
async fn handle_channel_msg(
    msg: Option<ChannelMsg>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &egui::Context,
    last_repaint: &mut std::time::Instant,
    repaint_scheduled: &mut bool,
) -> bool {
    match msg {
        Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
            let _ = evt_tx.send(SshEvent::Output(data.to_vec())).await;
            let elapsed = last_repaint.elapsed();
            if elapsed >= REPAINT_COALESCE_INTERVAL {
                ctx.request_repaint();
                *last_repaint = std::time::Instant::now();
                *repaint_scheduled = false;
            } else if !*repaint_scheduled {
                ctx.request_repaint_after(REPAINT_COALESCE_INTERVAL - elapsed);
                *repaint_scheduled = true;
            }
            true
        }
        Some(ChannelMsg::ExitStatus { exit_status }) => {
            let _ = evt_tx.send(SshEvent::ExitStatus(exit_status)).await;
            ctx.request_repaint();
            *last_repaint = std::time::Instant::now();
            *repaint_scheduled = false;
            true
        }
        Some(ChannelMsg::Close) | None => false,
        Some(_) => true,
    }
}

async fn connect_tcp_with_timeout(
    addr: &str,
    timeout_dur: std::time::Duration,
) -> Result<tokio::net::TcpStream> {
    let stream = tokio::time::timeout(timeout_dur, tokio::net::TcpStream::connect(addr))
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "Connection timed out to {addr} after {}s",
                timeout_dur.as_secs()
            )
        })?
        .with_context(|| format!("TCP connection failed to {addr}"))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

pub(crate) async fn connect_authenticated(
    host: &Host,
    vault_known_hosts: Vec<KnownHostEntry>,
    keychain_key: Option<&crate::storage::keychain::SshKeyEntry>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &egui::Context,
) -> Result<Handle<ClientHandler>> {
    let config = Arc::new(ssh_client_config());
    let addr = format!("{}:{}", host.hostname, host.port);
    let handler = ClientHandler {
        host: host.hostname.clone(),
        port: host.port,
        vault_known_hosts,
        evt_tx: evt_tx.clone(),
        ctx: ctx.clone(),
    };
    let stream = connect_tcp_with_timeout(&addr, CONNECT_TIMEOUT).await?;
    let mut session = client::connect_stream(config, stream, handler)
        .await
        .with_context(|| format!("SSH handshake failed to {addr}"))?;

    if !authenticate(&mut session, host, keychain_key, evt_tx, ctx).await? {
        anyhow::bail!("SSH authentication failed for {}@{addr}", host.username);
    }

    Ok(session)
}

#[allow(clippy::too_many_arguments)]
async fn run_ssh(
    host: Host,
    cols: u32,
    rows: u32,
    vault_known_hosts: Vec<KnownHostEntry>,
    keychain_key: Option<crate::storage::keychain::SshKeyEntry>,
    mut cmd_rx: mpsc::UnboundedReceiver<SshCommand>,
    evt_tx: mpsc::Sender<SshEvent>,
    ctx: egui::Context,
) -> Result<()> {
    let mut session = connect_authenticated(
        &host,
        vault_known_hosts,
        keychain_key.as_ref(),
        &evt_tx,
        &ctx,
    )
    .await?;
    let cached_os = host.os;
    drop(host);
    drop(keychain_key);

    let mut channel = session.channel_open_session().await?;
    channel
        .request_pty(false, "xterm-256color", cols, rows, 0, 0, &[])
        .await?;
    channel.request_shell(false).await?;

    let _ = evt_tx.send(SshEvent::Connected).await;
    ctx.request_repaint();
    let mut last_repaint = std::time::Instant::now() - REPAINT_COALESCE_INTERVAL;
    let mut repaint_scheduled = false;

    if should_detect_remote_os(cached_os) {
        spawn_detect_remote_os(&mut session, evt_tx.clone(), ctx.clone()).await;
    }

    loop {
        tokio::select! {
            msg = channel.wait() => {
                if !handle_channel_msg(msg, &evt_tx, &ctx, &mut last_repaint, &mut repaint_scheduled).await {
                    break;
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(SshCommand::Data(bytes)) => {
                        channel.data(&bytes[..]).await?;
                    }
                    Some(SshCommand::Resize { cols, rows }) => {
                        channel.window_change(cols, rows, 0, 0).await?;
                    }
                    Some(SshCommand::Close) | None => {
                        let _ = channel.eof().await;
                        let _ = session.disconnect(Disconnect::ByApplication, "", "en").await;
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}

pub(crate) fn should_detect_remote_os(cached_os: OsKind) -> bool {
    cached_os == OsKind::Unknown
}

pub(crate) async fn detect_remote_os_on_channel(
    mut ch: russh::Channel<russh::client::Msg>,
) -> Option<OsKind> {
    if ch
        .exec(
            true,
            "uname -s 2>/dev/null; cat /etc/os-release 2>/dev/null",
        )
        .await
        .is_err()
    {
        return None;
    }

    let mut out = Vec::new();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while let Some(msg) = ch.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.extend_from_slice(&data),
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }
    })
    .await;

    let text = String::from_utf8_lossy(&out);
    let os = parse_os_release(&text);
    if os == OsKind::Unknown {
        None
    } else {
        Some(os)
    }
}

pub(crate) async fn spawn_detect_remote_os(
    session: &mut Handle<ClientHandler>,
    evt_tx: mpsc::Sender<SshEvent>,
    ctx: egui::Context,
) {
    let Ok(ch) = session.channel_open_session().await else {
        return;
    };
    tokio::spawn(async move {
        if let Some(os) = detect_remote_os_on_channel(ch).await {
            let _ = evt_tx.send(SshEvent::OsDetected(os)).await;
            ctx.request_repaint();
        }
    });
}

pub fn parse_os_release(output: &str) -> OsKind {
    let lower = output.to_ascii_lowercase();
    for line in lower.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("id=") {
            let id = val.trim_matches('"').trim_matches('\'');
            match id {
                "debian" => return OsKind::Debian,
                "ubuntu" => return OsKind::Ubuntu,
                "arch" | "archarm" => return OsKind::Arch,
                "fedora" => return OsKind::Fedora,
                "nixos" => return OsKind::NixOS,
                "alpine" => return OsKind::Alpine,
                "centos" => return OsKind::CentOs,
                "rhel" | "redhat" => return OsKind::RedHat,
                "rocky" => return OsKind::Rocky,
                "almalinux" => return OsKind::Alma,
                "kali" => return OsKind::Kali,
                "linuxmint" => return OsKind::Mint,
                "opensuse" | "opensuse-tumbleweed" | "opensuse-leap" | "sles" => {
                    return OsKind::OpenSuse;
                }
                "gentoo" => return OsKind::Gentoo,
                "manjaro" => return OsKind::Manjaro,
                _ => {}
            }
        }
    }

    if lower.contains("darwin") {
        OsKind::MacOs
    } else if lower.contains("freebsd") {
        OsKind::FreeBsd
    } else if lower.contains("windows") || lower.contains("mingw") {
        OsKind::Windows
    } else if lower.contains("linux") {
        OsKind::Linux
    } else {
        OsKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_debian_and_nixos_from_os_release() {
        let deb = "Linux\nPRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nID=debian\n";
        assert_eq!(parse_os_release(deb), OsKind::Debian);

        let nix = "Linux\nID=nixos\nNAME=NixOS\n";
        assert_eq!(parse_os_release(nix), OsKind::NixOS);

        assert_eq!(parse_os_release("Darwin\n"), OsKind::MacOs);
        assert_eq!(parse_os_release("Linux\n"), OsKind::Linux);
    }

    #[tokio::test]
    async fn channel_loop_continues_past_eof_to_capture_stderr_and_exit_status() {
        let (evt_tx, mut evt_rx) = mpsc::channel(SSH_EVENT_CHANNEL_CAPACITY);
        let ctx = egui::Context::default();
        let mut last_repaint = std::time::Instant::now();
        let mut repaint_scheduled = false;

        assert!(
            handle_channel_msg(
                Some(ChannelMsg::Eof),
                &evt_tx,
                &ctx,
                &mut last_repaint,
                &mut repaint_scheduled
            )
            .await
        );
        assert!(
            handle_channel_msg(
                Some(ChannelMsg::ExtendedData {
                    data: b"err".as_slice().into(),
                    ext: 1,
                }),
                &evt_tx,
                &ctx,
                &mut last_repaint,
                &mut repaint_scheduled,
            )
            .await
        );
        assert!(
            handle_channel_msg(
                Some(ChannelMsg::ExitStatus { exit_status: 42 }),
                &evt_tx,
                &ctx,
                &mut last_repaint,
                &mut repaint_scheduled,
            )
            .await
        );
        assert!(
            !handle_channel_msg(
                Some(ChannelMsg::Close),
                &evt_tx,
                &ctx,
                &mut last_repaint,
                &mut repaint_scheduled
            )
            .await
        );

        assert!(matches!(evt_rx.try_recv(), Ok(SshEvent::Output(b)) if b == b"err"));
        assert!(matches!(evt_rx.try_recv(), Ok(SshEvent::ExitStatus(42))));
    }

    #[test]
    fn bounded_event_channel_applies_backpressure_at_capacity() {
        let (tx, _rx) = mpsc::channel::<SshEvent>(SSH_EVENT_CHANNEL_CAPACITY);
        for _ in 0..SSH_EVENT_CHANNEL_CAPACITY {
            tx.try_send(SshEvent::Output(vec![b'x']))
                .expect("within capacity");
        }
        assert!(matches!(
            tx.try_send(SshEvent::Output(vec![b'x'])),
            Err(mpsc::error::TrySendError::Full(_))
        ));
    }

    #[test]
    fn skips_remote_os_detection_when_already_cached() {
        assert!(should_detect_remote_os(OsKind::Unknown));
        assert!(!should_detect_remote_os(OsKind::Debian));
        assert!(!should_detect_remote_os(OsKind::NixOS));
    }

    #[test]
    fn ssh_client_config_enables_keepalive() {
        let cfg = ssh_client_config();
        assert_eq!(
            cfg.keepalive_interval,
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(cfg.keepalive_max, 3);
    }

    #[test]
    fn empty_or_missing_password_triggers_prompt() {
        assert!(needs_password_prompt(None));
        assert!(needs_password_prompt(Some("")));
        assert!(!needs_password_prompt(Some("secret")));
    }

    #[tokio::test]
    async fn load_key_with_passphrase_prompts_and_decrypts() {
        use russh::keys::{Algorithm, PrivateKey, ssh_key::LineEnding};

        let sk = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let enc = sk.encrypt(&mut rand::rng(), "my-passphrase").unwrap();
        let pem = enc.to_openssh(LineEnding::LF).unwrap();

        let key_path =
            std::env::temp_dir().join(format!("rustmius_enc_key_{}", uuid::Uuid::new_v4()));
        std::fs::write(&key_path, pem.as_bytes()).unwrap();

        let host = Host::new("test", "127.0.0.1", "root");
        let (evt_tx, mut evt_rx) = mpsc::channel(SSH_EVENT_CHANNEL_CAPACITY);
        let ctx = egui::Context::default();

        let responder = tokio::spawn(async move {
            if let Some(SshEvent::CredentialPrompt(prompt, reply)) = evt_rx.recv().await {
                assert!(matches!(prompt.kind, CredentialKind::KeyPassphrase { .. }));
                if let Some(tx) = reply.lock().unwrap().take() {
                    let _ = tx.send(Some("my-passphrase".to_string()));
                }
            }
        });

        let loaded = load_key_with_passphrase(&key_path, &host, &evt_tx, &ctx)
            .await
            .expect("should decrypt key using prompted passphrase");
        assert_eq!(loaded.public_key(), sk.public_key());
        let _ = responder.await;
        let _ = std::fs::remove_file(&key_path);
    }

    #[tokio::test]
    async fn tcp_connect_timeout_still_enforced_without_wrapping_handshake() {
        // 192.0.2.1 is TEST-NET-1 (non-routable); with a tiny timeout it should time out cleanly.
        let res =
            connect_tcp_with_timeout("192.0.2.1:22", std::time::Duration::from_millis(20)).await;
        assert!(res.is_err());
    }
}
