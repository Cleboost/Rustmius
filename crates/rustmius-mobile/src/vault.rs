//! The encrypted vault, its sync, and opening sessions from it.

use crate::files::Files;
use crate::prompt::SaveHostKey;
use crate::session::{Session, SessionListener};
use crate::tunnel::Tunnel;
use crate::{MobileError, Result};
use anyhow::{Context, bail};
use chrono::Utc;
use rustmius_core::core::forward::spawn_forward;
use rustmius_core::core::sftp::spawn_sftp_session;
use rustmius_core::core::ssh::spawn_ssh_session;
use rustmius_core::repaint::Repaint;
use rustmius_core::storage::csv_import::import_csv;
use rustmius_core::storage::forward::{ForwardKind, ForwardRule};
use rustmius_core::storage::gist_sync::{
    create_vault_gist, decode_encrypted_vault, encode_encrypted_vault, find_existing_vault_gist,
    merge_vaults, push_vault_merged,
};
use rustmius_core::storage::jump::{ConnectTarget, resolve_target};
use rustmius_core::storage::keychain::import_ssh_key_pem;
use rustmius_core::storage::known_hosts::KnownHostEntry;
use rustmius_core::storage::local_vault::{self, OpenVault, SecretStore, VaultKey};
use rustmius_core::storage::store::validate_master_password;
use rustmius_core::storage::termius_import::import_termius;
use rustmius_core::storage::{AuthMethod, Host, Vault};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use uuid::Uuid;
use zeroize::Zeroizing;

const SYNC_ENTRY: &str = "sync-config";

/// Small secrets, encrypted by the app with a key held in Android Keystore.
#[uniffi::export(with_foreign)]
pub trait SecretVault: Send + Sync {
    fn get(&self, name: String) -> Result<Option<Vec<u8>>>;
    fn set(&self, name: String, secret: Vec<u8>) -> Result<()>;
    fn delete(&self, name: String) -> Result<()>;
}

struct Secrets(Arc<dyn SecretVault>);

impl SecretStore for Secrets {
    fn get(&self, name: &str) -> anyhow::Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(self.0.get(name.into())?.map(Zeroizing::new))
    }
    fn set(&self, name: &str, secret: &[u8]) -> anyhow::Result<()> {
        Ok(self.0.set(name.into(), secret.to_vec())?)
    }
    fn delete(&self, name: &str) -> anyhow::Result<()> {
        Ok(self.0.delete(name.into())?)
    }
}

