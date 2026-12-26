use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use russh::keys::{
    Algorithm, EcdsaCurve, HashAlg, PrivateKey, decode_secret_key, ssh_key::LineEnding,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroize;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum SshKeyType {
    #[default]
    Ed25519,
    Ecdsa,
    Rsa,
}

impl SshKeyType {
    pub const ALL: [SshKeyType; 3] = [SshKeyType::Ed25519, SshKeyType::Ecdsa, SshKeyType::Rsa];

    pub fn label(self) -> &'static str {
        match self {
            SshKeyType::Ed25519 => "ED25519",
            SshKeyType::Ecdsa => "ECDSA",
            SshKeyType::Rsa => "RSA",
        }
    }

    pub fn openssh_hint(self) -> &'static str {
        match self {
            SshKeyType::Ed25519 => "OpenSSH 6.5+",
            SshKeyType::Ecdsa => "OpenSSH 5.7+",
            SshKeyType::Rsa => "Legacy devices",
        }
    }

    pub fn from_algorithm(alg: &Algorithm) -> Self {
        match alg {
            Algorithm::Ed25519 => SshKeyType::Ed25519,
            Algorithm::Ecdsa { .. } => SshKeyType::Ecdsa,
            Algorithm::Rsa { .. } => SshKeyType::Rsa,
            _ => SshKeyType::Ed25519,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SshKeyEntry {
    pub id: Uuid,
    pub label: String,
    pub key_type: SshKeyType,
    pub public_key: String,
    pub fingerprint_sha256: String,
    pub private_key_pem: String,
    #[serde(default)]
    pub passphrase: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl Drop for SshKeyEntry {
    fn drop(&mut self) {
        self.private_key_pem.zeroize();
        if let Some(ref mut pw) = self.passphrase {
            pw.zeroize();
        }
    }
}

impl SshKeyEntry {
    pub fn display_label(&self) -> &str {
        if self.label.trim().is_empty() {
            "Untitled key"
        } else {
            &self.label
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum EcdsaCurveSize {
    #[default]
    Bits521,
    Bits384,
    Bits256,
}

impl EcdsaCurveSize {
    pub const ALL: [EcdsaCurveSize; 3] = [
        EcdsaCurveSize::Bits521,
        EcdsaCurveSize::Bits384,
        EcdsaCurveSize::Bits256,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EcdsaCurveSize::Bits521 => "521",
            EcdsaCurveSize::Bits384 => "384",
            EcdsaCurveSize::Bits256 => "256",
        }
    }

    pub fn to_curve(self) -> EcdsaCurve {
        match self {
            EcdsaCurveSize::Bits521 => EcdsaCurve::NistP521,
            EcdsaCurveSize::Bits384 => EcdsaCurve::NistP384,
            EcdsaCurveSize::Bits256 => EcdsaCurve::NistP256,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum RsaKeySize {
    #[default]
    Bits4096,
    Bits2048,
    Bits1024,
}

impl RsaKeySize {
    pub const ALL: [RsaKeySize; 3] = [
        RsaKeySize::Bits4096,
        RsaKeySize::Bits2048,
        RsaKeySize::Bits1024,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RsaKeySize::Bits4096 => "4096",
            RsaKeySize::Bits2048 => "2048",
            RsaKeySize::Bits1024 => "1024",
        }
    }

    #[allow(dead_code)]
    pub fn bits(self) -> usize {
        match self {
            RsaKeySize::Bits4096 => 4096,
            RsaKeySize::Bits2048 => 2048,
            RsaKeySize::Bits1024 => 1024,
        }
    }
}

pub fn generate_ssh_key(
    label: String,
    key_type: SshKeyType,
    ecdsa_bits: EcdsaCurveSize,
    rsa_bits: RsaKeySize,
    passphrase: Option<&str>,
    save_passphrase: bool,
) -> Result<SshKeyEntry> {
    let mut rng = rand::rng();
    let private_key = match key_type {
        SshKeyType::Ed25519 => PrivateKey::random(&mut rng, Algorithm::Ed25519)
            .context("Failed to generate Ed25519 key")?,
        SshKeyType::Ecdsa => PrivateKey::random(
            &mut rng,
            Algorithm::Ecdsa {
                curve: ecdsa_bits.to_curve(),
            },
        )
        .context("Failed to generate ECDSA key")?,
        SshKeyType::Rsa => {
            let rsa_key = rsa::PrivateKey::new(&mut rng, rsa_bits.bits())
                .with_context(|| format!("Failed to generate {}-bit RSA key", rsa_bits.bits()))?;
            let kp = russh::keys::ssh_key::private::RsaKeypair::try_from(rsa_key)
                .context("Failed to convert RSA keypair")?;
            PrivateKey::new(
                russh::keys::ssh_key::private::KeypairData::Rsa(kp),
                label.trim(),
            )
            .context("Failed to wrap RSA private key")?
        }
    };

    let comment = label.trim().to_string();
    let mut pub_key = private_key.public_key().clone();
    if !comment.is_empty() {
        pub_key.set_comment(comment);
    }
    let public_key = pub_key
        .to_openssh()
        .context("Failed to serialize public key")?;
    let fingerprint_sha256 = pub_key.fingerprint(HashAlg::Sha256).to_string();

    let clean_pw = passphrase.map(str::trim).filter(|s| !s.is_empty());
    let private_key_pem = if let Some(pw) = clean_pw {
        let encrypted = private_key
            .encrypt(&mut rng, pw)
            .context("Failed to encrypt private key with passphrase")?;
        encrypted
            .to_openssh(LineEnding::LF)
            .context("Failed to serialize encrypted private key")?
            .to_string()
    } else {
        private_key
            .to_openssh(LineEnding::LF)
            .context("Failed to serialize private key")?
            .to_string()
    };

    Ok(SshKeyEntry {
        id: Uuid::new_v4(),
        label: label.trim().to_string(),
        key_type,
        public_key,
        fingerprint_sha256,
        private_key_pem,
        passphrase: if save_passphrase {
            clean_pw.map(ToString::to_string)
        } else {
            None
        },
        updated_at: Utc::now(),
    })
}

pub fn import_ssh_key_pem(
    label: String,
    pem: &str,
    passphrase: Option<&str>,
    save_passphrase: bool,
) -> Result<SshKeyEntry> {
    let trimmed = pem.trim();
    if trimmed.is_empty() {
        bail!("Private key cannot be empty");
    }

    let clean_pw = passphrase.map(str::trim).filter(|s| !s.is_empty());
    let key = decode_secret_key(trimmed, clean_pw)
        .context("Failed to decode SSH private key (check format and passphrase)")?;

    let key_type = SshKeyType::from_algorithm(&key.algorithm());
    let public_key = key
        .public_key()
        .to_openssh()
        .context("Failed to extract OpenSSH public key")?;
    let fingerprint_sha256 = key.public_key().fingerprint(HashAlg::Sha256).to_string();

    Ok(SshKeyEntry {
        id: Uuid::new_v4(),
        label: label.trim().to_string(),
        key_type,
        public_key,
        fingerprint_sha256,
        private_key_pem: trimmed.to_string(),
        passphrase: if save_passphrase {
            clean_pw.map(ToString::to_string)
        } else {
            None
        },
        updated_at: Utc::now(),
    })
}

#[allow(dead_code)]
pub fn decode_keychain_secret_key(pem: &str, passphrase: Option<&str>) -> Result<PrivateKey> {
    decode_secret_key(pem, passphrase).context("Failed to unlock keychain private key")
}

#[derive(Debug, Clone)]
pub struct DiscoveredSshKey {
    pub name: String,
    pub path: std::path::PathBuf,
    pub private_key_pem: String,
    pub public_key: Option<String>,
}

/// Scans the OS default `~/.ssh` directory (or `%USERPROFILE%\.ssh` on Windows)
/// for SSH private key files.
pub fn discover_system_ssh_keys() -> Vec<DiscoveredSshKey> {
    let Some(dirs) = directories::UserDirs::new() else {
        return Vec::new();
    };
    let ssh_dir = dirs.home_dir().join(".ssh");
    let Ok(entries) = std::fs::read_dir(&ssh_dir) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.ends_with(".pub")
            || matches!(
                name,
                "config" | "known_hosts" | "known_hosts.old" | "authorized_keys" | "environment"
            )
        {
            continue;
        }
        if entry
            .metadata()
            .map(|m| m.len() > 64 * 1024)
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let trimmed = content.trim();
        if !trimmed.starts_with("-----BEGIN ") || !trimmed.contains("PRIVATE KEY-----") {
            continue;
        }
        let pub_path = path.with_file_name(format!("{name}.pub"));
        let public_key = std::fs::read_to_string(pub_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        found.push(DiscoveredSshKey {
            name: name.to_string(),
            path,
            private_key_pem: trimmed.to_string(),
            public_key,
        });
    }

    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_ed25519_without_passphrase() {
        let entry = generate_ssh_key(
            "My key".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(entry.label, "My key");
        assert_eq!(entry.key_type, SshKeyType::Ed25519);
        assert!(entry.public_key.starts_with("ssh-ed25519 "));
        assert!(entry.fingerprint_sha256.starts_with("SHA256:"));
        assert!(entry.passphrase.is_none());

        let decoded = decode_keychain_secret_key(&entry.private_key_pem, None).unwrap();
        assert_eq!(
            decoded
                .public_key()
                .fingerprint(HashAlg::Sha256)
                .to_string(),
            entry.fingerprint_sha256
        );
    }

    #[test]
    fn generate_ed25519_with_saved_passphrase() {
        let entry = generate_ssh_key(
            "Protected".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            Some("secret123"),
            true,
        )
        .unwrap();
        assert_eq!(entry.passphrase.as_deref(), Some("secret123"));
        assert!(decode_keychain_secret_key(&entry.private_key_pem, None).is_err());
        let decoded =
            decode_keychain_secret_key(&entry.private_key_pem, Some("secret123")).unwrap();
        assert_eq!(
            decoded
                .public_key()
                .fingerprint(HashAlg::Sha256)
                .to_string(),
            entry.fingerprint_sha256
        );
    }

    #[test]
    fn import_round_trip() {
        let generated = generate_ssh_key(
            "Orig".into(),
            SshKeyType::Ecdsa,
            EcdsaCurveSize::Bits384,
            RsaKeySize::default(),
            None,
            false,
        )
        .unwrap();
        let imported =
            import_ssh_key_pem("Imported".into(), &generated.private_key_pem, None, false).unwrap();
        assert_eq!(imported.key_type, SshKeyType::Ecdsa);
        assert_eq!(imported.fingerprint_sha256, generated.fingerprint_sha256);
    }

    #[test]
    fn import_private_key_auto_derives_public_key() {
        let generated = generate_ssh_key(
            "OnlyPriv".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            None,
            false,
        )
        .unwrap();
        let imported =
            import_ssh_key_pem("Derived".into(), &generated.private_key_pem, None, false).unwrap();

        assert!(imported.public_key.starts_with("ssh-ed25519 "));
        assert_eq!(
            imported.public_key.split_whitespace().nth(1),
            generated.public_key.split_whitespace().nth(1)
        );
        assert_eq!(imported.fingerprint_sha256, generated.fingerprint_sha256);
    }

    #[test]
    fn import_encrypted_key_requires_correct_passphrase() {
        let generated = generate_ssh_key(
            "Enc".into(),
            SshKeyType::Ed25519,
            EcdsaCurveSize::default(),
            RsaKeySize::default(),
            Some("my-strong-pw"),
            false,
        )
        .unwrap();
        assert!(generated.passphrase.is_none());

        assert!(import_ssh_key_pem("Enc".into(), &generated.private_key_pem, None, false).is_err());
        assert!(
            import_ssh_key_pem(
                "Enc".into(),
                &generated.private_key_pem,
                Some("wrong"),
                false
            )
            .is_err()
        );

        let imported = import_ssh_key_pem(
            "Enc".into(),
            &generated.private_key_pem,
            Some("my-strong-pw"),
            true,
        )
        .unwrap();
        assert_eq!(imported.passphrase.as_deref(), Some("my-strong-pw"));
        assert_eq!(imported.fingerprint_sha256, generated.fingerprint_sha256);
    }

    #[test]
    fn generate_rsa_respects_key_size() {
        let entry = generate_ssh_key(
            "Rsa2048".into(),
            SshKeyType::Rsa,
            EcdsaCurveSize::default(),
            RsaKeySize::Bits2048,
            None,
            false,
        )
        .unwrap();
        assert_eq!(entry.key_type, SshKeyType::Rsa);
        assert!(entry.public_key.starts_with("ssh-rsa "));
        assert!(decode_keychain_secret_key(&entry.private_key_pem, None).is_ok());
    }
}
