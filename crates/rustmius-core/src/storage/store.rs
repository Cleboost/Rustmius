use crate::language::Language;
use crate::storage::Vault;
use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use anyhow::{Context, Result, bail};
use argon2::{Algorithm, Argon2, Params, Version};
use directories::ProjectDirs;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const MAGIC: &[u8; 4] = b"RMV4";
const V3_MAGIC: &[u8; 4] = b"RMV3";
const LEGACY_MAGIC: &[u8; 4] = b"RMV2";
const MIN_MASTER_PASSWORD_LEN: usize = 8;

pub fn validate_master_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_MASTER_PASSWORD_LEN {
        bail!("Master password must be at least {MIN_MASTER_PASSWORD_LEN} characters long");
    }
    Ok(())
}

pub fn default_vault_path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "cleboost", "rustmius")
        .context("Failed to determine application data directory")?;
    let data_dir = dirs.data_dir();
    fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("vault.enc"))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HostSortMode {
    #[default]
    Custom,
    Az,
    Za,
    NewestFirst,
    OldestFirst,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppTheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub theme: AppTheme,
    /// A [`crate::core::term_theme::TermTheme`] id. Unknown ids are kept and shown as the default.
    pub terminal_theme: String,
    pub text_size: f32,
    pub copy_on_select: bool,
    pub bright_bold: bool,
    /// The password itself lives in the OS keyring.
    pub auto_unlock: bool,
    /// Legacy plaintext copy, only read so it can be moved into the OS keyring.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_unlock_password: Option<String>,
    pub host_sort_mode: HostSortMode,
    #[serde(default)]
    pub multiplayer_nickname: Option<String>,
    #[serde(default)]
    pub multiplayer_github: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: AppTheme::System,
            terminal_theme: crate::core::term_theme::DEFAULT_ID.to_string(),
            text_size: 14.0,
            copy_on_select: false,
            bright_bold: false,
            auto_unlock: false,
            auto_unlock_password: None,
            host_sort_mode: HostSortMode::Custom,
            multiplayer_nickname: None,
            multiplayer_github: None,
        }
    }
}

pub fn default_settings_path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "cleboost", "rustmius")
        .context("Failed to determine application data directory")?;
    let data_dir = dirs.data_dir();
    fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("settings.json"))
}

pub fn write_secure(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("vault");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{}", std::process::id()));

    let write_result = (|| -> Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        if let Some(parent) = path.parent()
            && let Ok(dir) = fs::File::open(parent)
        {
            let _ = dir.sync_all();
        }
        Ok(())
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_result
}

pub fn save_app_settings(path: &Path, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    write_secure(path, json.as_bytes())
}

pub fn load_app_settings(path: &Path) -> AppSettings {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn default_sync_config_path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "cleboost", "rustmius")
        .context("Failed to determine application data directory")?;
    let data_dir = dirs.data_dir();
    fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("sync.enc"))
}

pub(super) fn backup_path(path: &Path) -> PathBuf {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("vault");
    path.with_file_name(format!("{file_name}.bak"))
}

const MAX_CORRUPTED_FILES: usize = 3;

/// Quarantined copies of `path`, oldest first, excluding ones already encrypted.
pub(super) fn corrupted_files(path: &Path) -> Vec<PathBuf> {
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("vault");
    let prefix = format!("{file_name}.corrupted.");
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut corrupted: Vec<(String, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            (name.starts_with(&prefix) && !name.ends_with(".enc")).then(|| (name, e.path()))
        })
        .collect();
    corrupted.sort_by(|a, b| a.0.cmp(&b.0));
    corrupted.into_iter().map(|(_, p)| p).collect()
}

fn prune_old_corrupted_files(path: &Path, keep: usize) {
    let corrupted = corrupted_files(path);
    let to_remove = corrupted.len().saturating_sub(keep);
    for old_path in corrupted.into_iter().take(to_remove) {
        let _ = fs::remove_file(old_path);
    }
}

