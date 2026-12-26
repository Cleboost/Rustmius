use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use russh::keys::{HashAlg, PublicKey, PublicKeyBase64, PublicKeyOrCertificate};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnownHostEntry {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub public_key_b64: String,
    pub fingerprint_sha256: String,
    pub added_at: u64,
}

#[derive(Debug, Clone)]
pub enum HostKeyCheckResult {
    Trusted,
    Unknown,
    Changed {
        old_fingerprint: String,
        old_algorithm: String,
    },
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn os_known_hosts_path() -> Option<PathBuf> {
    directories::UserDirs::new().map(|d| d.home_dir().join(".ssh").join("known_hosts"))
}

pub fn format_host_pattern(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

pub fn extract_key_info(key: &PublicKeyOrCertificate) -> (String, String, String) {
    match key {
        PublicKeyOrCertificate::PublicKey { key: pk, .. } => (
            pk.algorithm().to_string(),
            pk.public_key_base64(),
            pk.fingerprint(HashAlg::Sha256).to_string(),
        ),
        PublicKeyOrCertificate::Certificate(cert) => {
            let pk = PublicKey::new(cert.public_key().clone(), "");
            (
                pk.algorithm().to_string(),
                pk.public_key_base64(),
                pk.fingerprint(HashAlg::Sha256).to_string(),
            )
        }
    }
}

fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha1_digest(key);
        k_block[..20].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(msg);
    let inner_hash = sha1_digest(&inner);

    let mut outer = Vec::with_capacity(64 + 20);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha1_digest(&outer)
}

fn matches_hashed_host_token(token: &str, host: &str, port: u16) -> bool {
    let Some(rest) = token.strip_prefix("|1|") else {
        return false;
    };
    let Some((salt_b64, hash_b64)) = rest.split_once('|') else {
        return false;
    };
    let Ok(salt) = B64.decode(salt_b64) else {
        return false;
    };
    let Ok(expected) = B64.decode(hash_b64) else {
        return false;
    };

    let pattern = format_host_pattern(host, port);
    if hmac_sha1(&salt, pattern.as_bytes()).as_slice() == expected.as_slice() {
        return true;
    }
    let lower_pattern = format_host_pattern(&host.to_ascii_lowercase(), port);
    lower_pattern != pattern
        && hmac_sha1(&salt, lower_pattern.as_bytes()).as_slice() == expected.as_slice()
}

fn parse_host_token(token: &str) -> Option<(String, u16)> {
    if token.starts_with('|') {
        // Hashed known_hosts entry; skip for plain-text listing.
        return None;
    }
    if let Some(rest) = token.strip_prefix('[')
        && let Some((host, port_str)) = rest.split_once("]:")
        && let Ok(port) = port_str.parse::<u16>()
    {
        return Some((host.to_string(), port));
    }
    Some((token.to_string(), 22))
}

fn host_token_matches(token: &str, host: &str, port: u16) -> bool {
    if token.starts_with('|') {
        return matches_hashed_host_token(token, host, port);
    }
    parse_host_token(token).is_some_and(|(h, p)| h.eq_ignore_ascii_case(host) && p == port)
}

fn line_matches_host(line: &str, host: &str, port: u16) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
        return false;
    }
    let Some(hosts_part) = trimmed.split_whitespace().next() else {
        return false;
    };
    hosts_part
        .split(',')
        .any(|token| host_token_matches(token, host, port))
}

pub fn load_os_known_hosts() -> Vec<KnownHostEntry> {
    let Some(path) = os_known_hosts_path() else {
        return Vec::new();
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    parse_known_hosts(&content)
}

/// Parses plain entries, skipping hashed ones and `@revoked` / `@cert-authority` lines.
pub fn parse_known_hosts(content: &str) -> Vec<KnownHostEntry> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(hosts_part), Some(algo), Some(key_b64)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };

        let fingerprint_sha256 = PublicKey::from_openssh(&format!("{algo} {key_b64}"))
            .map(|pk| pk.fingerprint(HashAlg::Sha256).to_string())
            .unwrap_or_else(|_| "unknown".to_string());

        for token in hosts_part.split(',') {
            if let Some((host, port)) = parse_host_token(token) {
                entries.push(KnownHostEntry {
                    host,
                    port,
                    algorithm: algo.to_string(),
                    public_key_b64: key_b64.to_string(),
                    fingerprint_sha256: fingerprint_sha256.clone(),
                    added_at: 0,
                });
            }
        }
    }
    entries
}

