//! Encrypted-at-rest local vault (`vault.enc`) and migration from the legacy plaintext `vault.json`.
//!
//! The AES-256-GCM key is random and lives in the OS keyring, or is derived from a master password
//! when no keyring is available. There is deliberately no plaintext fallback.

use super::Vault;
use super::gist_sync::{merge_vaults, vaults_equivalent};
use super::store::{
    backup_path, corrupted_files, derive_key, load_plain_vault, quarantine_corrupted_file,
    write_secure,
};
use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use anyhow::{Context, Result, bail};
use rand::Rng;
use std::fs;
use std::path::{Path, PathBuf};
use zeroize::{Zeroize, Zeroizing};

const MAGIC: &[u8; 4] = b"RML1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = MAGIC.len() + 1 + SALT_LEN + NONCE_LEN;

#[cfg(not(target_os = "android"))]
const SERVICE: &str = "rustmius";
const VAULT_KEY_ENTRY: &str = "local-vault-key";
pub const SYNC_PASSWORD_ENTRY: &str = "sync-master-password";

pub trait SecretStore {
    /// `Ok(None)` means the store works but has no such entry; `Err` means it is unusable.
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn set(&self, name: &str, secret: &[u8]) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

#[cfg(not(target_os = "android"))]
pub struct OsKeyring;

#[cfg(not(target_os = "android"))]
impl SecretStore for OsKeyring {
    fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match keyring::Entry::new(SERVICE, name)?.get_secret() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn set(&self, name: &str, secret: &[u8]) -> Result<()> {
        Ok(keyring::Entry::new(SERVICE, name)?.set_secret(secret)?)
    }

