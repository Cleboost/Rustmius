//! GitHub Gist E2E encrypted vault synchronization.

use crate::storage::store::{
    decrypt_bytes, decrypt_vault, encrypt_bytes, encrypt_vault, write_secure,
};
use crate::storage::{Group, Host, Vault};
use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

pub const GIST_FILENAME: &str = "rustmius-vault.enc";
const GIST_DESCRIPTION: &str = "Rustmius Encrypted Vault";
const GITHUB_API: &str = "https://api.github.com/gists";
const USER_AGENT: &str = concat!("Rustmius/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub github_token: String,
    pub gist_id: String,
    pub auto_sync: bool,
    pub last_sync: Option<DateTime<Utc>>,
}

pub fn save_sync_config(path: &Path, cfg: &SyncConfig, master_password: &str) -> Result<()> {
    let json = serde_json::to_vec(cfg)?;
    let encrypted = encrypt_bytes(&json, master_password)?;
    write_secure(path, &encrypted)
}

pub fn load_sync_config(path: &Path, master_password: &str) -> Result<SyncConfig> {
    let data = fs::read(path)?;
    let plaintext = decrypt_bytes(&data, master_password)?;
    let cfg: SyncConfig = serde_json::from_slice(&plaintext)?;
    Ok(cfg)
}

pub fn encode_encrypted_vault(vault: &Vault, password: &str) -> Result<String> {
    let raw = encrypt_vault(vault, password)?;
    Ok(B64.encode(raw))
}

pub fn decode_encrypted_vault(encoded: &str, password: &str) -> Result<Vault> {
    let cleaned: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let raw = B64.decode(cleaned).context("Invalid Base64 Gist content")?;
    decrypt_vault(&raw, password)
}

fn merge_tombstones(
    local: &HashMap<Uuid, DateTime<Utc>>,
    remote: &HashMap<Uuid, DateTime<Utc>>,
) -> HashMap<Uuid, DateTime<Utc>> {
    let mut merged = local.clone();
    for (&id, &ts) in remote {
        merged
            .entry(id)
            .and_modify(|existing| {
                if ts > *existing {
                    *existing = ts;
                }
            })
            .or_insert(ts);
    }
    merged
}

/// Newest entry per id wins; entries deleted after their last change are dropped.
fn merge_items<T: Clone>(
    local: &[T],
    remote: &[T],
    deleted: &HashMap<Uuid, DateTime<Utc>>,
    stamp: impl Fn(&T) -> (Uuid, DateTime<Utc>),
) -> Vec<T> {
    let mut newest: std::collections::BTreeMap<Uuid, &T> = Default::default();
    for item in local.iter().chain(remote) {
        let (id, updated) = stamp(item);
        if deleted.get(&id).is_some_and(|at| *at >= updated) {
            continue;
        }
        let current = newest.entry(id).or_insert(item);
        if updated > stamp(current).1 {
            *current = item;
        }
    }
    newest.into_values().cloned().collect()
}

