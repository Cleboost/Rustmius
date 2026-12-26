//! Imports the file written by `tools/termius/export.py`.

use super::forward::{ForwardKind, ForwardRule};
use super::keychain::import_ssh_key_pem;
use super::known_hosts::parse_known_hosts;
use super::snippet::Snippet;
use super::{AuthMethod, Host, Vault};
use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct Export {
    format: String,
    version: u32,
    keys: Vec<Key>,
    hosts: Vec<ExportedHost>,
    forwards: Vec<Forward>,
    snippets: Vec<ExportedSnippet>,
    known_hosts: Vec<String>,
}

#[derive(Deserialize)]
struct Key {
    label: String,
    private_key: String,
    passphrase: String,
}

#[derive(Deserialize)]
struct ExportedHost {
    label: String,
    /// Missing in files made before groups were exported.
    #[serde(default)]
    group: String,
    address: String,
    port: u32,
    username: String,
    password: String,
    /// Index into `keys`.
    key: Option<usize>,
}

#[derive(Deserialize)]
struct Forward {
    label: String,
    /// Index into `hosts`.
    host: usize,
    kind: ForwardKind,
    bind_host: String,
    bind_port: u32,
    target_host: String,
    target_port: u32,
}

#[derive(Deserialize)]
struct ExportedSnippet {
    label: String,
    command: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TermiusImport {
    pub hosts: usize,
    pub keys: usize,
    pub forwards: usize,
    pub snippets: usize,
    pub known_hosts: usize,
    /// Items already in the vault.
    pub duplicates: usize,
    /// Items that could not be used, such as keys in an unsupported format.
    pub skipped: usize,
}

fn valid_port(port: u32) -> Option<u16> {
    u16::try_from(port).ok().filter(|p| *p >= 1)
}

pub fn import_termius(vault: &mut Vault, data: &[u8]) -> Result<TermiusImport> {
    let export: Export = serde_json::from_slice(data).context("Not a Termius export file")?;
    if export.format != "rustmius-termius" || export.version != 1 {
        bail!("Unsupported Termius export version");
    }
    let mut result = TermiusImport::default();

    let mut key_ids = Vec::new();
    for key in &export.keys {
        let passphrase = Some(key.passphrase.as_str());
        let id = match import_ssh_key_pem(key.label.clone(), &key.private_key, passphrase, true) {
            Err(e) => {
                tracing::warn!("Skipped Termius key \"{}\": {e:#}", key.label);
                result.skipped += 1;
                None
            }
            Ok(entry) => {
                let known = |k: &&_| fingerprint(k) == fingerprint(&entry);
                if let Some(existing) = vault.keys.iter().find(known) {
                    result.duplicates += 1;
                    Some(existing.id)
                } else {
                    result.keys += 1;
                    let id = entry.id;
                    vault.keys.push(entry);
                    Some(id)
                }
            }
        };
        key_ids.push(id);
    }

    let mut host_ids: Vec<Option<Uuid>> = Vec::new();
    for item in export.hosts {
        let address = item.address.trim();
        let (Some(port), false) = (valid_port(item.port), address.is_empty()) else {
            result.skipped += 1;
            host_ids.push(None);
            continue;
        };
        let username = match item.username.trim() {
            "" => "root",
            name => name,
        };
        let known = |h: &&Host| {
            h.hostname.eq_ignore_ascii_case(address) && h.port == port && h.username == username
        };
        if let Some(existing) = vault.hosts.iter().find(known) {
            result.duplicates += 1;
            host_ids.push(Some(existing.id));
            continue;
        }
        let label = match item.label.trim() {
            "" => address,
            label => label,
        };
        let mut host = Host::new(label, address, username);
        host.port = port;
        host.group_id = vault.group_named(&item.group);
        if !item.password.is_empty() {
            host.auth = AuthMethod::Password;
            host.password = Some(item.password);
        }
        if let Some(key_id) = item.key.and_then(|i| key_ids.get(i).copied().flatten()) {
            host.auth = AuthMethod::Keychain { key_id };
        }
        host_ids.push(Some(host.id));
        vault.hosts.push(host);
        result.hosts += 1;
    }

    for item in export.forwards {
        let dynamic = item.kind == ForwardKind::Dynamic;
        let target_port = if dynamic {
            Some(0)
        } else {
            valid_port(item.target_port)
        };
        let host_id = host_ids.get(item.host).copied().flatten();
        let (Some(host_id), Some(bind_port), Some(target_port)) =
            (host_id, valid_port(item.bind_port), target_port)
        else {
            result.skipped += 1;
            continue;
        };
        let mut rule = ForwardRule {
            id: Uuid::new_v4(),
            label: item.label,
            host_id,
            kind: item.kind,
            bind_host: item.bind_host,
            bind_port,
            target_host: if dynamic {
                String::new()
            } else {
                item.target_host
            },
            target_port,
            updated_at: Utc::now(),
        };
        if vault
            .forwards
            .iter()
            .any(|r| r.host_id == host_id && r.kind == rule.kind && r.summary() == rule.summary())
        {
            result.duplicates += 1;
            continue;
        }
        if rule.label.trim().is_empty() {
            rule.label = rule.summary();
        }
        vault.forwards.push(rule);
        result.forwards += 1;
    }

    for item in export.snippets {
        if vault.snippets.iter().any(|s| s.command == item.command) {
            result.duplicates += 1;
            continue;
        }
        let first_line = item.command.trim().lines().next().unwrap_or_default();
        let label = match item.label.trim() {
            "" => first_line,
            label => label,
        };
        vault.snippets.push(Snippet {
            id: Uuid::new_v4(),
            label: label.to_string(),
            command: item.command.clone(),
            updated_at: Utc::now(),
        });
        result.snippets += 1;
    }

    // A key already trusted here always wins over the imported one.
    for entry in parse_known_hosts(&export.known_hosts.join("\n")) {
        if entry.host.contains(['*', '?', '!']) || entry.fingerprint_sha256 == "unknown" {
            result.skipped += 1;
        } else if vault.known_hosts.iter().any(|k| {
            k.host.eq_ignore_ascii_case(&entry.host)
                && k.port == entry.port
                && k.algorithm == entry.algorithm
        }) {
            result.duplicates += 1;
        } else {
            vault.known_hosts.push(entry);
            result.known_hosts += 1;
        }
    }
    Ok(result)
}

fn fingerprint(key: &super::keychain::SshKeyEntry) -> &str {
    &key.fingerprint_sha256
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::{Algorithm, PrivateKey};

    fn sample() -> (String, String) {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let pem = key.to_openssh(Default::default()).unwrap().to_string();
        let public = key.public_key().to_openssh().unwrap();
        (pem, public)
    }

    fn export(pem: &str, public: &str) -> Vec<u8> {
        serde_json::json!({
            "format": "rustmius-termius",
            "version": 1,
            "keys": [
                {"label": "broken", "private_key": "junk", "passphrase": ""},
                {"label": "main", "private_key": pem, "passphrase": ""},
            ],
            "hosts": [
                {"label": "", "group": "Prod/Web", "address": "a.example", "port": 2222, "username": "me",
                 "password": "", "key": 1},
                {"label": "b", "address": "b.example", "port": 22, "username": "",
                 "password": "pw", "key": 0},
                {"label": "empty", "address": " ", "port": 22, "username": "",
                 "password": "", "key": null},
            ],
            "forwards": [
                {"label": "", "host": 0, "kind": "Local", "bind_host": "127.0.0.1",
                 "bind_port": 8080, "target_host": "db", "target_port": 5432},
                {"label": "orphan", "host": 2, "kind": "Dynamic", "bind_host": "127.0.0.1",
                 "bind_port": 1080, "target_host": "", "target_port": 0},
            ],
            "snippets": [{"label": "", "command": "uptime\ndf -h"}],
            "known_hosts": [
                format!("[a.example]:2222 {public}"),
                format!("*.example {public}"),
                format!("@revoked b.example {public}"),
            ],
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn imports_everything_linked_and_is_repeatable() {
        let (pem, public) = sample();
        let data = export(&pem, &public);
        let mut vault = Vault::new();
        let first = import_termius(&mut vault, &data).unwrap();
        assert_eq!(
            first,
            TermiusImport {
                hosts: 2,
                keys: 1,
                forwards: 1,
                snippets: 1,
                known_hosts: 1,
                duplicates: 0,
                skipped: 4,
            }
        );
        let (a, b) = (&vault.hosts[0], &vault.hosts[1]);
        assert_eq!(a.label, "a.example");
        assert_eq!(vault.group_name(a.group_id), Some("Prod/Web"));
        assert_eq!(b.group_id, None);
        assert_eq!(
            a.auth,
            AuthMethod::Keychain {
                key_id: vault.keys[0].id
            }
        );
        // Its key was unusable, so the password is what remains.
        assert_eq!(b.auth, AuthMethod::Password);
        assert_eq!(vault.forwards[0].host_id, a.id);
        assert_eq!(vault.snippets[0].label, "uptime");
        assert_eq!(vault.known_hosts[0].port, 2222);

        let before = vault.clone();
        let second = import_termius(&mut vault, &data).unwrap();
        assert_eq!((second.duplicates, second.hosts), (6, 0));
        assert_eq!(vault, before);
    }

    #[test]
    fn an_already_trusted_host_key_is_not_replaced() {
        let (pem, public) = sample();
        let mut vault = Vault::new();
        import_termius(&mut vault, &export(&pem, &public)).unwrap();
        let trusted = vault.known_hosts.clone();
        let (_, other) = sample();
        import_termius(&mut vault, &export(&pem, &other)).unwrap();
        assert_eq!(vault.known_hosts, trusted);
    }

    #[test]
    fn rejects_other_files() {
        for bad in ["{}", "[]", "Label,Host"] {
            assert!(import_termius(&mut Vault::new(), bad.as_bytes()).is_err());
        }
    }
}