fn load_os_known_hosts_for_str(content: &str, host: &str, port: u16) -> Vec<KnownHostEntry> {
    let mut entries = Vec::new();
    for line in content.lines() {
        if !line_matches_host(line, host, port) {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(_hosts_part), Some(algo), Some(key_b64)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let fingerprint_sha256 = PublicKey::from_openssh(&format!("{algo} {key_b64}"))
            .map(|pk| pk.fingerprint(HashAlg::Sha256).to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        entries.push(KnownHostEntry {
            host: host.to_string(),
            port,
            algorithm: algo.to_string(),
            public_key_b64: key_b64.to_string(),
            fingerprint_sha256,
            added_at: 0,
        });
    }
    entries
}

fn load_os_known_hosts_for(host: &str, port: u16) -> Vec<KnownHostEntry> {
    let Some(path) = os_known_hosts_path() else {
        return Vec::new();
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    load_os_known_hosts_for_str(&content, host, port)
}

fn check_entries_for_host(
    entries: &[KnownHostEntry],
    host: &str,
    port: u16,
    algo: &str,
    key_b64: &str,
) -> Option<HostKeyCheckResult> {
    let mut mismatch: Option<&KnownHostEntry> = None;
    for entry in entries
        .iter()
        .filter(|e| e.host.eq_ignore_ascii_case(host) && e.port == port && e.algorithm == algo)
    {
        if entry.public_key_b64 == key_b64 {
            return Some(HostKeyCheckResult::Trusted);
        }
        if mismatch.is_none() {
            mismatch = Some(entry);
        }
    }
    mismatch.map(|entry| HostKeyCheckResult::Changed {
        old_fingerprint: entry.fingerprint_sha256.clone(),
        old_algorithm: entry.algorithm.clone(),
    })
}

pub fn verify_host_key_with_os(
    host: &str,
    port: u16,
    key: &PublicKeyOrCertificate,
    vault_hosts: &[KnownHostEntry],
    os_hosts: &[KnownHostEntry],
) -> HostKeyCheckResult {
    let (algo, key_b64, _fp) = extract_key_info(key);

    if let Some(res) = check_entries_for_host(vault_hosts, host, port, &algo, &key_b64) {
        return res;
    }

    if let Some(res) = check_entries_for_host(os_hosts, host, port, &algo, &key_b64) {
        return res;
    }

    HostKeyCheckResult::Unknown
}

pub fn verify_host_key(
    host: &str,
    port: u16,
    key: &PublicKeyOrCertificate,
    vault_hosts: &[KnownHostEntry],
) -> HostKeyCheckResult {
    let (algo, key_b64, _fp) = extract_key_info(key);

    if let Some(path) = os_known_hosts_path()
        && let Ok(content) = std::fs::read_to_string(path)
        && is_key_revoked_in_str(&content, host, port, &algo, &key_b64)
    {
        return HostKeyCheckResult::Changed {
            old_fingerprint: "REVOKED".to_string(),
            old_algorithm: algo,
        };
    }

    let os_hosts = load_os_known_hosts_for(host, port);
    verify_host_key_with_os(host, port, key, vault_hosts, &os_hosts)
}

fn line_matches_host_and_algo(line: &str, host: &str, port: u16, algorithm: &str) -> bool {
    if !line_matches_host(line, host, port) {
        return false;
    }
    line.split_whitespace().nth(1) == Some(algorithm)
}

fn is_key_revoked_in_str(content: &str, host: &str, port: u16, algo: &str, key_b64: &str) -> bool {
    for line in content.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("@revoked") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let (Some(hosts_part), Some(line_algo), Some(line_key)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if line_algo == algo
            && line_key == key_b64
            && hosts_part.split(',').any(|token| {
                parse_host_token(token)
                    .is_some_and(|(h, p)| h.eq_ignore_ascii_case(host) && p == port)
            })
        {
            return true;
        }
    }
    false
}

pub fn upsert_os_known_host_in_str(
    existing: &str,
    host: &str,
    port: u16,
    algorithm: &str,
    public_key_b64: &str,
) -> String {
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| !line_matches_host_and_algo(l, host, port, algorithm))
        .map(|l| l.to_string())
        .collect();

    let pattern = format_host_pattern(host, port);
    lines.push(format!("{pattern} {algorithm} {public_key_b64}"));

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn upsert_os_known_host(
    host: &str,
    port: u16,
    algorithm: &str,
    public_key_b64: &str,
) -> Result<()> {
    let path = os_known_hosts_path().context("Could not determine home directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("Failed to create ~/.ssh directory")?;
    }

    let existing = if path.exists() {
        std::fs::read_to_string(&path).unwrap_or_default()
    } else {
        String::new()
    };
    let out = upsert_os_known_host_in_str(&existing, host, port, algorithm, public_key_b64);
    crate::storage::store::write_secure(&path, out.as_bytes())
        .context("Failed to write ~/.ssh/known_hosts")?;
    Ok(())
}

pub fn remove_os_known_host(host: &str, port: u16) -> Result<()> {
    let Some(path) = os_known_hosts_path() else {
        return Ok(());
    };
    if !path.exists() {
        return Ok(());
    }
    let lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !line_matches_host(l, host, port))
        .map(|l| l.to_string())
        .collect();

    let mut out = lines.join("\n");
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    crate::storage::store::write_secure(&path, out.as_bytes())
        .context("Failed to update ~/.ssh/known_hosts")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::{Algorithm, PrivateKey};

    #[test]
    fn upsert_preserves_other_algorithms_for_same_host() {
        let existing = "example.com ssh-rsa AAAAB3NzaC1yc2Eold\nexample.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5old\n";
        let updated = upsert_os_known_host_in_str(
            existing,
            "example.com",
            22,
            "ssh-ed25519",
            "AAAAC3NzaC1lZDI1NTE5new",
        );
        assert!(
            updated.contains("example.com ssh-rsa AAAAB3NzaC1yc2Eold"),
            "ssh-rsa entry for same host must be preserved"
        );
        assert!(
            !updated.contains("AAAAC3NzaC1lZDI1NTE5old"),
            "old ssh-ed25519 entry should be replaced"
        );
        assert!(updated.contains("example.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5new"));
    }

    #[test]
    fn detects_revoked_known_host_key() {
        let content = "@revoked example.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5revoked\n";
        assert!(is_key_revoked_in_str(
            content,
            "example.com",
            22,
            "ssh-ed25519",
            "AAAAC3NzaC1lZDI1NTE5revoked"
        ));
        assert!(!is_key_revoked_in_str(
            content,
            "example.com",
            22,
            "ssh-ed25519",
            "AAAAC3NzaC1lZDI1NTE5other"
        ));
    }

    #[test]
    fn line_matches_host_supports_openssh_hashed_entries() {
        let hashed_line = "|1|jk3LIpsLn+JGFmNFNE0+/pY5pz8=|PflBHzroFSv930d/q0RTdQlv8ZE= ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        assert!(
            line_matches_host(hashed_line, "example.com", 22),
            "hashed known_hosts entry should match example.com:22"
        );
        assert!(
            !line_matches_host(hashed_line, "other.com", 22),
            "hashed known_hosts entry should not match other.com:22"
        );

        let entries = load_os_known_hosts_for_str(hashed_line, "example.com", 22);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].algorithm, "ssh-ed25519");
        assert_eq!(
            entries[0].public_key_b64,
            "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
        );
    }

    fn make_test_ed25519_key() -> PublicKeyOrCertificate {
        let sk = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        PublicKeyOrCertificate::PublicKey {
            key: sk.public_key().clone(),
            hash_alg: None,
        }
    }

    #[test]
    fn verify_host_key_matches_by_algorithm_when_multiple_algorithms_exist() {
        let ed_key = make_test_ed25519_key();
        let (ed_algo, ed_b64, ed_fp) = extract_key_info(&ed_key);

        let vault_hosts = vec![
            KnownHostEntry {
                host: "example.com".to_string(),
                port: 22,
                algorithm: "ssh-rsa".to_string(),
                public_key_b64: "AAAAB3NzaC1yc2EAAAADAQABAAABAQCfakeRsaKey".to_string(),
                fingerprint_sha256: "SHA256:fakeRsa".to_string(),
                added_at: 100,
            },
            KnownHostEntry {
                host: "example.com".to_string(),
                port: 22,
                algorithm: ed_algo,
                public_key_b64: ed_b64,
                fingerprint_sha256: ed_fp,
                added_at: 100,
            },
        ];

        let res = verify_host_key_with_os("example.com", 22, &ed_key, &vault_hosts, &[]);
        assert!(
            matches!(res, HostKeyCheckResult::Trusted),
            "expected Trusted when matching algorithm exists after another algorithm, got {res:?}"
        );
    }

    #[test]
    fn verify_host_key_returns_unknown_for_unseen_algorithm() {
        let ed_key = make_test_ed25519_key();
        let os_hosts = vec![KnownHostEntry {
            host: "example.com".to_string(),
            port: 22,
            algorithm: "ssh-rsa".to_string(),
            public_key_b64: "AAAAB3NzaC1yc2EAAAADAQABAAABAQCfakeRsaKey".to_string(),
            fingerprint_sha256: "SHA256:fakeRsa".to_string(),
            added_at: 100,
        }];

        let res = verify_host_key_with_os("example.com", 22, &ed_key, &[], &os_hosts);
        assert!(
            matches!(res, HostKeyCheckResult::Unknown),
            "expected Unknown when only another algorithm is known, got {res:?}"
        );
    }

    #[test]
    fn verify_host_key_detects_changed_key_for_same_algorithm() {
        let old_key = make_test_ed25519_key();
        let new_key = make_test_ed25519_key();
        let (algo, old_b64, old_fp) = extract_key_info(&old_key);

        let vault_hosts = vec![KnownHostEntry {
            host: "example.com".to_string(),
            port: 22,
            algorithm: algo.clone(),
            public_key_b64: old_b64,
            fingerprint_sha256: old_fp.clone(),
            added_at: 100,
        }];

        let res = verify_host_key_with_os("example.com", 22, &new_key, &vault_hosts, &[]);
        assert!(
            matches!(
                res,
                HostKeyCheckResult::Changed {
                    ref old_fingerprint,
                    ref old_algorithm
                } if old_fingerprint == &old_fp && old_algorithm == &algo
            ),
            "expected Changed for mismatched key of same algorithm, got {res:?}"
        );
    }
}