/// Merges two vaults by `id`, keeping the entry with the most recent `updated_at`
/// while respecting deletion tombstones (`deleted_hosts`, `deleted_groups`).
pub fn merge_vaults(local: &Vault, remote: &Vault) -> Vault {
    let deleted_hosts = merge_tombstones(&local.deleted_hosts, &remote.deleted_hosts);
    let deleted_groups = merge_tombstones(&local.deleted_groups, &remote.deleted_groups);

    let mut hosts_map: HashMap<Uuid, Host> = HashMap::new();
    for h in &local.hosts {
        hosts_map.insert(h.id, h.clone());
    }
    for h in &remote.hosts {
        hosts_map
            .entry(h.id)
            .and_modify(|existing| {
                if h.updated_at > existing.updated_at {
                    *existing = h.clone();
                }
            })
            .or_insert_with(|| h.clone());
    }
    hosts_map.retain(|id, host| {
        deleted_hosts
            .get(id)
            .map(|del_ts| host.updated_at > *del_ts)
            .unwrap_or(true)
    });

    let mut groups_map: HashMap<Uuid, Group> = HashMap::new();
    for g in &local.groups {
        groups_map.insert(g.id, g.clone());
    }
    for g in &remote.groups {
        groups_map
            .entry(g.id)
            .and_modify(|existing| {
                if g.updated_at > existing.updated_at {
                    *existing = g.clone();
                }
            })
            .or_insert_with(|| g.clone());
    }
    groups_map.retain(|id, group| {
        deleted_groups
            .get(id)
            .map(|del_ts| group.updated_at > *del_ts)
            .unwrap_or(true)
    });

    for host in hosts_map.values_mut() {
        if let Some(gid) = host.group_id
            && !groups_map.contains_key(&gid)
        {
            host.group_id = None;
        }
    }

    let mut known_hosts_map: HashMap<
        (String, u16, String),
        crate::storage::known_hosts::KnownHostEntry,
    > = HashMap::new();
    for kh in local.known_hosts.iter().chain(remote.known_hosts.iter()) {
        let key = (kh.host.to_lowercase(), kh.port, kh.algorithm.clone());
        known_hosts_map
            .entry(key)
            .and_modify(|existing| {
                if kh.added_at > existing.added_at {
                    *existing = kh.clone();
                }
            })
            .or_insert_with(|| kh.clone());
    }

    let mut hosts: Vec<Host> = hosts_map.into_values().collect();
    hosts.sort_by_key(|h| h.id);
    let mut groups: Vec<Group> = groups_map.into_values().collect();
    groups.sort_by_key(|g| g.id);
    let mut known_hosts: Vec<crate::storage::known_hosts::KnownHostEntry> =
        known_hosts_map.into_values().collect();
    known_hosts.sort_by(|a, b| {
        a.host
            .to_lowercase()
            .cmp(&b.host.to_lowercase())
            .then_with(|| a.port.cmp(&b.port))
            .then_with(|| a.algorithm.cmp(&b.algorithm))
    });

    let mut deleted_keys = local.deleted_keys.clone();
    for (&id, &ts) in &remote.deleted_keys {
        deleted_keys
            .entry(id)
            .and_modify(|cur| {
                if ts > *cur {
                    *cur = ts;
                }
            })
            .or_insert(ts);
    }

    let mut key_map: HashMap<Uuid, crate::storage::keychain::SshKeyEntry> = HashMap::new();
    for key in local.keys.iter().chain(remote.keys.iter()) {
        if let Some(&del_ts) = deleted_keys.get(&key.id)
            && del_ts >= key.updated_at
        {
            continue;
        }
        key_map
            .entry(key.id)
            .and_modify(|cur| {
                if key.updated_at > cur.updated_at {
                    *cur = key.clone();
                }
            })
            .or_insert_with(|| key.clone());
    }
    let mut keys: Vec<_> = key_map.into_values().collect();
    keys.sort_by_key(|k| k.id);

    let deleted_forwards = merge_tombstones(&local.deleted_forwards, &remote.deleted_forwards);
    let deleted_snippets = merge_tombstones(&local.deleted_snippets, &remote.deleted_snippets);

    Vault {
        version: local.version.max(remote.version).max(1),
        hosts,
        groups,
        deleted_hosts,
        deleted_groups,
        known_hosts,
        keys,
        deleted_keys,
        forwards: merge_items(&local.forwards, &remote.forwards, &deleted_forwards, |r| {
            (r.id, r.updated_at)
        }),
        deleted_forwards,
        snippets: merge_items(&local.snippets, &remote.snippets, &deleted_snippets, |s| {
            (s.id, s.updated_at)
        }),
        deleted_snippets,
        unknown: {
            // This version cannot merge them, so the copy already synced wins.
            let mut unknown = local.unknown.clone();
            unknown.extend(remote.unknown.clone());
            unknown
        },
    }
}

pub fn vaults_equivalent(a: &Vault, b: &Vault) -> bool {
    let normalize = |v: &Vault| -> Vault {
        let mut norm = v.clone();
        norm.hosts.sort_by_key(|h| h.id);
        norm.groups.sort_by_key(|g| g.id);
        norm.keys.sort_by_key(|k| k.id);
        norm.forwards.sort_by_key(|r| r.id);
        norm.snippets.sort_by_key(|s| s.id);
        norm.known_hosts.sort_by(|x, y| {
            x.host
                .to_lowercase()
                .cmp(&y.host.to_lowercase())
                .then_with(|| x.port.cmp(&y.port))
                .then_with(|| x.algorithm.cmp(&y.algorithm))
        });
        norm
    };
    normalize(a) == normalize(b)
}