pub(super) fn quarantine_corrupted_file(path: &Path) {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("vault");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let corrupted = path.with_file_name(format!("{file_name}.corrupted.{ts}"));
    let _ = fs::rename(path, corrupted);
    prune_old_corrupted_files(path, MAX_CORRUPTED_FILES);
}

/// Best-effort recovery of complete JSON objects from a truncated array under `"<key>": [ ... ]`.
fn recover_json_array<T: serde::de::DeserializeOwned>(data: &str, key: &str) -> Vec<T> {
    let pattern = format!("\"{key}\"");
    let Some(key_pos) = data.find(&pattern) else {
        return Vec::new();
    };
    let after_key = &data[key_pos + pattern.len()..];
    let Some(bracket_rel) = after_key.find('[') else {
        return Vec::new();
    };
    let array_slice = &after_key[bracket_rel + 1..];

    let mut items = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut obj_start: Option<usize> = None;

    for (idx, ch) in array_slice.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => in_string = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0
                        && let Some(start) = obj_start.take()
                        && let Ok(item) = serde_json::from_str::<T>(&array_slice[start..=idx])
                    {
                        items.push(item);
                    }
                }
            }
            ']' if depth == 0 => break,
            _ => {}
        }
    }

    items
}

fn recover_truncated_plain_vault(data: &str) -> Option<Vault> {
    let hosts = recover_json_array::<crate::storage::Host>(data, "hosts");
    let groups = recover_json_array::<crate::storage::Group>(data, "groups");
    if hosts.is_empty() && groups.is_empty() {
        return None;
    }
    Some(Vault {
        version: 1,
        hosts,
        groups,
        ..Vault::new()
    })
}

/// Plaintext writer of older versions, kept to build migration fixtures.
#[cfg(test)]
pub fn save_plain_vault(path: &Path, vault: &Vault) -> Result<()> {
    if path.exists()
        && let Ok(existing) = fs::read(path)
    {
        let _ = write_secure(&backup_path(path), &existing);
    }
    let json = serde_json::to_string_pretty(vault)?;
    write_secure(path, json.as_bytes())
}

pub fn load_plain_vault(path: &Path) -> Result<Vault> {
    let bak = backup_path(path);
    if !path.exists() {
        if bak.exists()
            && let Ok(bak_data) = fs::read_to_string(&bak)
            && let Ok(vault) = serde_json::from_str::<Vault>(&bak_data)
        {
            return Ok(vault);
        }
        return Ok(Vault::new());
    }

    let data = fs::read_to_string(path)?;
    match serde_json::from_str::<Vault>(&data) {
        Ok(vault) => Ok(vault),
        Err(primary_err) => {
            if bak.exists()
                && let Ok(bak_data) = fs::read_to_string(&bak)
                && let Ok(vault) = serde_json::from_str::<Vault>(&bak_data)
            {
                quarantine_corrupted_file(path);
                return Ok(vault);
            }
            if let Some(recovered) = recover_truncated_plain_vault(&data) {
                quarantine_corrupted_file(path);
                return Ok(recovered);
            }
            quarantine_corrupted_file(path);
            Err(primary_err.into())
        }
    }
}

pub(super) fn derive_key(password: &str, salt: &[u8], strong: bool) -> Result<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0u8; 32]);
    let argon2 = if strong {
        let params = Params::new(64 * 1024, 3, 4, Some(32))
            .map_err(|e| anyhow::anyhow!("Invalid Argon2 parameters: {e}"))?;
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
    } else {
        Argon2::default()
    };
    argon2
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| anyhow::anyhow!("Argon2 key derivation failed: {e}"))?;
    Ok(key)
}

