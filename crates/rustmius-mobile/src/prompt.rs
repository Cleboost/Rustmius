//! Questions a connection asks before it can continue, shared by terminals, tunnels and files.

use rustmius_core::core::ssh::{CredentialKind, HostKeyDecision, HostKeyPrompt, SshEvent};
use rustmius_core::storage::known_hosts::{HostKeyCheckResult, KnownHostEntry, now_unix_secs};
use tokio::sync::oneshot;

#[derive(Debug, Clone, uniffi::Enum)]
pub enum Prompt {
    HostKey {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
        /// Set when a different key was trusted before, which may mean an attack.
        old_fingerprint: Option<String>,
    },
    Password {
        host: String,
        username: String,
    },
    Passphrase {
        key: String,
    },
}

pub(crate) type SaveHostKey = Box<dyn Fn(KnownHostEntry) -> anyhow::Result<()> + Send + Sync>;

pub(crate) enum Pending {
    HostKey(HostKeyPrompt, Option<oneshot::Sender<HostKeyDecision>>),
    Credential(Prompt, Option<oneshot::Sender<Option<String>>>),
}

impl Pending {
    /// Takes the question out of an event, or gives any other event back.
    pub fn from_event(event: SshEvent) -> Result<Self, Box<SshEvent>> {
        match event {
            SshEvent::HostKeyVerification(prompt, reply) => {
                let reply = reply.lock().unwrap_or_else(|e| e.into_inner()).take();
                Ok(Self::HostKey(prompt, reply))
            }
            SshEvent::CredentialPrompt(prompt, reply) => {
                let reply = reply.lock().unwrap_or_else(|e| e.into_inner()).take();
                let prompt = match prompt.kind {
                    CredentialKind::Password => Prompt::Password {
                        host: prompt.host,
                        username: prompt.username,
                    },
                    CredentialKind::KeyPassphrase { key_path } => {
                        Prompt::Passphrase { key: key_path }
                    }
                };
                Ok(Self::Credential(prompt, reply))
            }
            other => Err(Box::new(other)),
        }
    }

    pub fn describe(&self) -> Prompt {
        match self {
            Self::Credential(prompt, _) => prompt.clone(),
            Self::HostKey(prompt, _) => Prompt::HostKey {
                host: prompt.host.clone(),
                port: prompt.port,
                algorithm: prompt.algorithm.clone(),
                fingerprint: prompt.fingerprint_sha256.clone(),
                old_fingerprint: match &prompt.status {
                    HostKeyCheckResult::Changed {
                        old_fingerprint, ..
                    } => Some(old_fingerprint.clone()),
                    _ => None,
                },
            },
        }
    }
}

/// Trusting a key remembers it. Fails, without connecting, if it cannot be saved.
pub(crate) fn answer_host_key(
    pending: Option<Pending>,
    trust: bool,
    save: &SaveHostKey,
) -> crate::Result<()> {
    let Some(Pending::HostKey(prompt, Some(reply))) = pending else {
        return Ok(());
    };
    if !trust {
        let _ = reply.send(HostKeyDecision::Cancel);
        return Ok(());
    }
    // On error `reply` is dropped, which the connection treats as a refusal.
    save(KnownHostEntry {
        host: prompt.host,
        port: prompt.port,
        algorithm: prompt.algorithm,
        public_key_b64: prompt.public_key_b64,
        fingerprint_sha256: prompt.fingerprint_sha256,
        added_at: now_unix_secs(),
    })?;
    let _ = reply.send(HostKeyDecision::AllowOnce);
    Ok(())
}

/// `None` cancels the connection.
pub(crate) fn answer_credential(pending: Option<Pending>, secret: Option<String>) {
    if let Some(Pending::Credential(_, Some(reply))) = pending {
        let _ = reply.send(secret);
    }
}