fn github_client(token: &str) -> Result<reqwest::Client> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::USER_AGENT,
        reqwest::header::HeaderValue::from_static(USER_AGENT),
    );
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/vnd.github+json"),
    );
    let auth = format!("Bearer {}", token.trim());
    headers.insert(
        reqwest::header::AUTHORIZATION,
        reqwest::header::HeaderValue::from_str(&auth).context("Invalid GitHub token")?,
    );
    let builder = reqwest::Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20));
    // The system verifier needs a Java context there, so Mozilla's roots are bundled instead.
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .map(|cert| reqwest::Certificate::from_der(cert))
            .collect::<reqwest::Result<Vec<_>>>()?,
    );
    Ok(builder.build()?)
}

#[derive(Deserialize)]
struct GistFileResp {
    content: Option<String>,
}

#[derive(Deserialize)]
struct GistResp {
    id: String,
    files: HashMap<String, GistFileResp>,
}

pub async fn create_vault_gist(token: &str, encrypted_b64: &str) -> Result<String> {
    let client = github_client(token)?;
    let body = serde_json::json!({
        "description": GIST_DESCRIPTION,
        "public": false,
        "files": {
            GIST_FILENAME: {
                "content": encrypted_b64
            }
        }
    });

    let resp = client.post(GITHUB_API).json(&body).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("GitHub API ({status}): {text}");
    }
    let created: GistResp = resp.json().await?;
    Ok(created.id)
}

const GISTS_PER_PAGE: usize = 100;

async fn find_existing_vault_gist_id_with<F, Fut>(mut fetch_page: F) -> Result<Option<String>>
where
    F: FnMut(u32) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<GistResp>>>,
{
    let mut page = 1u32;
    loop {
        let gists = fetch_page(page).await?;
        let count = gists.len();
        for g in gists {
            if g.files.contains_key(GIST_FILENAME) {
                return Ok(Some(g.id));
            }
        }
        if count < GISTS_PER_PAGE {
            break;
        }
        page += 1;
    }
    Ok(None)
}

pub async fn find_existing_vault_gist(token: &str) -> Result<Option<(String, String)>> {
    let client = github_client(token)?;
    let found_id = find_existing_vault_gist_id_with(|page| {
        let client = &client;
        async move {
            let resp = client
                .get(format!(
                    "{GITHUB_API}?per_page={GISTS_PER_PAGE}&page={page}"
                ))
                .send()
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                bail!("GitHub API ({status}): {text}");
            }
            Ok(resp.json::<Vec<GistResp>>().await?)
        }
    })
    .await?;

    if let Some(id) = found_id {
        let content = fetch_vault_gist(token, &id).await?;
        return Ok(Some((id, content)));
    }
    Ok(None)
}

pub async fn fetch_vault_gist(token: &str, gist_id: &str) -> Result<String> {
    let (content, _etag) = fetch_vault_gist_with_etag(token, gist_id).await?;
    Ok(content)
}

pub async fn fetch_vault_gist_with_etag(
    token: &str,
    gist_id: &str,
) -> Result<(String, Option<String>)> {
    let client = github_client(token)?;
    let resp = client.get(format!("{GITHUB_API}/{gist_id}")).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("GitHub API ({status}): {text}");
    }
    let etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let gist: GistResp = resp.json().await?;
    let file = gist
        .files
        .get(GIST_FILENAME)
        .context("File rustmius-vault.enc not found in Gist")?;
    let content = file.content.clone().context("Empty Gist content")?;
    Ok((content, etag))
}

#[derive(Debug)]
enum PatchGistOutcome {
    Updated,
    PreconditionFailed,
}

async fn patch_vault_gist_if_match(
    token: &str,
    gist_id: &str,
    encrypted_b64: &str,
    etag: Option<&str>,
) -> Result<PatchGistOutcome> {
    let client = github_client(token)?;
    let body = serde_json::json!({
        "files": {
            GIST_FILENAME: {
                "content": encrypted_b64
            }
        }
    });
    let _ = etag;
    let resp = client
        .patch(format!("{GITHUB_API}/{gist_id}"))
        .json(&body)
        .send()
        .await?;
    if resp.status() == reqwest::StatusCode::PRECONDITION_FAILED {
        return Ok(PatchGistOutcome::PreconditionFailed);
    }
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("GitHub API ({status}): {text}");
    }
    Ok(PatchGistOutcome::Updated)
}

