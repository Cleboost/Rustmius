//! The encrypted vault, its sync, and opening sessions from it.

use crate::session::{Session, SessionListener};
use crate::{MobileError, Result};
use anyhow::{Context, bail};
use chrono::Utc;
use rustmius_core::core::ssh::spawn_ssh_session;
use rustmius_core::repaint::Repaint;
use rustmius_core::storage::gist_sync::{
    create_vault_gist, decode_encrypted_vault, encode_encrypted_vault, find_existing_vault_gist,
    merge_vaults, push_vault_merged,
};
use rustmius_core::storage::jump::resolve_target;
use rustmius_core::storage::keychain::import_ssh_key_pem;
use rustmius_core::storage::known_hosts::KnownHostEntry;
use rustmius_core::storage::local_vault::{self, OpenVault, SecretStore, VaultKey};
use rustmius_core::storage::store::validate_master_password;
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
            })
            .collect();
        hosts.sort_by_key(|h| h.label.to_lowercase());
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
        let (target, known_hosts) = {
            let open = self.lock();
            let host = open.vault.hosts.iter().find(|h| h.id == id);
            let host = host.context("That host no longer exists")?;
            let target = resolve_target(&open.vault, &[], host);
            (target, open.vault.known_hosts.clone())
        };
        let repaint = Repaint::new(move || listener.changed());
        let ssh = spawn_ssh_session(self.rt.handle(), target, cols, rows, known_hosts, repaint);
        Ok(Session::new(
            ssh,
            cols,
            rows,
            Box::new(move |entry| self.trust(entry)),
        ))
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

        saved.label = "renamed".into();
        saved.auth = HostAuth::Unavailable;
        app.save_host(saved, None).unwrap();
        assert_eq!(app.hosts()[0].auth, HostAuth::Password);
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
}
