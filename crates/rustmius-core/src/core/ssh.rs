use crate::repaint::Repaint;
use crate::storage::jump::{ConnectTarget, Hop};
use crate::storage::known_hosts::{
    HostKeyCheckResult, KnownHostEntry, extract_key_info, upsert_os_known_host, verify_host_key,
};
use crate::storage::{AuthMethod, Host, OsKind};
use anyhow::{Context, Result};
use russh::client::{self, Handle};
use russh::keys::{PrivateKeyWithHashAlg, load_secret_key};
use russh::{ChannelMsg, Disconnect};
use std::collections::HashSet;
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
    pub abort_handle: tokio::task::AbortHandle,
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
    ctx: Repaint,
    forward_to: ForwardDestination,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _: &str,
        _: u32,
        _: &str,
        _: u32,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let Some((host, port)) = self.forward_to.get().cloned() else {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        tokio::spawn(async move {
            match crate::core::forward::dial(&host, port).await {
                Ok(mut tcp) => {
                    reply.accept().await;
                    let mut stream = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut stream, &mut tcp).await;
                }
                Err(e) => {
                    tracing::warn!("Remote forward cannot reach {host}:{port}: {e}");
                    reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
                }
            }
        });
        Ok(())
    }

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
    target: Result<ConnectTarget>,
    cols: u32,
    rows: u32,
    vault_known_hosts: Vec<KnownHostEntry>,
    ctx: Repaint,
) -> SshSession {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (evt_tx, evt_rx) = mpsc::channel(SSH_EVENT_CHANNEL_CAPACITY);

    let join_handle = rt.spawn(async move {
        if let Err(err) = run_ssh(
            target,
            cols,
            rows,
            vault_known_hosts,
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

pub fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/")
        && let Some(dirs) = directories::UserDirs::new()
    {
        return dirs.home_dir().join(stripped);
    }
    PathBuf::from(path)
}

/// OpenSSH servers hang up on the sixth failed attempt, and one is kept for the password.
// ponytail: keys past the fifth are never tried; reconnect per batch if that becomes a problem.
const MAX_AUTO_KEYS: usize = 5;

/// Whether automatic login may still offer this key: not offered before and within the limit.
fn may_offer(tried: &mut HashSet<String>, key: &russh::keys::PublicKey) -> bool {
    tried.len() < MAX_AUTO_KEYS
        && tried.insert(key.fingerprint(russh::keys::HashAlg::Sha256).to_string())
}

/// Offers one key during automatic login. A refused key is not an error.
async fn try_key(
    session: &mut Handle<ClientHandler>,
    username: &str,
    key: russh::keys::PrivateKey,
    tried: &mut HashSet<String>,
) -> Result<bool> {
    if !may_offer(tried, key.public_key()) {
        return Ok(false);
    }
    let hash_alg = session.best_supported_rsa_hash().await?.flatten();
    let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg);
    let res = session.authenticate_publickey(username, key).await?;
    Ok(res.success())
}

#[cfg(unix)]
async fn try_agent_auth<S>(
    session: &mut Handle<ClientHandler>,
    username: &str,
    agent: &mut russh::keys::agent::client::AgentClient<S>,
    tried: &mut HashSet<String>,
) -> Result<bool>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let Ok(identities) = agent.request_identities().await else {
        return Ok(false);
    };
    let hash_alg = session.best_supported_rsa_hash().await?.flatten();
    for pubkey in identities {
        if !may_offer(tried, &pubkey.public_key()) {
            continue;
        }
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
    ctx: &Repaint,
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
    ctx: &Repaint,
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

/// Uses the saved password, or asks for one when there is none.
async fn authenticate_password(
    session: &mut Handle<ClientHandler>,
    host: &Host,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<bool> {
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

async fn authenticate(
    session: &mut Handle<ClientHandler>,
    host: &Host,
    keychain_keys: &[crate::storage::keychain::SshKeyEntry],
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<bool> {
    match &host.auth {
        AuthMethod::Password => authenticate_password(session, host, evt_tx, ctx).await,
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
            let Some(entry) = keychain_keys.iter().find(|k| k.id == *key_id) else {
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
            let mut tried = HashSet::new();

            // 1. The keys ~/.ssh/config names for this address
            for path in crate::storage::ssh_config::identity_files_for(host) {
                let path = expand_tilde(&path);
                if path.exists()
                    && let Ok(key) = load_key_with_passphrase(&path, host, evt_tx, ctx).await
                    && try_key(session, &host.username, key, &mut tried).await?
                {
                    return Ok(true);
                }
            }

            // 2. Try system SSH agent (SSH_AUTH_SOCK) then Bitwarden SSH agent socket (Unix only)
            #[cfg(unix)]
            {
                if let Ok(mut agent) = russh::keys::agent::client::AgentClient::connect_env().await
                    && try_agent_auth(session, &host.username, &mut agent, &mut tried).await?
                {
                    return Ok(true);
                }
                let bw_sock = expand_tilde("~/.bitwarden-ssh-agent.sock");
                if bw_sock.exists()
                    && let Ok(mut agent) =
                        russh::keys::agent::client::AgentClient::connect_uds(&bw_sock).await
                    && try_agent_auth(session, &host.username, &mut agent, &mut tried).await?
                {
                    return Ok(true);
                }
            }

            // 3. The keys saved in the app that need no passphrase prompt
            for entry in keychain_keys {
                if let Ok(key) = crate::storage::keychain::decode_keychain_secret_key(
                    &entry.private_key_pem,
                    entry.passphrase.as_deref(),
                ) && try_key(session, &host.username, key, &mut tried).await?
                {
                    return Ok(true);
                }
            }

            // 4. Every key in ~/.ssh, then the standard ones that ask for a passphrase
            let mut locked = Vec::new();
            for found in crate::storage::keychain::discover_system_ssh_keys() {
                match load_secret_key(&found.path, None) {
                    Ok(key) => {
                        if try_key(session, &host.username, key, &mut tried).await? {
                            return Ok(true);
                        }
                    }
                    Err(_) if matches!(&*found.name, "id_ed25519" | "id_rsa" | "id_ecdsa") => {
                        locked.push(found.path);
                    }
                    Err(_) => {}
                }
            }
            for path in locked {
                if tried.len() < MAX_AUTO_KEYS
                    && let Ok(key) = load_key_with_passphrase(&path, host, evt_tx, ctx).await
                    && try_key(session, &host.username, key, &mut tried).await?
                {
                    return Ok(true);
                }
            }

            // 5. Like OpenSSH, end with the password: the saved one, or ask for it
            authenticate_password(session, host, evt_tx, ctx).await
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
        ..Default::default()
    }
}

/// Processes a single SSH channel message. Returns `false` when the channel
/// has closed and the session loop should exit.
async fn handle_channel_msg(
    msg: Option<ChannelMsg>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
    last_repaint: &mut std::time::Instant,
) -> bool {
    match msg {
        Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
            let was_empty = evt_tx.capacity() == SSH_EVENT_CHANNEL_CAPACITY;
            let _ = evt_tx.send(SshEvent::Output(data.to_vec())).await;
            if was_empty || last_repaint.elapsed() >= REPAINT_COALESCE_INTERVAL {
                ctx.request_repaint();
                *last_repaint = std::time::Instant::now();
            }
            true
        }
        Some(ChannelMsg::ExitStatus { exit_status }) => {
            let _ = evt_tx.send(SshEvent::ExitStatus(exit_status)).await;
            ctx.request_repaint();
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
    tokio::time::timeout(timeout_dur, tokio::net::TcpStream::connect(addr))
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "Connection timed out to {addr} after {}s",
                timeout_dur.as_secs()
            )
        })?
        .with_context(|| format!("TCP connection failed to {addr}"))
}

type ForwardDestination = Arc<std::sync::OnceLock<(String, u16)>>;

/// An authenticated session together with the jump sessions its transport runs through.
pub(crate) struct Connection {
    session: Arc<Handle<ClientHandler>>,
    /// Where to send connections the server opens for a remote forward. Unset rejects them.
    pub(crate) forward_to: ForwardDestination,
    _jumps: Vec<Handle<ClientHandler>>,
}

impl std::ops::Deref for Connection {
    type Target = Handle<ClientHandler>;
    fn deref(&self) -> &Self::Target {
        &self.session
    }
}

impl Connection {
    /// A shared handle for opening more channels from other tasks.
    pub(crate) fn opener(&self) -> Arc<Handle<ClientHandler>> {
        self.session.clone()
    }
}

/// Connects to `target` through each of its jump hosts, verifying every host key on the way.
pub(crate) async fn connect_authenticated(
    target: &ConnectTarget,
    vault_known_hosts: Vec<KnownHostEntry>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<Connection> {
    let mut jumps: Vec<Handle<ClientHandler>> = Vec::new();
    for hop in &target.jumps {
        let (session, _) = connect_hop(hop, jumps.last(), &vault_known_hosts, evt_tx, ctx)
            .await
            .with_context(|| format!("Jump host \"{}\" failed", hop.host.label))?;
        jumps.push(session);
    }
    let (session, forward_to) =
        connect_hop(&target.hop, jumps.last(), &vault_known_hosts, evt_tx, ctx).await?;
    Ok(Connection {
        session: Arc::new(session),
        forward_to,
        _jumps: jumps,
    })
}

async fn connect_hop(
    hop: &Hop,
    via: Option<&Handle<ClientHandler>>,
    vault_known_hosts: &[KnownHostEntry],
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<(Handle<ClientHandler>, ForwardDestination)> {
    let host = &hop.host;
    let forward_to = ForwardDestination::default();
    let config = Arc::new(ssh_client_config());
    let addr = format!("{}:{}", host.hostname, host.port);
    let handler = ClientHandler {
        host: host.hostname.clone(),
        port: host.port,
        vault_known_hosts: vault_known_hosts.to_vec(),
        evt_tx: evt_tx.clone(),
        ctx: ctx.clone(),
        forward_to: forward_to.clone(),
    };
    let connected = if let Some(via) = via {
        let open = via.channel_open_direct_tcpip(
            host.hostname.as_str(),
            u32::from(host.port),
            "127.0.0.1",
            0,
        );
        let channel = tokio::time::timeout(CONNECT_TIMEOUT, open)
            .await
            .map_err(|_| anyhow::anyhow!("Timed out reaching {addr} through the jump host"))?
            .with_context(|| format!("The jump host could not reach {addr}"))?;
        client::connect_stream(config, channel.into_stream(), handler).await
    } else {
        let stream = connect_tcp_with_timeout(&addr, CONNECT_TIMEOUT).await?;
        client::connect_stream(config, stream, handler).await
    };
    let mut session = connected.with_context(|| format!("SSH handshake failed to {addr}"))?;

    if !authenticate(&mut session, host, &hop.keys, evt_tx, ctx).await? {
        anyhow::bail!("SSH authentication failed for {}@{addr}", host.username);
    }

    Ok((session, forward_to))
}

#[allow(clippy::too_many_arguments)]
async fn run_ssh(
    target: Result<ConnectTarget>,
    cols: u32,
    rows: u32,
    vault_known_hosts: Vec<KnownHostEntry>,
    mut cmd_rx: mpsc::UnboundedReceiver<SshCommand>,
    evt_tx: mpsc::Sender<SshEvent>,
    ctx: Repaint,
) -> Result<()> {
    let target = target?;
    let session = connect_authenticated(&target, vault_known_hosts, &evt_tx, &ctx).await?;

    let mut channel = session.channel_open_session().await?;
    channel
        .request_pty(false, "xterm-256color", cols, rows, 0, 0, &[])
        .await?;
    channel.request_shell(false).await?;

    let _ = evt_tx.send(SshEvent::Connected).await;
    ctx.request_repaint();
    let mut last_repaint = std::time::Instant::now() - REPAINT_COALESCE_INTERVAL;

    if should_detect_remote_os(target.hop.host.os)
        && let Some(os) = detect_remote_os(&session).await
    {
        let _ = evt_tx.send(SshEvent::OsDetected(os)).await;
        ctx.request_repaint();
    }

    loop {
        tokio::select! {
            msg = channel.wait() => {
                if !handle_channel_msg(msg, &evt_tx, &ctx, &mut last_repaint).await {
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

pub(crate) async fn detect_remote_os(session: &Handle<ClientHandler>) -> Option<OsKind> {
    let Ok(mut ch) = session.channel_open_session().await else {
        return None;
    };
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

/// In-process SSH servers for end-to-end tests.
#[cfg(test)]
pub(crate) mod test_server {
    use super::*;
    use russh::server::{self, Auth, ChannelOpenHandle, Msg, Session};
    use russh::{Channel, ChannelOpenFailure};
    use std::sync::Mutex;

    pub const PASSWORD: &str = "test-password";

    #[derive(Clone, Default)]
    pub struct TestServer {
        /// The only public key accepted, if any. Shared so tests can set it after starting.
        pub accepted_key: Arc<Mutex<Option<russh::keys::PublicKey>>>,
        /// Every `host:port` this server was asked to open a direct-tcpip channel to.
        pub tunneled: Arc<Mutex<Vec<String>>>,
    }

    impl server::Handler for TestServer {
        type Error = russh::Error;

        async fn auth_password(&mut self, _: &str, password: &str) -> Result<Auth, Self::Error> {
            Ok(if password == PASSWORD {
                Auth::Accept
            } else {
                Auth::reject()
            })
        }

        async fn auth_publickey(
            &mut self,
            _: &str,
            key: server::VerifiedPublicKey<'_>,
        ) -> Result<Auth, Self::Error> {
            let accepted = self.accepted_key.lock().unwrap();
            let matches = accepted
                .as_ref()
                .is_some_and(|k| k.key_data() == key.public_key.key_data());
            Ok(if matches {
                Auth::Accept
            } else {
                Auth::reject()
            })
        }

        async fn tcpip_forward(
            &mut self,
            address: &str,
            port: &mut u32,
            session: &mut Session,
        ) -> Result<bool, Self::Error> {
            let bind = format!("{address}:{port}");
            let Ok(listener) = tokio::net::TcpListener::bind(bind).await else {
                return Ok(false);
            };
            let (handle, address, port) = (session.handle(), address.to_string(), *port);
            tokio::spawn(async move {
                while let Ok((mut tcp, _)) = listener.accept().await {
                    let Ok(channel) = handle
                        .channel_open_forwarded_tcpip(address.as_str(), port, "127.0.0.1", 1)
                        .await
                    else {
                        break;
                    };
                    tokio::spawn(async move {
                        let mut stream = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut stream, &mut tcp).await;
                    });
                }
            });
            Ok(true)
        }

        async fn channel_open_direct_tcpip(
            &mut self,
            channel: Channel<Msg>,
            host: &str,
            port: u32,
            _: &str,
            _: u32,
            reply: ChannelOpenHandle,
            _: &mut Session,
        ) -> Result<(), Self::Error> {
            let addr = format!("{host}:{port}");
            self.tunneled.lock().unwrap().push(addr.clone());
            match tokio::net::TcpStream::connect(addr).await {
                Ok(mut tcp) => {
                    reply.accept().await;
                    tokio::spawn(async move {
                        let mut stream = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut stream, &mut tcp).await;
                    });
                }
                Err(_) => reply.reject(ChannelOpenFailure::ConnectFailed).await,
            }
            Ok(())
        }
    }

    /// Starts a server on a random local port and returns a host pointing at it.
    pub async fn start(label: &str) -> (Host, TestServer) {
        let key =
            russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519)
                .unwrap();
        let config = Arc::new(server::Config {
            keys: vec![key],
            ..Default::default()
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut host = Host::new(label, "127.0.0.1", "tester");
        host.port = listener.local_addr().unwrap().port();
        host.auth = AuthMethod::Password;
        host.password = Some(PASSWORD.to_string());
        let server = TestServer::default();
        let handler = server.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let (config, handler) = (config.clone(), handler.clone());
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, tcp, handler).await {
                        let _ = session.await;
                    }
                });
            }
        });
        (host, server)
    }

    /// Answers host key prompts with `decision`, returning the ports that were asked about.
    pub fn answer_host_keys(
        mut evt_rx: mpsc::Receiver<SshEvent>,
        decision: HostKeyDecision,
    ) -> Arc<Mutex<Vec<u16>>> {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        tokio::spawn(async move {
            while let Some(evt) = evt_rx.recv().await {
                if let SshEvent::HostKeyVerification(prompt, reply) = evt {
                    log.lock().unwrap().push(prompt.port);
                    let _ = reply.lock().unwrap().take().unwrap().send(decision);
                }
            }
        });
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(host: Host) -> Hop {
        Hop {
            host,
            keys: Vec::new(),
        }
    }

    #[tokio::test]
    async fn connects_through_two_jumps_verifying_every_host_key() {
        let (first, first_srv) = test_server::start("first").await;
        let (second, second_srv) = test_server::start("second").await;
        let (last, last_srv) = test_server::start("last").await;
        let ports = [first.port, second.port, last.port];
        let target = ConnectTarget {
            jumps: vec![direct(first), direct(second)],
            hop: direct(last),
        };
        let (evt_tx, evt_rx) = mpsc::channel(16);
        let asked = test_server::answer_host_keys(evt_rx, HostKeyDecision::AllowOnce);
        let ctx = Repaint::default();

        let session = connect_authenticated(&target, Vec::new(), &evt_tx, &ctx)
            .await
            .unwrap();
        assert!(!session.is_closed());
        assert_eq!(*asked.lock().unwrap(), ports);
        assert_eq!(
            *first_srv.tunneled.lock().unwrap(),
            [format!("127.0.0.1:{}", ports[1])]
        );
        assert_eq!(
            *second_srv.tunneled.lock().unwrap(),
            [format!("127.0.0.1:{}", ports[2])]
        );
        assert!(last_srv.tunneled.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn automatic_login_asks_for_a_password_when_no_key_works() {
        let (mut host, _) = test_server::start("auto").await;
        host.auth = AuthMethod::Agent;
        host.password = None;
        let target = ConnectTarget {
            jumps: Vec::new(),
            hop: direct(host),
        };
        let (evt_tx, mut evt_rx) = mpsc::channel(16);
        tokio::spawn(async move {
            while let Some(evt) = evt_rx.recv().await {
                match evt {
                    SshEvent::HostKeyVerification(_, reply) => {
                        let reply = reply.lock().unwrap().take().unwrap();
                        let _ = reply.send(HostKeyDecision::AllowOnce);
                    }
                    SshEvent::CredentialPrompt(prompt, reply) => {
                        // The computer running the test may hold keys with a passphrase.
                        let answer = matches!(prompt.kind, CredentialKind::Password)
                            .then(|| test_server::PASSWORD.to_string());
                        let _ = reply.lock().unwrap().take().unwrap().send(answer);
                    }
                    _ => {}
                }
            }
        });
        let session =
            connect_authenticated(&target, Vec::new(), &evt_tx, &Repaint::default()).await;
        assert!(session.is_ok());
    }

    #[tokio::test]
    async fn automatic_login_uses_the_keys_saved_in_the_app() {
        let (mut host, server) = test_server::start("saved-key").await;
        host.auth = AuthMethod::Agent;
        host.password = None;
        let key =
            russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519)
                .unwrap();
        *server.accepted_key.lock().unwrap() = Some(key.public_key().clone());
        let pem = key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .unwrap();
        let entry =
            crate::storage::keychain::import_ssh_key_pem("mine".into(), &pem, None, false).unwrap();
        let target = ConnectTarget {
            jumps: Vec::new(),
            hop: Hop {
                host,
                keys: vec![entry],
            },
        };
        let (evt_tx, evt_rx) = mpsc::channel(16);
        // Password prompts are dropped unanswered, so only the key can log in.
        test_server::answer_host_keys(evt_rx, HostKeyDecision::AllowOnce);
        let session =
            connect_authenticated(&target, Vec::new(), &evt_tx, &Repaint::default()).await;
        assert!(session.is_ok());
    }

    #[tokio::test]
    async fn rejecting_a_jump_host_key_never_reaches_the_target() {
        let (jump, jump_srv) = test_server::start("jump").await;
        let (last, _) = test_server::start("last").await;
        let jump_port = jump.port;
        let target = ConnectTarget {
            jumps: vec![direct(jump)],
            hop: direct(last),
        };
        let (evt_tx, evt_rx) = mpsc::channel(16);
        let asked = test_server::answer_host_keys(evt_rx, HostKeyDecision::Cancel);
        let ctx = Repaint::default();

        let result = connect_authenticated(&target, Vec::new(), &evt_tx, &ctx).await;
        assert!(result.is_err());
        assert_eq!(*asked.lock().unwrap(), [jump_port]);
        assert!(jump_srv.tunneled.lock().unwrap().is_empty());
    }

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
        let ctx = Repaint::default();
        let mut last_repaint = std::time::Instant::now();

        assert!(handle_channel_msg(Some(ChannelMsg::Eof), &evt_tx, &ctx, &mut last_repaint).await);
        assert!(
            handle_channel_msg(
                Some(ChannelMsg::ExtendedData {
                    data: b"err".as_slice().into(),
                    ext: 1,
                }),
                &evt_tx,
                &ctx,
                &mut last_repaint,
            )
            .await
        );
        assert!(
            handle_channel_msg(
                Some(ChannelMsg::ExitStatus { exit_status: 42 }),
                &evt_tx,
                &ctx,
                &mut last_repaint,
            )
            .await
        );
        assert!(
            !handle_channel_msg(Some(ChannelMsg::Close), &evt_tx, &ctx, &mut last_repaint).await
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
        let ctx = Repaint::default();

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