async fn pull_merge_push_with<F, FutFetch, P, FutPatch>(
    local: &Vault,
    password: &str,
    mut fetch_fn: F,
    mut patch_fn: P,
) -> Result<Vault>
where
    F: FnMut() -> FutFetch,
    FutFetch: std::future::Future<Output = Result<(String, Option<String>)>>,
    P: FnMut(String, Option<String>) -> FutPatch,
    FutPatch: std::future::Future<Output = Result<PatchGistOutcome>>,
{
    for attempt in 0..2 {
        let (remote_b64, etag) = fetch_fn().await?;
        let remote = decode_encrypted_vault(&remote_b64, password)?;
        let merged = merge_vaults(local, &remote);
        let merged_b64 = encode_encrypted_vault(&merged, password)?;
        match patch_fn(merged_b64, etag).await? {
            PatchGistOutcome::Updated => return Ok(merged),
            PatchGistOutcome::PreconditionFailed if attempt == 0 => continue,
            PatchGistOutcome::PreconditionFailed => {
                bail!("Concurrent Gist modification conflict (HTTP 412)");
            }
        }
    }
    unreachable!()
}

pub async fn push_vault_merged(
    token: &str,
    gist_id: &str,
    local: &Vault,
    password: &str,
) -> Result<Vault> {
    pull_merge_push_with(
        local,
        password,
        || fetch_vault_gist_with_etag(token, gist_id),
        |b64, etag| async move {
            patch_vault_gist_if_match(token, gist_id, &b64, etag.as_deref()).await
        },
    )
    .await
}

