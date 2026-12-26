//! One SSH terminal. The app redraws whenever its listener is called.

use crate::screen::{Key, Screen, capture, key_bytes, text_bytes};
use alacritty_terminal::term::TermMode;
use rustmius_core::core::ssh::{
    CredentialKind, HostKeyDecision, HostKeyPrompt, SshCommand, SshEvent, SshSession,
};
use rustmius_core::core::terminal::{TermEvent, TerminalState, paste_bytes, snippet_bytes};
use rustmius_core::storage::known_hosts::{HostKeyCheckResult, KnownHostEntry, now_unix_secs};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::oneshot;

#[uniffi::export(with_foreign)]
pub trait SessionListener: Send + Sync {
    /// Something changed. Called from background threads.
    fn changed(&self);
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SessionState {
    Connecting,
    Connected,
    Closed { error: Option<String> },
}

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

enum Pending {
    HostKey(HostKeyPrompt, Option<oneshot::Sender<HostKeyDecision>>),
    Credential(Prompt, Option<oneshot::Sender<Option<String>>>),
}

struct Inner {
    ssh: SshSession,
    terminal: TerminalState,
    state: SessionState,
    pending: Option<Pending>,
}

type SaveHostKey = Box<dyn Fn(KnownHostEntry) -> anyhow::Result<()> + Send + Sync>;

#[derive(uniffi::Object)]
pub struct Session {
    inner: Mutex<Inner>,
    save_host_key: SaveHostKey,
}

impl Session {
    pub(crate) fn new(
        ssh: SshSession,
        cols: u32,
        rows: u32,
        save_host_key: SaveHostKey,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                ssh,
                terminal: TerminalState::new(cols as usize, rows as usize),
                state: SessionState::Connecting,
                pending: None,
            }),
            save_host_key,
        })
    }

    /// Locks the session after applying everything that arrived from the server.
    fn sync(&self) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.drain();
        inner
    }
}

impl Inner {
    fn send(&self, bytes: Vec<u8>) {
        let _ = self.ssh.cmd_tx.send(SshCommand::Data(bytes));
    }

    fn drain(&mut self) {
        // A prompt blocks the connection, so nothing else arrives until it is answered.
        while self.pending.is_none()
            && let Ok(event) = self.ssh.evt_rx.try_recv()
        {
            match event {
                SshEvent::Connected => self.state = SessionState::Connected,
                SshEvent::Output(bytes) => {
                    self.terminal.feed_bytes(&bytes);
                    for event in self.terminal.drain_events() {
                        // Servers may not write to the phone's clipboard.
                        if let TermEvent::PtyWrite(reply) = event {
                            self.send(reply.into_bytes());
                        }
                    }
                }
                SshEvent::Error(error) => self.state = SessionState::Closed { error: Some(error) },
                SshEvent::Closed => {
                    if !matches!(self.state, SessionState::Closed { .. }) {
                        self.state = SessionState::Closed { error: None };
                    }
                }
                SshEvent::HostKeyVerification(prompt, reply) => {
                    let reply = reply.lock().unwrap_or_else(|e| e.into_inner()).take();
                    self.pending = Some(Pending::HostKey(prompt, reply));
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
                    self.pending = Some(Pending::Credential(prompt, reply));
                }
                SshEvent::OsDetected(_) | SshEvent::ExitStatus(_) => {}
            }
        }
    }
}

#[uniffi::export]
impl Session {
    pub fn state(&self) -> SessionState {
        self.sync().state.clone()
    }

    pub fn screen(&self) -> Screen {
        capture(&self.sync().terminal)
    }

    /// The question the connection is waiting on, if any.
    pub fn prompt(&self) -> Option<Prompt> {
        match self.sync().pending.as_ref()? {
            Pending::Credential(prompt, _) => Some(prompt.clone()),
            Pending::HostKey(prompt, _) => Some(Prompt::HostKey {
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
            }),
        }
    }

    /// Trusting a key remembers it. Fails, without connecting, if it cannot be saved.
    pub fn answer_host_key(&self, trust: bool) -> crate::Result<()> {
        let pending = self.sync().pending.take();
        let Some(Pending::HostKey(prompt, Some(reply))) = pending else {
            return Ok(());
        };
        if !trust {
            let _ = reply.send(HostKeyDecision::Cancel);
            return Ok(());
        }
        // On error `reply` is dropped, which the connection treats as a refusal.
        (self.save_host_key)(KnownHostEntry {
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
    pub fn answer_credential(&self, secret: Option<String>) {
        if let Some(Pending::Credential(_, Some(reply))) = self.sync().pending.take() {
            let _ = reply.send(secret);
        }
    }

    pub fn type_text(&self, text: String, ctrl: bool, alt: bool) {
        let mut inner = self.sync();
        inner.terminal.scroll_to_offset(0);
        inner.send(text_bytes(&text, ctrl, alt));
    }

    pub fn press(&self, key: Key) {
        let mut inner = self.sync();
        inner.terminal.scroll_to_offset(0);
        let app_cursor = inner.terminal.term().mode().contains(TermMode::APP_CURSOR);
        inner.send(key_bytes(key, app_cursor));
    }

    pub fn paste(&self, text: String) {
        let inner = self.sync();
        inner.send(paste_bytes(&text, inner.terminal.is_bracketed_paste()));
    }

    /// Returns `false`, sending nothing, if inserting would run a multi-line command.
    pub fn insert_command(&self, command: String, run: bool) -> bool {
        let inner = self.sync();
        match snippet_bytes(&command, inner.terminal.is_bracketed_paste(), run) {
            Some(bytes) => {
                inner.send(bytes);
                true
            }
            None => false,
        }
    }

    pub fn resize(&self, cols: u32, rows: u32) {
        let mut inner = self.sync();
        if inner.terminal.resize(cols as usize, rows as usize) {
            let _ = inner.ssh.cmd_tx.send(SshCommand::Resize { cols, rows });
        }
    }

    /// Positive values scroll towards older output.
    pub fn scroll(&self, lines: i32) {
        self.sync().terminal.scroll_display(lines);
    }

    pub fn close(&self) {
        let mut inner = self.sync();
        inner.pending = None;
        if inner.state == SessionState::Connected {
            let _ = inner.ssh.cmd_tx.send(SshCommand::Close);
        } else {
            inner.ssh.abort();
        }
        if !matches!(inner.state, SessionState::Closed { .. }) {
            inner.state = SessionState::Closed { error: None };
        }
    }
}