pub fn encrypt_bytes(plaintext: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut salt);
    rand::rng().fill_bytes(&mut nonce_bytes);

    let key_bytes = derive_key(password, &salt, true)?;
    let key = Key::<Aes256Gcm>::try_from(key_bytes.as_ref())?;
    let cipher = Aes256Gcm::new(&key);
    let nonce = Nonce::try_from(nonce_bytes.as_slice())?;

    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|e| anyhow::anyhow!("Encryption failed: {e}"))?;

    let mut out = Vec::with_capacity(MAGIC.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_bytes(data: &[u8], password: &str) -> Result<Zeroizing<Vec<u8>>> {
    let header_len = MAGIC.len() + SALT_LEN + NONCE_LEN;
    if data.len() < header_len {
        bail!("Invalid encrypted file format");
    }
    let magic = &data[..MAGIC.len()];
    let strong = if magic == MAGIC {
        true
    } else if magic == V3_MAGIC || magic == LEGACY_MAGIC {
        false
    } else {
        bail!("Invalid encrypted file format");
    };

    let salt = &data[MAGIC.len()..MAGIC.len() + SALT_LEN];
    let nonce_bytes = &data[MAGIC.len() + SALT_LEN..header_len];
    let ciphertext = &data[header_len..];

    let key_bytes = derive_key(password, salt, strong)?;
    let key = Key::<Aes256Gcm>::try_from(key_bytes.as_ref())?;
    let cipher = Aes256Gcm::new(&key);
    let nonce = Nonce::try_from(nonce_bytes)?;

    let plaintext = cipher
        .decrypt(&nonce, ciphertext)
        .map_err(|_| anyhow::anyhow!("Incorrect master password or corrupted file"))?;
    Ok(Zeroizing::new(plaintext))
}

pub fn encrypt_vault(vault: &Vault, password: &str) -> Result<Vec<u8>> {
    let json = Zeroizing::new(serde_json::to_vec(vault)?);
    encrypt_bytes(&json, password)
}

pub fn decrypt_vault(data: &[u8], password: &str) -> Result<Vault> {
    let plaintext = decrypt_bytes(data, password)?;
    let vault: Vault = serde_json::from_slice(&plaintext)?;
    Ok(vault)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Host;

    #[test]
    fn roundtrip_encrypt_decrypt() {
        let mut vault = Vault::new();
        vault
            .hosts
            .push(Host::new("prod-web", "10.0.0.1", "ubuntu"));

        let encrypted = encrypt_vault(&vault, "super-secret-password").unwrap();
        assert_eq!(&encrypted[..4], b"RMV4");
        let decrypted = decrypt_vault(&encrypted, "super-secret-password").unwrap();

        assert_eq!(decrypted.hosts.len(), 1);
        assert_eq!(decrypted.hosts[0].label, "prod-web");
        assert_eq!(decrypted.hosts[0].hostname, "10.0.0.1");
    }

    #[test]
    fn validates_master_password_length() {
        assert!(validate_master_password("short").is_err());
        assert!(validate_master_password("long-enough-pw").is_ok());
    }

    #[test]
    fn decrypts_legacy_rmv3_format() {
        let salt = [7u8; SALT_LEN];
        let nonce_bytes = [9u8; NONCE_LEN];
        let key_bytes = derive_key("legacy-pass", &salt, false).unwrap();
        let key = Key::<Aes256Gcm>::try_from(key_bytes.as_ref()).unwrap();
        let cipher = Aes256Gcm::new(&key);
        let nonce = Nonce::try_from(nonce_bytes.as_slice()).unwrap();
        let ct = cipher.encrypt(&nonce, b"hello-v3".as_slice()).unwrap();

        let mut payload = Vec::new();
        payload.extend_from_slice(V3_MAGIC);
        payload.extend_from_slice(&salt);
        payload.extend_from_slice(&nonce_bytes);
        payload.extend_from_slice(&ct);

        let dec = decrypt_bytes(&payload, "legacy-pass").unwrap();
        assert_eq!(dec.as_slice(), b"hello-v3");
    }

    #[test]
    fn wrong_password_fails() {
        let vault = Vault::new();
        let encrypted = encrypt_vault(&vault, "correct-password").unwrap();
        assert!(decrypt_vault(&encrypted, "wrong-password").is_err());
    }

    #[test]
    fn load_plain_vault_falls_back_to_backup_when_corrupted() {
        let dir = std::env::temp_dir().join(format!("rustmius_test_bak_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");

        let mut v1 = Vault::new();
        v1.hosts.push(Host::new("host-1", "10.0.0.1", "root"));
        save_plain_vault(&vault_path, &v1).unwrap();

        let mut v2 = v1.clone();
        v2.hosts.push(Host::new("host-2", "10.0.0.2", "ubuntu"));
        save_plain_vault(&vault_path, &v2).unwrap();

        // Corrupt the primary vault file
        fs::write(&vault_path, "{ truncated garbage").unwrap();

        let loaded = load_plain_vault(&vault_path).unwrap();
        assert_eq!(loaded.hosts.len(), 1);
        assert_eq!(loaded.hosts[0].label, "host-1");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_plain_vault_recovers_hosts_from_truncated_json() {
        let dir = std::env::temp_dir().join(format!("rustmius_test_trunc_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");

        let mut vault = Vault::new();
        vault.hosts.push(Host::new("alpha", "10.0.0.1", "root"));
        vault.hosts.push(Host::new("beta", "10.0.0.2", "admin"));
        let json = serde_json::to_string_pretty(&vault).unwrap();

        // Truncate inside the second host
        let cut = json.rfind("\"beta\"").unwrap() + 10;
        fs::write(&vault_path, &json[..cut]).unwrap();

        let recovered = load_plain_vault(&vault_path).unwrap();
        assert_eq!(recovered.hosts.len(), 1);
        assert_eq!(recovered.hosts[0].label, "alpha");

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_secure_sets_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("rustmius_test_perm_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("secret.bin");

        write_secure(&target, b"top-secret").unwrap();
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prunes_old_corrupted_vault_files_keeping_latest() {
        let dir = std::env::temp_dir().join(format!("rustmius_test_prune_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");

        for ts in 100..=104 {
            fs::write(dir.join(format!("vault.json.corrupted.{ts}")), b"bad").unwrap();
        }
        fs::write(&vault_path, b"bad-now").unwrap();
        quarantine_corrupted_file(&vault_path);

        let remaining: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .filter(|n| n.starts_with("vault.json.corrupted."))
            .collect();
        assert_eq!(remaining.len(), MAX_CORRUPTED_FILES);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quarantines_unrecoverable_corrupted_vault_before_returning_err() {
        let dir = std::env::temp_dir().join(format!("rustmius_test_unrec_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");
        fs::write(&vault_path, "not-json-at-all").unwrap();

        assert!(load_plain_vault(&vault_path).is_err());
        assert!(!vault_path.exists());
        let has_quarantined = fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("vault.json.corrupted."))
        });
        assert!(has_quarantined);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_app_settings_defaults_host_sort_mode_when_missing() {
        let dir =
            std::env::temp_dir().join(format!("rustmius_test_settings_mig_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let settings_path = dir.join("settings.json");
        fs::write(
            &settings_path,
            r#"{"language":"Fr","text_size":15.0,"copy_on_select":true,"bright_bold":false}"#,
        )
        .unwrap();

        let loaded = load_app_settings(&settings_path);
        assert_eq!(loaded.language, Language::Fr);
        assert_eq!(loaded.text_size, 15.0);
        assert!(loaded.copy_on_select);
        assert_eq!(loaded.host_sort_mode, HostSortMode::Custom);
        assert_eq!(loaded.theme, AppTheme::System);
        assert_eq!(loaded.terminal_theme, crate::core::term_theme::DEFAULT_ID);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plain_vault_preserves_host_order_on_save_and_load() {
        let dir =
            std::env::temp_dir().join(format!("rustmius_test_host_order_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");

        let mut vault = Vault::new();
        let h1 = crate::storage::Host::new("alpha", "10.0.0.1", "root");
        let h2 = crate::storage::Host::new("beta", "10.0.0.2", "root");
        let h3 = crate::storage::Host::new("gamma", "10.0.0.3", "root");
        vault.hosts = vec![h3.clone(), h1.clone(), h2.clone()];

        save_plain_vault(&vault_path, &vault).unwrap();
        let loaded = load_plain_vault(&vault_path).unwrap();
        let labels: Vec<&str> = loaded.hosts.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, vec!["gamma", "alpha", "beta"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