#[derive(Serialize, Deserialize)]
struct SyncLogin {
    token: String,
    gist_id: String,
    password: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HostAuth {
    Password,
    Key {
        key_id: String,
    },
    /// Set up on a computer with something a phone lacks, such as an agent or a key file.
    Unavailable,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct HostItem {
    /// Empty when creating a host.
    pub id: String,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub auth: HostAuth,
    pub has_password: bool,
    /// Detected system in lower case, such as `ubuntu`, or `unknown`. Ignored when saving.
    pub os: String,
    /// Name of its group, or empty. Saving a new name creates the group.
    pub group: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct KeyItem {
    pub id: String,
    pub label: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SnippetItem {
    pub label: String,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum TunnelKind {
    /// A port on this phone reaches a destination seen from the server.
    Local,
    /// A port on the server reaches a destination seen from this phone.
    Remote,
    /// A SOCKS5 proxy on this phone whose connections leave from the server.
    Socks,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TunnelItem {
    /// Empty when creating a tunnel.
    pub id: String,
    pub label: String,
    pub host_id: String,
    pub kind: TunnelKind,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
    pub summary: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ImportSummary {
    pub hosts: u32,
    pub keys: u32,
    pub duplicates: u32,
    pub skipped: u32,
}

struct Open {
    vault: Vault,
    key: VaultKey,
}

#[derive(uniffi::Object)]
pub struct Rustmius {
    path: PathBuf,
    open: Mutex<Open>,
    secrets: Secrets,
    rt: tokio::runtime::Runtime,
}

fn parse_id(id: &str) -> anyhow::Result<Uuid> {
    Uuid::parse_str(id).context("Invalid id")
}

impl Rustmius {
    fn lock(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies a change only if it could also be saved.
    fn edit<T>(&self, change: impl FnOnce(&mut Vault) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let mut open = self.lock();
        let mut vault = open.vault.clone();
        let result = change(&mut vault)?;
        local_vault::save(&self.path, &vault, &open.key)?;
        open.vault = vault;
        Ok(result)
    }

    fn sync_login(&self) -> anyhow::Result<Option<SyncLogin>> {
        let Some(data) = self.secrets.get(SYNC_ENTRY)? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_slice(&data)?))
    }

    fn target(&self, host_id: Uuid) -> anyhow::Result<(ConnectTarget, Vec<KnownHostEntry>)> {
        let open = self.lock();
        let host = open.vault.hosts.iter().find(|h| h.id == host_id);
        let host = host.context("That host no longer exists")?;
        let target = resolve_target(&open.vault, &[], host)?;
        Ok((target, open.vault.known_hosts.clone()))
    }

    fn host_key_saver(self: Arc<Self>) -> SaveHostKey {
        Box::new(move |entry| self.trust(entry))
    }

    fn trust(&self, entry: KnownHostEntry) -> anyhow::Result<()> {
        self.edit(|vault| {
            vault
                .known_hosts
                .retain(|k| !(k.host.eq_ignore_ascii_case(&entry.host) && k.port == entry.port));
            vault.known_hosts.push(entry);
            Ok(())
        })
    }
}

#[uniffi::export]
impl Rustmius {
    /// Opens the vault stored in `dir`, creating it on first use.
    #[uniffi::constructor]
    pub fn open(dir: String, secrets: Arc<dyn SecretVault>) -> Result<Arc<Self>> {
        let path = PathBuf::from(dir).join("vault.enc");
        let secrets = Secrets(secrets);
        let (vault, key) = match local_vault::open(&path, &secrets) {
            OpenVault::Ready(vault, key) => (vault, key),
            OpenVault::Failed(e) => return Err(MobileError::Failed { reason: e }),
            OpenVault::NeedsPassword | OpenVault::NeedsNewPassword => {
                return Err(MobileError::Failed {
                    reason: "Android Keystore is unavailable".into(),
                });
            }
        };
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .context("Could not start background tasks")?;
        Ok(Arc::new(Self {
            path,
            open: Mutex::new(Open { vault, key }),
            secrets,
            rt,
        }))
    }

    pub fn hosts(&self) -> Vec<HostItem> {
        let open = self.lock();
        let keys = &open.vault.keys;
        let mut hosts: Vec<_> = open
            .vault
            .hosts
            .iter()
            .map(|h| HostItem {
                id: h.id.to_string(),
                label: h.label.clone(),
                hostname: h.hostname.clone(),
                port: h.port,
                username: h.username.clone(),
                auth: match &h.auth {
                    AuthMethod::Password => HostAuth::Password,
                    AuthMethod::Keychain { key_id } if keys.iter().any(|k| k.id == *key_id) => {
                        HostAuth::Key {
                            key_id: key_id.to_string(),
                        }
                    }
                    _ => HostAuth::Unavailable,
                },
                has_password: h.password.is_some(),
                os: format!("{:?}", h.os).to_lowercase(),
                group: open.vault.group_name(h.group_id).unwrap_or_default().into(),
            })
            .collect();
        hosts.sort_by_key(|h| (h.group.to_lowercase(), h.label.to_lowercase()));
        hosts
    }

    /// Creates or updates a host. A `None` password keeps the saved one; an empty one removes it.
    pub fn save_host(&self, item: HostItem, password: Option<String>) -> Result<String> {
        Ok(self.edit(|vault| {
            let hostname = item.hostname.trim();
            let username = item.username.trim();
            if hostname.is_empty() || username.is_empty() || item.port == 0 {
                bail!("Address, user and port are required");
            }
            let label = match item.label.trim() {
                "" => hostname,
                label => label,
            };
            let auth = match &item.auth {
                HostAuth::Password => Some(AuthMethod::Password),
                HostAuth::Key { key_id } => {
                    let key_id = parse_id(key_id)?;
                    if !vault.keys.iter().any(|k| k.id == key_id) {
                        bail!("That key no longer exists");
                    }
                    Some(AuthMethod::Keychain { key_id })
                }
                HostAuth::Unavailable => None,
            };
            let group_id = vault.group_named(&item.group);
            let index = if item.id.is_empty() {
                vault.hosts.push(Host::new(label, hostname, username));
                vault.hosts.len() - 1
            } else {
                let id = parse_id(&item.id)?;
                let found = vault.hosts.iter().position(|h| h.id == id);
                found.context("That host no longer exists")?
            };
            let host = &mut vault.hosts[index];
            host.label = label.to_string();
            host.hostname = hostname.to_string();
            host.username = username.to_string();
            host.port = item.port;
            host.group_id = group_id;
            if let Some(auth) = auth {
                host.auth = auth;
            }
            if let Some(password) = password {
                host.password = Some(password).filter(|p| !p.is_empty());
            }
            host.updated_at = Utc::now();
            Ok(host.id.to_string())
        })?)
    }

    pub fn delete_host(&self, id: String) -> Result<()> {
        Ok(self.edit(|vault| {
            let id = parse_id(&id)?;
            vault.hosts.retain(|h| h.id != id);
            vault.deleted_hosts.insert(id, Utc::now());
            Ok(())
        })?)
    }

    pub fn keys(&self) -> Vec<KeyItem> {
        let open = self.lock();
        let keys = open.vault.keys.iter();
        keys.map(|k| KeyItem {
            id: k.id.to_string(),
            label: k.display_label().to_string(),
            fingerprint: k.fingerprint_sha256.clone(),
        })
        .collect()
    }

    pub fn import_key(&self, label: String, pem: String, passphrase: String) -> Result<()> {
        let pem = Zeroizing::new(pem);
        let passphrase = Zeroizing::new(passphrase);
        let key = import_ssh_key_pem(label, &pem, Some(&passphrase), true)?;
        Ok(self.edit(|vault| {
            if vault
                .keys
                .iter()
                .any(|k| k.fingerprint_sha256 == key.fingerprint_sha256)
            {
                bail!("That key is already saved");
            }
            vault.keys.push(key);
            Ok(())
        })?)
    }

    /// Adds what a Termius export (`tools/termius/export.py`) or a CSV file contains.
    pub fn import_hosts(&self, data: Vec<u8>) -> Result<ImportSummary> {
        let data = Zeroizing::new(data);
        Ok(self.edit(|vault| {
            let (hosts, keys, duplicates, skipped) = if data.trim_ascii_start().starts_with(b"{") {
                let r = import_termius(vault, &data)?;
                (r.hosts, r.keys, r.duplicates, r.skipped)
            } else {
                let r = import_csv(vault, &data)?;
                (r.added, 0, r.duplicates, r.skipped)
            };
            Ok(ImportSummary {
                hosts: hosts as u32,
                keys: keys as u32,
                duplicates: duplicates as u32,
                skipped: skipped as u32,
            })
        })?)
    }

    pub fn delete_key(&self, id: String) -> Result<()> {
        Ok(self.edit(|vault| {
            let id = parse_id(&id)?;
            vault.keys.retain(|k| k.id != id);
            vault.deleted_keys.insert(id, Utc::now());
            Ok(())
        })?)
    }

    pub fn snippets(&self) -> Vec<SnippetItem> {
        let open = self.lock();
        let snippets = open.vault.snippets.iter();
        snippets
            .map(|s| SnippetItem {
                label: s.label.clone(),
                command: s.command.clone(),
            })
            .collect()
    }

    pub fn connect(
        self: Arc<Self>,
        host_id: String,
        cols: u32,
        rows: u32,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<Session>> {
        let id = parse_id(&host_id)?;
        let (target, known_hosts) = self.target(id)?;
        let ssh = spawn_ssh_session(
            self.rt.handle(),
            Ok(target),
            cols,
            rows,
            known_hosts,
            Repaint::new(move || listener.changed()),
        );
        let app = self.clone();
        let save_os = Box::new(move |os| {
            // Only decorative: failing to save it is not worth telling the user.
            let _ = app.edit(|vault| {
                if let Some(host) = vault.hosts.iter_mut().find(|h| h.id == id) {
                    host.os = os;
                }
                Ok(())
            });
        });
        Ok(Session::new(
            ssh,
            cols,
            rows,
            self.host_key_saver(),
            save_os,
        ))
    }

    pub fn open_files(
        self: Arc<Self>,
        host_id: String,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<Files>> {
        let (target, known_hosts) = self.target(parse_id(&host_id)?)?;
        let repaint = Repaint::new(move || listener.changed());
        let sftp = spawn_sftp_session(self.rt.handle(), Ok(target), known_hosts, repaint);
        Ok(Files::new(sftp, self.host_key_saver()))
    }

    pub fn tunnels(&self) -> Vec<TunnelItem> {
        let open = self.lock();
        let rules = open.vault.forwards.iter();
        rules
            .map(|r| TunnelItem {
                id: r.id.to_string(),
                label: r.label.clone(),
                host_id: r.host_id.to_string(),
                kind: match r.kind {
                    ForwardKind::Local => TunnelKind::Local,
                    ForwardKind::Remote => TunnelKind::Remote,
                    ForwardKind::Dynamic => TunnelKind::Socks,
                },
                bind_port: r.bind_port,
                target_host: r.target_host.clone(),
                target_port: r.target_port,
                summary: r.summary(),
            })
            .collect()
    }

    /// Creates or updates a tunnel. New ones listen on `127.0.0.1` only.
    pub fn save_tunnel(&self, item: TunnelItem) -> Result<()> {
        Ok(self.edit(|vault| {
            let host_id = parse_id(&item.host_id).context("Choose a host")?;
            if !vault.hosts.iter().any(|h| h.id == host_id) {
                bail!("That host no longer exists");
            }
            let socks = item.kind == TunnelKind::Socks;
            let target_host = item.target_host.trim();
            if item.bind_port == 0 || !socks && (target_host.is_empty() || item.target_port == 0) {
                bail!("Ports and destination are required");
            }
            let existing = if item.id.is_empty() {
                None
            } else {
                let id = parse_id(&item.id)?;
                let found = vault.forwards.iter().position(|r| r.id == id);
                Some(found.context("That tunnel no longer exists")?)
            };
            let mut rule = ForwardRule {
                id: existing.map_or_else(Uuid::new_v4, |i| vault.forwards[i].id),
                label: item.label.trim().to_string(),
                host_id,
                kind: match item.kind {
                    TunnelKind::Local => ForwardKind::Local,
                    TunnelKind::Remote => ForwardKind::Remote,
                    TunnelKind::Socks => ForwardKind::Dynamic,
                },
                bind_host: existing.map_or_else(
                    || "127.0.0.1".to_string(),
                    |i| vault.forwards[i].bind_host.clone(),
                ),
                bind_port: item.bind_port,
                target_host: target_host.to_string(),
                target_port: item.target_port,
                updated_at: Utc::now(),
            };
            if rule.label.is_empty() {
                rule.label = rule.summary();
            }
            match existing {
                Some(i) => vault.forwards[i] = rule,
                None => vault.forwards.push(rule),
            }
            Ok(())
        })?)
    }

    pub fn delete_tunnel(&self, id: String) -> Result<()> {
        Ok(self.edit(|vault| {
            let id = parse_id(&id)?;
            vault.forwards.retain(|r| r.id != id);
            vault.deleted_forwards.insert(id, Utc::now());
            Ok(())
        })?)
    }

    pub fn start_tunnel(
        self: Arc<Self>,
        id: String,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<Tunnel>> {
        let id = parse_id(&id)?;
        let rule = self
            .lock()
            .vault
            .forwards
            .iter()
            .find(|r| r.id == id)
            .cloned();
        let rule = rule.context("That tunnel no longer exists")?;
        let (target, known_hosts) = self.target(rule.host_id)?;
        let repaint = Repaint::new(move || listener.changed());
        let handle = spawn_forward(self.rt.handle(), Ok(target), rule, known_hosts, repaint);
        Ok(Tunnel::new(handle, self.host_key_saver()))
    }

    pub fn sync_enabled(&self) -> Result<bool> {
        Ok(self.sync_login()?.is_some())
    }

    /// Links this phone to the encrypted Gist, creating one if the account has none.
    pub fn sync_connect(&self, token: String, password: String) -> Result<()> {
        validate_master_password(&password)?;
        let token = token.trim().to_string();
        let local = self.lock().vault.clone();
        let (gist_id, remote) = self.rt.block_on(async {
            Ok::<_, anyhow::Error>(match find_existing_vault_gist(&token).await? {
                Some((id, content)) => (id, decode_encrypted_vault(&content, &password)?),
                None => {
                    let content = encode_encrypted_vault(&local, &password)?;
                    (create_vault_gist(&token, &content).await?, local)
                }
            })
        })?;
        let login = Zeroizing::new(
            serde_json::to_vec(&SyncLogin {
                token,
                gist_id,
                password,
            })
            .context("Could not store the sync settings")?,
        );
        local_vault::set_verified(&self.secrets, SYNC_ENTRY, &login)?;
        self.edit(|vault| {
            *vault = merge_vaults(vault, &remote);
            Ok(())
        })?;
        self.sync_now()
    }

    pub fn sync_now(&self) -> Result<()> {
        let login = self.sync_login()?.context("Sync is not set up")?;
        let local = self.lock().vault.clone();
        let merged = self.rt.block_on(push_vault_merged(
            &login.token,
            &login.gist_id,
            &local,
            &login.password,
        ))?;
        // Merging again keeps anything edited here while the request was running.
        Ok(self.edit(|vault| {
            *vault = merge_vaults(vault, &merged);
            Ok(())
        })?)
    }

    /// Forgets the token and password on this phone. The Gist and local hosts stay.
    pub fn sync_disconnect(&self) -> Result<()> {
        Ok(self.secrets.delete(SYNC_ENTRY)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Memory(Mutex<HashMap<String, Vec<u8>>>);

    impl SecretVault for Memory {
        fn get(&self, name: String) -> Result<Option<Vec<u8>>> {
            Ok(self.0.lock().unwrap().get(&name).cloned())
        }
        fn set(&self, name: String, secret: Vec<u8>) -> Result<()> {
            self.0.lock().unwrap().insert(name, secret);
            Ok(())
        }
        fn delete(&self, name: String) -> Result<()> {
            self.0.lock().unwrap().remove(&name);
            Ok(())
        }
    }

    fn item() -> HostItem {
        HostItem {
            id: String::new(),
            label: String::new(),
            hostname: " a.example ".into(),
            port: 2222,
            username: "me".into(),
            auth: HostAuth::Password,
            has_password: false,
            os: String::new(),
            group: "Prod".into(),
        }
    }

    #[test]
    fn hosts_survive_reopening_and_secrets_stay_encrypted() {
        let dir = std::env::temp_dir().join(format!("rustmius-mobile-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.to_string_lossy().to_string();
        let secrets = Arc::new(Memory::default());

        let app = Rustmius::open(path.clone(), secrets.clone()).unwrap();
        let id = app.save_host(item(), Some("hunter2".into())).unwrap();
        drop(app);
        let app = Rustmius::open(path.clone(), secrets).unwrap();
        let mut saved = app.hosts().remove(0);
        assert_eq!((saved.label.as_str(), saved.port), ("a.example", 2222));
        assert!(saved.has_password);
        assert_eq!(saved.group, "Prod");

        saved.group.clear();
        saved.label = "renamed".into();
        saved.auth = HostAuth::Unavailable;
        app.save_host(saved, None).unwrap();
        assert_eq!(app.hosts()[0].auth, HostAuth::Password);
        assert_eq!(app.hosts()[0].group, "");
        assert!(app.hosts()[0].has_password);

        let bad = HostItem { port: 0, ..item() };
        assert!(app.save_host(bad, None).is_err());
        assert_eq!(app.hosts().len(), 1);

        app.delete_host(id).unwrap();
        assert!(app.hosts().is_empty());
        assert!(!app.sync_enabled().unwrap());
        for entry in std::fs::read_dir(&dir).unwrap() {
            let data = std::fs::read(entry.unwrap().path()).unwrap();
            assert!(!data.windows(7).any(|w| w == b"hunter2"));
        }
        // Another phone, without the key, cannot open it.
        assert!(Rustmius::open(path, Arc::new(Memory::default())).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imports_a_termius_export_once() {
        let dir = std::env::temp_dir().join(format!("rustmius-mobile-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.to_string_lossy().to_string();
        let app = Rustmius::open(path, Arc::new(Memory::default())).unwrap();
        let export = br#"{"format":"rustmius-termius","version":1,"keys":[],"forwards":[],
            "snippets":[],"known_hosts":[],"hosts":[{"label":"web","address":"a.example",
            "port":22,"username":"me","password":"pw","key":null}]}"#;
        assert_eq!(app.import_hosts(export.to_vec()).unwrap().hosts, 1);
        assert_eq!(app.import_hosts(export.to_vec()).unwrap().duplicates, 1);
        assert_eq!(app.hosts().len(), 1);
        assert!(app.hosts()[0].has_password);
        assert!(app.import_hosts(b"{}".to_vec()).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tunnels_are_validated_and_stay_private_to_the_phone() {
        let dir = std::env::temp_dir().join(format!("rustmius-mobile-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.to_string_lossy().to_string();
        let app = Rustmius::open(path, Arc::new(Memory::default())).unwrap();
        let host_id = app.save_host(item(), None).unwrap();
        let tunnel = TunnelItem {
            id: String::new(),
            label: String::new(),
            host_id,
            kind: TunnelKind::Local,
            bind_port: 8080,
            target_host: "localhost".into(),
            target_port: 80,
            summary: String::new(),
        };
        app.save_tunnel(tunnel.clone()).unwrap();
        let mut saved = app.tunnels().remove(0);
        assert_eq!(saved.label, "127.0.0.1:8080 → localhost:80");

        saved.label = "web".into();
        app.save_tunnel(saved.clone()).unwrap();
        assert_eq!(
            (app.tunnels().len(), app.tunnels()[0].label.as_str()),
            (1, "web")
        );

        for bad in [
            TunnelItem {
                bind_port: 0,
                ..tunnel.clone()
            },
            TunnelItem {
                target_host: " ".into(),
                ..tunnel.clone()
            },
            TunnelItem {
                host_id: Uuid::new_v4().to_string(),
                ..tunnel
            },
        ] {
            assert!(app.save_tunnel(bad).is_err());
        }
        app.delete_tunnel(saved.id).unwrap();
        assert!(app.tunnels().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    struct Quiet;

    impl SessionListener for Quiet {
        fn changed(&self) {}
    }

    fn wait(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..1000 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("timed out: {what}");
    }

    /// Needs a disposable server on this computer: port, user and password in
    /// `RUSTMIUS_TEST_SSH` as `port:user:password`, with SFTP, forwarding and an
    /// HTTP server on the next port.
    #[test]
    #[ignore = "needs a disposable SSH server"]
    fn files_and_tunnels_against_a_real_server() {
        use crate::session::SessionState;
        use crate::tunnel::TunnelState;
        use std::io::{Read, Write};

        let config = std::env::var("RUSTMIUS_TEST_SSH").unwrap();
        let mut parts = config.splitn(3, ':');
        let port: u16 = parts.next().unwrap().parse().unwrap();
        let (user, password) = (parts.next().unwrap(), parts.next().unwrap());
        let dir = std::env::temp_dir().join(format!("rustmius-mobile-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.to_string_lossy().to_string();
        let app = Rustmius::open(path, Arc::new(Memory::default())).unwrap();
        let host = HostItem {
            hostname: "127.0.0.1".into(),
            port,
            username: user.into(),
            ..item()
        };
        let host_id = app.save_host(host, Some(password.into())).unwrap();

        let files = app
            .clone()
            .open_files(host_id.clone(), Arc::new(Quiet))
            .unwrap();
        wait("host key question", || files.prompt().is_some());
        files.answer_host_key(true).unwrap();
        wait("first listing", || !files.view().busy);
        assert_eq!(files.view().state, SessionState::Connected);
        let folder = format!("test-{}", Uuid::new_v4());
        files.create_folder(folder.clone()).unwrap();
        wait("create", || !files.view().busy);
        files.enter(folder.clone());
        wait("enter", || {
            files.view().path.ends_with(&folder) && !files.view().busy
        });

        let content: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let source = dir.join("up");
        std::fs::write(&source, &content).unwrap();
        files
            .upload(source.to_string_lossy().into(), "a.bin".into())
            .unwrap();
        wait("upload", || !files.view().busy);
        assert!(!source.exists());
        assert_eq!(files.view().files.len(), 1);
        std::fs::write(&source, "other").unwrap();
        assert!(
            files
                .upload(source.to_string_lossy().into(), "a.bin".into())
                .is_err()
        );

        files.rename("a.bin".into(), "b.bin".into()).unwrap();
        wait("rename", || !files.view().busy);
        let target = dir.join("down");
        files.download("b.bin".into(), target.to_string_lossy().into());
        wait("download", || !files.view().busy);
        assert_eq!(files.take_download().unwrap().name, "b.bin");
        assert!(std::fs::read(&target).unwrap() == content);

        files.download("missing".into(), dir.join("none").to_string_lossy().into());
        wait("failed download", || !files.view().busy);
        assert!(files.take_error().is_some() && files.take_download().is_none());

        assert!(files.up());
        wait("up", || {
            !files.view().path.ends_with(&folder) && !files.view().busy
        });
        files.delete(folder.clone(), true);
        wait("delete", || !files.view().busy);
        assert!(files.view().files.iter().all(|f| f.name != folder));
        files.disconnect();

        let free = || {
            let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            probe.local_addr().unwrap().port()
        };
        let get = |port: u16, request: &[u8]| {
            let mut tcp = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            tcp.write_all(request).unwrap();
            let mut answer = Vec::new();
            let _ = tcp.read_to_end(&mut answer);
            String::from_utf8_lossy(&answer).into_owned()
        };
        let mut socks = b"\x05\x01\x00\x05\x01\x00\x01\x7f\x00\x00\x01".to_vec();
        socks.extend((port + 1).to_be_bytes());
        socks.extend(b"GET / HTTP/1.0\r\n\r\n");
        for (kind, request) in [
            (TunnelKind::Local, b"GET / HTTP/1.0\r\n\r\n".to_vec()),
            (TunnelKind::Remote, b"GET / HTTP/1.0\r\n\r\n".to_vec()),
            (TunnelKind::Socks, socks),
        ] {
            let bind_port = free();
            app.save_tunnel(TunnelItem {
                id: String::new(),
                label: String::new(),
                host_id: host_id.clone(),
                kind,
                bind_port,
                target_host: "127.0.0.1".into(),
                target_port: port + 1,
                summary: String::new(),
            })
            .unwrap();
            let id = app.tunnels().remove(0).id;
            let tunnel = app
                .clone()
                .start_tunnel(id.clone(), Arc::new(Quiet))
                .unwrap();
            wait("tunnel", || tunnel.state() != TunnelState::Starting);
            // The host key was already trusted above, so nothing is asked again.
            assert_eq!(tunnel.state(), TunnelState::Active);
            assert!(get(bind_port, &request).contains("tunnel-ok"), "{kind:?}");
            tunnel.stop();
            wait("port closed", || {
                std::net::TcpStream::connect(("127.0.0.1", bind_port)).is_err()
            });
            app.delete_tunnel(id).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