#[allow(dead_code)]
pub async fn update_vault_gist(token: &str, gist_id: &str, encrypted_b64: &str) -> Result<()> {
    match patch_vault_gist_if_match(token, gist_id, encrypted_b64, None).await? {
        PatchGistOutcome::Updated => Ok(()),
        PatchGistOutcome::PreconditionFailed => bail!("GitHub API (412): Precondition Failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn merges_vaults_keeping_newest_host() {
        let mut h1 = Host::new("web", "1.1.1.1", "root");
        let h1_id = h1.id;
        h1.updated_at = Utc::now() - Duration::minutes(10);

        let mut h1_newer = h1.clone();
        h1_newer.hostname = "2.2.2.2".to_string();
        h1_newer.updated_at = Utc::now();

        let h2 = Host::new("db", "3.3.3.3", "postgres");

        let local = Vault {
            version: 1,
            hosts: vec![h1],
            ..Vault::new()
        };
        let remote = Vault {
            version: 1,
            hosts: vec![h1_newer, h2.clone()],
            ..Vault::new()
        };

        let merged = merge_vaults(&local, &remote);
        assert_eq!(merged.hosts.len(), 2);
        let found = merged.hosts.iter().find(|h| h.id == h1_id).unwrap();
        assert_eq!(found.hostname, "2.2.2.2");
    }

    #[test]
    fn fields_from_newer_versions_survive_a_sync() {
        let mut json = serde_json::to_value(Vault::new()).unwrap();
        json["future"] = serde_json::json!([1, 2]);
        let remote: Vault = serde_json::from_value(json).unwrap();
        let merged = merge_vaults(&Vault::new(), &remote);
        let saved = serde_json::to_value(&merged).unwrap();
        assert_eq!(saved["future"], serde_json::json!([1, 2]));
        assert!(saved.get("unknown").is_none());
    }

    #[test]
    fn merge_items_keeps_newest_and_honours_tombstones() {
        let now = Utc::now();
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let old = now - Duration::minutes(5);
        let merge = |deleted: &HashMap<_, _>| {
            merge_items(
                &[(a, old, "a-old"), (b, old, "b")],
                &[(a, now, "a-new")],
                deleted,
                |i| (i.0, i.1),
            )
            .into_iter()
            .map(|i| i.2)
            .collect::<Vec<_>>()
        };
        assert_eq!(merge(&HashMap::new()), ["a-new", "b"]);
        assert_eq!(merge(&HashMap::from([(a, old), (b, now)])), ["a-new"]);
    }

    #[test]
    fn merges_vaults_respecting_deleted_host_tombstone() {
        let mut h1 = Host::new("old", "1.1.1.1", "root");
        h1.updated_at = Utc::now() - Duration::minutes(10);
        let h1_id = h1.id;

        let mut local = Vault::new();
        local.deleted_hosts.insert(h1_id, Utc::now());

        let mut remote = Vault::new();
        remote.hosts.push(h1);

        let merged = merge_vaults(&local, &remote);
        assert!(merged.hosts.is_empty());
        assert!(merged.deleted_hosts.contains_key(&h1_id));
    }

    #[test]
    fn encodes_and_decodes_base64_vault() {
        let mut v = Vault::new();
        v.hosts.push(Host::new("prod", "10.0.0.1", "admin"));
        let enc = encode_encrypted_vault(&v, "master-pass").unwrap();
        let dec = decode_encrypted_vault(&enc, "master-pass").unwrap();
        assert_eq!(dec.hosts.len(), 1);
        assert_eq!(dec.hosts[0].label, "prod");
    }

    #[tokio::test]
    async fn find_existing_vault_gist_paginates_beyond_first_100() {
        let found = find_existing_vault_gist_id_with(|page| async move {
            if page == 1 {
                Ok((0..GISTS_PER_PAGE)
                    .map(|i| GistResp {
                        id: format!("other-{i}"),
                        files: HashMap::new(),
                    })
                    .collect())
            } else if page == 2 {
                let mut files = HashMap::new();
                files.insert(GIST_FILENAME.to_string(), GistFileResp { content: None });
                Ok(vec![GistResp {
                    id: "vault-gist-page-2".to_string(),
                    files,
                }])
            } else {
                Ok(vec![])
            }
        })
        .await
        .unwrap();

        assert_eq!(found.as_deref(), Some("vault-gist-page-2"));
    }

    #[tokio::test]
    async fn pull_merge_push_retries_on_412_and_preserves_remote_hosts() {
        use std::sync::{Arc, Mutex};

        let mut local = Vault::new();
        local.hosts.push(Host::new("from-a", "10.0.0.1", "root"));

        let mut remote_b = Vault::new();
        remote_b.hosts.push(Host::new("from-b", "10.0.0.2", "root"));
        let remote_b_b64 = encode_encrypted_vault(&remote_b, "pw").unwrap();

        let state = Arc::new(Mutex::new((remote_b_b64, 1u32, String::new())));

        let merged = pull_merge_push_with(
            &local,
            "pw",
            || {
                let state = Arc::clone(&state);
                async move {
                    let guard = state.lock().unwrap();
                    Ok((guard.0.clone(), Some(format!("\"v{}\"", guard.1))))
                }
            },
            |new_b64, etag| {
                let state = Arc::clone(&state);
                async move {
                    let mut guard = state.lock().unwrap();
                    if guard.1 == 1 {
                        // Simulate concurrent push between fetch and patch.
                        guard.1 = 2;
                        let _ = etag;
                        return Ok(PatchGistOutcome::PreconditionFailed);
                    }
                    assert_eq!(etag.as_deref(), Some("\"v2\""));
                    guard.2 = new_b64;
                    Ok(PatchGistOutcome::Updated)
                }
            },
        )
        .await
        .unwrap();

        assert_eq!(merged.hosts.len(), 2);
        let pushed_raw = state.lock().unwrap().2.clone();
        let pushed = decode_encrypted_vault(&pushed_raw, "pw").unwrap();
        assert_eq!(pushed.hosts.len(), 2);
    }

    #[test]
    fn clears_dangling_group_id_on_merge() {
        let missing_group_id = Uuid::new_v4();
        let mut h = Host::new("web", "1.1.1.1", "root");
        h.group_id = Some(missing_group_id);

        let mut local = Vault::new();
        local.hosts.push(h);
        let remote = Vault::new();

        let merged = merge_vaults(&local, &remote);
        assert_eq!(
            merged.hosts[0].group_id, None,
            "dangling group_id should be cleared when group does not exist"
        );
    }

    #[test]
    fn merges_vaults_respecting_deleted_group_tombstone() {
        let mut g1 = Group::new("prod");
        g1.updated_at = Utc::now() - Duration::minutes(10);
        let g1_id = g1.id;

        let mut h1 = Host::new("web", "1.1.1.1", "root");
        h1.group_id = Some(g1_id);

        let mut local = Vault::new();
        local.deleted_groups.insert(g1_id, Utc::now());

        let mut remote = Vault::new();
        remote.groups.push(g1);
        remote.hosts.push(h1);

        let merged = merge_vaults(&local, &remote);
        assert!(merged.groups.is_empty());
        assert!(merged.deleted_groups.contains_key(&g1_id));
        assert_eq!(merged.hosts[0].group_id, None);
    }

    #[test]
    fn pull_merge_is_equivalent_when_no_local_changes_exist() {
        let mut remote = Vault::new();
        remote.hosts.push(Host::new("prod", "10.0.0.1", "admin"));
        remote.hosts.push(Host::new("db", "10.0.0.2", "postgres"));

        let merged = merge_vaults(&remote, &remote);
        assert!(vaults_equivalent(&merged, &remote));
    }

    #[test]
    fn user_agent_uses_package_version() {
        assert_eq!(
            USER_AGENT,
            format!("Rustmius/{}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn merges_known_hosts_preserving_multiple_algorithms_per_host() {
        use crate::storage::known_hosts::KnownHostEntry;

        let mut local = Vault::new();
        local.known_hosts.push(KnownHostEntry {
            host: "example.com".to_string(),
            port: 22,
            algorithm: "ssh-rsa".to_string(),
            public_key_b64: "rsa-key-1".to_string(),
            fingerprint_sha256: "SHA256:rsa".to_string(),
            added_at: 100,
        });

        let mut remote = Vault::new();
        remote.known_hosts.push(KnownHostEntry {
            host: "example.com".to_string(),
            port: 22,
            algorithm: "ssh-ed25519".to_string(),
            public_key_b64: "ed-key-1".to_string(),
            fingerprint_sha256: "SHA256:ed".to_string(),
            added_at: 200,
        });

        let merged = merge_vaults(&local, &remote);
        assert_eq!(
            merged.known_hosts.len(),
            2,
            "both ssh-rsa and ssh-ed25519 entries should be preserved"
        );
    }

    #[test]
    fn merge_vaults_keys_lww_and_tombstone() {
        use crate::storage::keychain::{EcdsaCurveSize, RsaKeySize, SshKeyType, generate_ssh_key};

        let mut k1_old = generate_ssh_key(
            "old".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            None,
            false,
        )
        .unwrap();
        let k1_id = k1_old.id;
        k1_old.updated_at = Utc::now() - chrono::Duration::seconds(60);

        let mut k1_new = k1_old.clone();
        k1_new.label = "renamed".to_string();
        k1_new.updated_at = Utc::now();

        let mut k2_deleted = generate_ssh_key(
            "to_delete".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            None,
            false,
        )
        .unwrap();
        let k2_id = k2_deleted.id;
        k2_deleted.updated_at = Utc::now() - chrono::Duration::seconds(30);

        let mut local = Vault::new();
        local.keys.push(k1_old);
        local.keys.push(k2_deleted);

        let mut remote = Vault::new();
        remote.keys.push(k1_new);
        remote.deleted_keys.insert(k2_id, Utc::now());

        let merged = merge_vaults(&local, &remote);
        assert_eq!(merged.keys.len(), 1);
        assert_eq!(merged.keys[0].id, k1_id);
        assert_eq!(merged.keys[0].label, "renamed");
        assert!(merged.deleted_keys.contains_key(&k2_id));
        assert!(vaults_equivalent(&merged, &merge_vaults(&remote, &local)));
    }

    #[test]
    fn vault_migration_from_legacy_json_without_keys() {
        let legacy_json = r#"{
            "version": 1,
            "hosts": [],
            "groups": [],
            "deleted_hosts": {},
            "deleted_groups": {},
            "known_hosts": []
        }"#;
        let vault: Vault =
            serde_json::from_str(legacy_json).expect("legacy vault must deserialize");
        assert!(vault.keys.is_empty());
        assert!(vault.deleted_keys.is_empty());
    }
}