    fn delete(&self, name: &str) -> Result<()> {
        match keyring::Entry::new(SERVICE, name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Stores a secret and reads it back, so callers may safely drop their other copy.
pub fn set_verified(store: &dyn SecretStore, name: &str, secret: &[u8]) -> Result<()> {
    store.set(name, secret)?;
    match store.get(name)? {
        Some(saved) if saved.as_slice() == secret => Ok(()),
        _ => bail!("The system keyring did not keep the saved secret"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KeyMode {
    Keyring = 0,
    Password = 1,
}

pub struct VaultKey {
    key: Zeroizing<[u8; 32]>,
    mode: KeyMode,
    salt: [u8; SALT_LEN],
}

// Built once per unlock and destructured right away, so boxing the vault gains nothing.
#[allow(clippy::large_enum_variant)]
pub enum OpenVault {
    Ready(Vault, VaultKey),
    /// `vault.enc` exists and is protected by a master password.
    NeedsPassword,
    /// No keyring and no encrypted vault yet: the user must choose a master password.
    NeedsNewPassword,
    Failed(String),
}

struct Header {
    mode: KeyMode,
    salt: [u8; SALT_LEN],
}

fn parse_header(data: &[u8]) -> Result<Header> {
    if data.len() < HEADER_LEN || !data.starts_with(MAGIC) {
        bail!("Invalid encrypted vault format");
    }
    let mode = match data[MAGIC.len()] {
        0 => KeyMode::Keyring,
        1 => KeyMode::Password,
        _ => bail!("Unsupported encrypted vault version"),
    };
    let salt = data[MAGIC.len() + 1..MAGIC.len() + 1 + SALT_LEN].try_into()?;
    Ok(Header { mode, salt })
}

fn seal(plaintext: &[u8], key: &VaultKey) -> Result<Vec<u8>> {
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + 16);
    out.extend_from_slice(MAGIC);
    out.push(key.mode as u8);
    out.extend_from_slice(&key.salt);
    out.extend_from_slice(&nonce);
    let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::try_from(key.key.as_ref())?);
    let payload = Payload {
        msg: plaintext,
        aad: &out,
    };
    let ciphertext = cipher
        .encrypt(&Nonce::try_from(nonce.as_slice())?, payload)
        .map_err(|e| anyhow::anyhow!("Encryption failed: {e}"))?;
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn unseal(data: &[u8], key: &VaultKey) -> Result<Zeroizing<Vec<u8>>> {
    parse_header(data)?;
    let (header, ciphertext) = data.split_at(HEADER_LEN);
    let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::try_from(key.key.as_ref())?);
    let payload = Payload {
        msg: ciphertext,
        aad: header,
    };
    cipher
        .decrypt(
            &Nonce::try_from(&header[HEADER_LEN - NONCE_LEN..])?,
            payload,
        )
        .map(Zeroizing::new)
        .map_err(|_| anyhow::anyhow!("Incorrect master password or damaged vault"))
}

fn read_vault(path: &Path, key: &VaultKey) -> Result<Vault> {
    Ok(serde_json::from_slice(&unseal(&fs::read(path)?, key)?)?)
}

fn plain_path(path: &Path) -> PathBuf {
    path.with_extension("json")
}

pub fn save(path: &Path, vault: &Vault, key: &VaultKey) -> Result<()> {
    let sealed = seal(&Zeroizing::new(serde_json::to_vec(vault)?), key)?;
    if path.try_exists()? {
        write_secure(&backup_path(path), &fs::read(path)?).context("Failed to back up vault")?;
    }
    write_secure(path, &sealed)
}

/// Encrypted files that exist, in order of preference.
fn candidates(path: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for p in [path.to_path_buf(), backup_path(path)] {
        if p.try_exists()
            .with_context(|| format!("Cannot access {}", p.display()))?
        {
            found.push(p);
        }
    }
    Ok(found)
}

fn load_with(
    path: &Path,
    make_key: impl Fn(&Header) -> Result<VaultKey>,
) -> Result<(Vault, VaultKey)> {
    let mut first_err = None;
    for candidate in candidates(path)? {
        let attempt = (|| {
            let key = make_key(&parse_header(&fs::read(&candidate)?)?)?;
            Ok::<_, anyhow::Error>((read_vault(&candidate, &key)?, key))
        })();
        match attempt {
            Ok((vault, key)) => {
                if candidate != path {
                    tracing::warn!("Primary vault unusable, restored from backup");
                    if path.try_exists()? {
                        quarantine_corrupted_file(path);
                    }
                    save(path, &vault, &key)?;
                }
                return Ok((vault, key));
            }
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    Err(first_err.unwrap_or_else(|| anyhow::anyhow!("No encrypted vault found")))
}

/// Loads legacy `vault.json`. Errors rather than returning an empty vault if data was unreadable.
fn load_legacy(plain: &Path) -> Result<Vault> {
    let present = plain.try_exists()?;
    if !present && !backup_path(plain).try_exists()? && corrupted_files(plain).is_empty() {
        return Ok(Vault::new());
    }
    let vault = load_plain_vault(plain).context("vault.json is damaged")?;
    if !present && vaults_equivalent(&vault, &Vault::new()) {
        bail!("vault.json is damaged and could not be recovered");
    }
    Ok(vault)
}

/// Removes plaintext leftovers. Only call once `vault.enc` has been verified.
/// Damaged copies may hold data that recovery missed, so those are encrypted instead of dropped.
fn scrub_plaintext(plain: &Path, key: &VaultKey) -> Result<()> {
    for file in corrupted_files(plain) {
        let mut name = file.clone().into_os_string();
        name.push(".enc");
        let sealed_path = PathBuf::from(name);
        let data = Zeroizing::new(fs::read(&file)?);
        write_secure(&sealed_path, &seal(&data, key)?)?;
        if *unseal(&fs::read(&sealed_path)?, key)? != *data {
            bail!("Verification of {} failed", sealed_path.display());
        }
        fs::remove_file(&file)?;
    }
    // Backup first: if interrupted, the newer vault.json is what gets merged next time.
    for file in [backup_path(plain), plain.to_path_buf()] {
        if file.try_exists()? {
            fs::remove_file(&file)?;
        }
    }
    Ok(())
}

fn save_verified(path: &Path, vault: &Vault, key: &VaultKey) -> Result<()> {
    save(path, vault, key)?;
    let saved = read_vault(path, key).context("Failed to verify encrypted vault")?;
    if serde_json::to_value(&saved)? != serde_json::to_value(vault)? {
        bail!("Encrypted vault does not match the original");
    }
    Ok(())
}

fn migrate(path: &Path, key: VaultKey) -> Result<(Vault, VaultKey)> {
    let plain = plain_path(path);
    let vault = load_legacy(&plain)?;
    save_verified(path, &vault, &key)?;
    if let Err(e) = scrub_plaintext(&plain, &key) {
        tracing::error!("Failed to remove plaintext vault files: {e:#}");
    }
    Ok((vault, key))
}

/// Finishes an interrupted migration, or absorbs a `vault.json` written by an older version.
fn absorb_leftovers(path: &Path, vault: Vault, key: &VaultKey) -> Result<Vault> {
    let plain = plain_path(path);
    let has_plain = plain.try_exists()? || backup_path(&plain).try_exists()?;
    if !has_plain && corrupted_files(&plain).is_empty() {
        return Ok(vault);
    }
    let vault = match has_plain.then(|| load_plain_vault(&plain)) {
        Some(Ok(legacy)) => {
            let merged = merge_vaults(&vault, &legacy);
            save_verified(path, &merged, key)?;
            merged
        }
        Some(Err(e)) => {
            tracing::error!("Leftover vault.json is damaged: {e:#}");
            vault
        }
        None => vault,
    };
    if let Err(e) = scrub_plaintext(&plain, key) {
        tracing::error!("Failed to remove plaintext vault files: {e:#}");
    }
    Ok(vault)
}

fn keyring_key(bytes: &[u8]) -> Result<VaultKey> {
    Ok(VaultKey {
        key: Zeroizing::new(
            bytes
                .try_into()
                .context("Vault key in the system keyring is invalid")?,
        ),
        mode: KeyMode::Keyring,
        salt: [0; SALT_LEN],
    })
}

fn password_key(password: &str, salt: [u8; SALT_LEN]) -> Result<VaultKey> {
    Ok(VaultKey {
        key: derive_key(password, &salt, true)?,
        mode: KeyMode::Password,
        salt,
    })
}

/// Reuses an existing key: overwriting it would make any vault encrypted with it unreadable.
fn get_or_create_keyring_key(store: &dyn SecretStore) -> Result<Zeroizing<Vec<u8>>> {
    if let Some(key) = store.get(VAULT_KEY_ENTRY)? {
        return Ok(key);
    }
    let mut key = Zeroizing::new(vec![0u8; 32]);
    rand::rng().fill_bytes(&mut key);
    set_verified(store, VAULT_KEY_ENTRY, &key)?;
    Ok(key)
}

pub fn open(path: &Path, store: &dyn SecretStore) -> OpenVault {
    let result = (|| {
        let existing = candidates(path)?;
        if existing.is_empty() {
            let secret = match get_or_create_keyring_key(store) {
                Ok(secret) => secret,
                Err(e) => {
                    tracing::warn!("System keyring unavailable: {e:#}");
                    return Ok(OpenVault::NeedsNewPassword);
                }
            };
            let (vault, key) = migrate(path, keyring_key(&secret)?)?;
            return Ok(OpenVault::Ready(vault, key));
        }
        let mode = existing
            .iter()
            .find_map(|p| parse_header(&fs::read(p).ok()?).ok())
            .context("The encrypted vault is damaged")?
            .mode;
        if mode == KeyMode::Password {
            return Ok(OpenVault::NeedsPassword);
        }
        let secret = store
            .get(VAULT_KEY_ENTRY)
            .context("Cannot read the vault key from the system keyring")?
            .context("The vault key is missing from the system keyring")?;
        let (vault, key) = load_with(path, |_| keyring_key(&secret))
            .context("The encrypted vault cannot be opened with the key in the system keyring")?;
        Ok(OpenVault::Ready(absorb_leftovers(path, vault, &key)?, key))
    })();
    result.unwrap_or_else(|e: anyhow::Error| OpenVault::Failed(format!("{e:#}")))
}

pub fn unlock_with_password(path: &Path, password: &str) -> Result<(Vault, VaultKey)> {
    let (vault, key) = load_with(path, |h| password_key(password, h.salt))?;
    Ok((absorb_leftovers(path, vault, &key)?, key))
}

pub fn create_with_password(path: &Path, password: &str) -> Result<(Vault, VaultKey)> {
    super::store::validate_master_password(password)?;
    if !candidates(path)?.is_empty() {
        bail!("An encrypted vault already exists");
    }
    let mut salt = [0u8; SALT_LEN];
    rand::rng().fill_bytes(&mut salt);
    migrate(path, password_key(password, salt)?)
}

/// Moves every vault file into a sibling folder so the app can start empty. Deletes nothing.
pub fn set_aside(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().context("Vault has no parent folder")?;
    let dir = parent.join(format!("vault-set-aside-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with("vault.enc") || text.starts_with("vault.json") {
            fs::rename(entry.path(), dir.join(&name))?;
        }
    }
    Ok(dir)
}

/// Loads the remembered sync password, moving a legacy plaintext copy into the keyring.
/// Returns `(password, plaintext_copy_can_be_removed)`.
pub fn sync_password(
    store: &dyn SecretStore,
    legacy: Option<&str>,
) -> (Option<Zeroizing<String>>, bool) {
    if let Some(pw) = legacy {
        return match set_verified(store, SYNC_PASSWORD_ENTRY, pw.as_bytes()) {
            Ok(()) => (Some(Zeroizing::new(pw.to_string())), true),
            Err(e) => {
                tracing::warn!("Cannot move the sync password into the system keyring: {e:#}");
                (None, false)
            }
        };
    }
    let password = match store.get(SYNC_PASSWORD_ENTRY) {
        Ok(secret) => secret.and_then(|s| match String::from_utf8(s.to_vec()) {
            Ok(text) => Some(Zeroizing::new(text)),
            Err(e) => {
                e.into_bytes().zeroize();
                None
            }
        }),
        Err(e) => {
            tracing::warn!("Cannot read the sync password from the system keyring: {e:#}");
            None
        }
    };
    (password, false)
}

#[cfg(test)]
mod tests {
    use super::super::Host;
    use super::super::store::save_plain_vault;
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeStore {
        entries: RefCell<HashMap<String, Vec<u8>>>,
        broken: bool,
    }

    impl SecretStore for FakeStore {
        fn get(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
            if self.broken {
                bail!("no keyring");
            }
            Ok(self.entries.borrow().get(name).cloned().map(Zeroizing::new))
        }
        fn set(&self, name: &str, secret: &[u8]) -> Result<()> {
            if self.broken {
                bail!("no keyring");
            }
            self.entries.borrow_mut().insert(name.into(), secret.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<()> {
            self.entries.borrow_mut().remove(name);
            Ok(())
        }
    }

    fn broken() -> FakeStore {
        FakeStore {
            broken: true,
            ..Default::default()
        }
    }

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("rustmius_lv_{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn enc(&self) -> PathBuf {
            self.0.join("vault.enc")
        }
        fn plain(&self) -> PathBuf {
            self.0.join("vault.json")
        }
        /// Asserts no file in the directory contains the secret.
        fn assert_no_plaintext(&self) {
            for entry in fs::read_dir(&self.0).unwrap() {
                let path = entry.unwrap().path();
                let data = fs::read(&path).unwrap();
                assert!(
                    !data.windows(7).any(|w| w == b"hunter2"),
                    "plaintext secret in {}",
                    path.display()
                );
            }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn vault_with(labels: &[&str]) -> Vault {
        let mut vault = Vault::new();
        for label in labels {
            let mut host = Host::new(*label, "10.0.0.1", "root");
            host.password = Some("hunter2".into());
            vault.hosts.push(host);
        }
        vault
    }

    fn ready(outcome: OpenVault) -> (Vault, VaultKey) {
        match outcome {
            OpenVault::Ready(vault, key) => (vault, key),
            OpenVault::NeedsPassword => panic!("needs password"),
            OpenVault::NeedsNewPassword => panic!("needs new password"),
            OpenVault::Failed(e) => panic!("failed: {e}"),
        }
    }

    #[test]
    fn migrates_plaintext_and_removes_every_copy() {
        let dir = TestDir::new();
        let store = FakeStore::default();
        save_plain_vault(&dir.plain(), &vault_with(&["old"])).unwrap();
        save_plain_vault(&dir.plain(), &vault_with(&["a", "b"])).unwrap();
        fs::write(dir.0.join("vault.json.corrupted.1"), "hunter2 {").unwrap();

        let (vault, _) = ready(open(&dir.enc(), &store));
        assert_eq!(vault.hosts.len(), 2);
        assert_eq!(vault.hosts[0].password.as_deref(), Some("hunter2"));
        assert!(!dir.plain().exists());
        assert!(!backup_path(&dir.plain()).exists());
        assert!(dir.0.join("vault.json.corrupted.1.enc").exists());
        dir.assert_no_plaintext();

        let (again, _) = ready(open(&dir.enc(), &store));
        assert_eq!(again.hosts.len(), 2);
    }

    #[test]
    fn interrupted_migration_is_completed_without_losing_hosts() {
        let dir = TestDir::new();
        let store = FakeStore::default();
        ready(open(&dir.enc(), &store));
        // vault.json still present next to vault.enc, with a host the encrypted copy lacks.
        save_plain_vault(&dir.plain(), &vault_with(&["late"])).unwrap();

        let (vault, _) = ready(open(&dir.enc(), &store));
        assert_eq!(vault.hosts[0].label, "late");
        assert!(!dir.plain().exists());
        dir.assert_no_plaintext();
    }

    #[test]
    fn without_keyring_requires_password_and_keeps_plaintext_until_set() {
        let dir = TestDir::new();
        save_plain_vault(&dir.plain(), &vault_with(&["a"])).unwrap();
        assert!(matches!(
            open(&dir.enc(), &broken()),
            OpenVault::NeedsNewPassword
        ));
        assert!(dir.plain().exists());

        assert!(create_with_password(&dir.enc(), "short").is_err());
        assert!(dir.plain().exists());
        create_with_password(&dir.enc(), "long-enough").unwrap();
        dir.assert_no_plaintext();

        assert!(matches!(
            open(&dir.enc(), &broken()),
            OpenVault::NeedsPassword
        ));
        let before = fs::read(dir.enc()).unwrap();
        assert!(unlock_with_password(&dir.enc(), "wrong-password").is_err());
        assert_eq!(fs::read(dir.enc()).unwrap(), before);
        let (vault, key) = unlock_with_password(&dir.enc(), "long-enough").unwrap();
        assert_eq!(vault.hosts.len(), 1);
        save(&dir.enc(), &vault, &key).unwrap();
        assert!(unlock_with_password(&dir.enc(), "long-enough").is_ok());
    }

    #[test]
    fn missing_or_wrong_keyring_key_fails_without_touching_the_vault() {
        let dir = TestDir::new();
        ready(open(&dir.enc(), &FakeStore::default()));
        let before = fs::read(dir.enc()).unwrap();

        for store in [broken(), FakeStore::default()] {
            assert!(matches!(open(&dir.enc(), &store), OpenVault::Failed(_)));
            assert!(store.entries.borrow().is_empty());
        }
        let wrong = FakeStore::default();
        wrong.set(VAULT_KEY_ENTRY, &[7; 32]).unwrap();
        assert!(matches!(open(&dir.enc(), &wrong), OpenVault::Failed(_)));
        assert_eq!(fs::read(dir.enc()).unwrap(), before);
    }

    #[test]
    fn damaged_vault_falls_back_to_encrypted_backup() {
        let dir = TestDir::new();
        let store = FakeStore::default();
        let (_, key) = ready(open(&dir.enc(), &store));
        save(&dir.enc(), &vault_with(&["a"]), &key).unwrap();
        save(&dir.enc(), &vault_with(&["a", "b"]), &key).unwrap();

        let mut data = fs::read(dir.enc()).unwrap();
        *data.last_mut().unwrap() ^= 1;
        fs::write(dir.enc(), data).unwrap();
        let (vault, _) = ready(open(&dir.enc(), &store));
        assert_eq!(vault.hosts.len(), 1);

        fs::write(dir.enc(), b"junk").unwrap();
        fs::write(backup_path(&dir.enc()), b"junk").unwrap();
        assert!(matches!(open(&dir.enc(), &store), OpenVault::Failed(_)));
    }

    #[test]
    fn unrecoverable_plaintext_fails_every_time_until_set_aside() {
        let dir = TestDir::new();
        let store = FakeStore::default();
        fs::write(dir.plain(), "hunter2 not json").unwrap();
        for _ in 0..2 {
            assert!(matches!(open(&dir.enc(), &store), OpenVault::Failed(_)));
            assert!(!dir.enc().exists());
        }
        let aside = set_aside(&dir.enc()).unwrap();
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 1);
        assert!(ready(open(&dir.enc(), &store)).0.hosts.is_empty());
    }

    #[test]
    fn sync_password_moves_to_keyring_only_when_it_is_kept() {
        let store = FakeStore::default();
        let (pw, removable) = sync_password(&store, Some("hunter2!"));
        assert_eq!(pw.unwrap().as_str(), "hunter2!");
        assert!(removable);
        assert_eq!(sync_password(&store, None).0.unwrap().as_str(), "hunter2!");

        let (pw, removable) = sync_password(&broken(), Some("hunter2!"));
        assert!(pw.is_none() && !removable);
    }

    /// Run in a throwaway session: `dbus-run-session` with an unlocked keyring daemon.
    #[test]
    #[ignore = "needs an unlocked OS keyring"]
    fn os_keyring_round_trip() {
        let dir = TestDir::new();
        save_plain_vault(&dir.plain(), &vault_with(&["a"])).unwrap();
        ready(open(&dir.enc(), &OsKeyring));
        assert_eq!(ready(open(&dir.enc(), &OsKeyring)).0.hosts.len(), 1);
        dir.assert_no_plaintext();
        OsKeyring.delete(VAULT_KEY_ENTRY).unwrap();
        assert!(matches!(open(&dir.enc(), &OsKeyring), OpenVault::Failed(_)));
    }
}
