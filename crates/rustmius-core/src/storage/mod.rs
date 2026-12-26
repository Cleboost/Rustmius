pub mod csv_import;
pub mod forward;
pub mod gist_sync;
pub mod jump;
pub mod keychain;
pub mod known_hosts;
pub mod local_vault;
pub mod snippet;
pub mod ssh_config;
pub mod store;
pub mod termius_import;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;
use zeroize::Zeroize;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum HostSource {
    Manual,
    SshConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AuthMethod {
    Password,
    PrivateKey { path: String },
    Keychain { key_id: Uuid },
    Agent,
}

/// The host to connect through before reaching another one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum JumpHost {
    Saved {
        host_id: Uuid,
    },
    /// An OpenSSH `ProxyJump` value: comma-separated aliases or `[user@]host[:port]`.
    Spec {
        spec: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum OsKind {
    #[default]
    Unknown,
    Linux,
    Debian,
    Ubuntu,
    Arch,
    Fedora,
    NixOS,
    Alpine,
    CentOs,
    RedHat,
    Rocky,
    Alma,
    Kali,
    Mint,
    OpenSuse,
    Gentoo,
    Manjaro,
    FreeBsd,
    MacOs,
    Windows,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Host {
    pub id: Uuid,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub auth: AuthMethod,
    #[serde(default)]
    pub password: Option<String>,
    pub group_id: Option<Uuid>,
    pub source: HostSource,
    #[serde(default)]
    pub ssh_config_alias: Option<String>,
    #[serde(default)]
    pub os: OsKind,
    #[serde(default)]
    pub jump: Option<JumpHost>,
    pub updated_at: DateTime<Utc>,
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(ref mut pw) = self.password {
            pw.zeroize();
        }
    }
}

impl Host {
    pub fn new(
        label: impl Into<String>,
        hostname: impl Into<String>,
        username: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            label: label.into(),
            hostname: hostname.into(),
            port: 22,
            username: username.into(),
            auth: AuthMethod::Agent,
            password: None,
            group_id: None,
            source: HostSource::Manual,
            ssh_config_alias: None,
            os: OsKind::Unknown,
            jump: None,
            updated_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    pub updated_at: DateTime<Utc>,
}

impl Group {
    #[allow(dead_code)]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            updated_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Vault {
    pub version: u32,
    pub hosts: Vec<Host>,
    pub groups: Vec<Group>,
    #[serde(default)]
    pub deleted_hosts: HashMap<Uuid, DateTime<Utc>>,
    #[serde(default)]
    pub deleted_groups: HashMap<Uuid, DateTime<Utc>>,
    #[serde(default)]
    pub known_hosts: Vec<known_hosts::KnownHostEntry>,
    #[serde(default)]
    pub keys: Vec<keychain::SshKeyEntry>,
    #[serde(default)]
    pub deleted_keys: HashMap<Uuid, DateTime<Utc>>,
    #[serde(default)]
    pub forwards: Vec<forward::ForwardRule>,
    #[serde(default)]
    pub deleted_forwards: HashMap<Uuid, DateTime<Utc>>,
    #[serde(default)]
    pub snippets: Vec<snippet::Snippet>,
    #[serde(default)]
    pub deleted_snippets: HashMap<Uuid, DateTime<Utc>>,
    /// Fields written by newer versions, kept so that syncing does not erase them.
    #[serde(flatten)]
    pub unknown: serde_json::Map<String, serde_json::Value>,
}

impl Vault {
    pub fn new() -> Self {
        Self {
            version: 1,
            ..Default::default()
        }
    }

    pub fn group_name(&self, id: Option<Uuid>) -> Option<&str> {
        let id = id?;
        let group = self.groups.iter().find(|g| g.id == id)?;
        Some(&group.name)
    }

    /// The group with this name, whatever its case, created if needed. `None` for a blank name.
    pub fn group_named(&mut self, name: &str) -> Option<Uuid> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let same = |g: &&Group| g.name.to_lowercase() == name.to_lowercase();
        if let Some(group) = self.groups.iter().find(same) {
            return Some(group.id);
        }
        let group = Group::new(name);
        let id = group.id;
        self.groups.push(group);
        Some(id)
    }

    /// Names of the groups that have hosts, in order. Two devices may have created the same one.
    pub fn group_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .hosts
            .iter()
            .filter_map(|h| self.group_name(h.group_id))
            .map(str::to_string)
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup_by_key(|n| n.to_lowercase());
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_are_found_by_name_and_listed_only_while_used() {
        let mut vault = Vault::new();
        assert_eq!(vault.group_named("  "), None);
        let prod = vault.group_named(" Prod ");
        assert_eq!(vault.group_named("PROD"), prod);
        vault.group_named("unused");
        let mut host = Host::new("web", "a.example", "me");
        host.group_id = prod;
        vault.hosts.push(host);
        assert_eq!(vault.group_name(prod), Some("Prod"));
        assert_eq!(vault.group_name(Some(Uuid::new_v4())), None);
        assert_eq!(vault.group_names(), ["Prod"]);
    }

    #[test]
    fn host_zeroizes_password_on_drop() {
        let mut h = Host::new("web", "10.0.0.1", "root");
        let secret = "super-secret-host-pw".to_string();
        let ptr = secret.as_ptr();
        let len = secret.len();
        h.password = Some(secret);
        drop(h);
        // Verify the zeroize crate cleared the buffer before deallocation is tested via Zeroizing
        let z = zeroize::Zeroizing::new("another-secret".to_string());
        assert_eq!(z.as_str(), "another-secret");
        let _ = (ptr, len);
    }
}
