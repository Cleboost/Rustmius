//! One SSH terminal. The app redraws whenever its listener is called.

use crate::prompt::{self, Pending, Prompt, SaveHostKey};
use crate::screen::{Key, Screen, capture, key_bytes, text_bytes};
use alacritty_terminal::term::TermMode;
use rustmius_core::core::ssh::{SshCommand, SshEvent, SshSession};
use rustmius_core::core::term_theme;
use rustmius_core::core::terminal::{TermEvent, TerminalState, paste_bytes, snippet_bytes};
use rustmius_core::storage::OsKind;
use std::sync::{Arc, Mutex, MutexGuard};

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

/// Remembers which system a server runs, to show its logo.
pub(crate) type SaveOs = Box<dyn Fn(OsKind) + Send + Sync>;

struct Inner {
    ssh: SshSession,
    terminal: TerminalState,
    state: SessionState,
    pending: Option<Pending>,
    save_os: SaveOs,
}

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
        save_os: SaveOs,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                ssh,
                terminal: TerminalState::new(cols as usize, rows as usize),
                state: SessionState::Connecting,
                pending: None,
                save_os,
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
                SshEvent::HostKeyVerification(..) | SshEvent::CredentialPrompt(..) => {
                    self.pending = Pending::from_event(event).ok();
                }
                SshEvent::OsDetected(os) => (self.save_os)(os),
                SshEvent::ExitStatus(_) => {}
            }
        }
    }
}

#[uniffi::export]
impl Session {
    pub fn state(&self) -> SessionState {
        self.sync().state.clone()
    }

    /// Contents in the colours of a theme from `terminal_themes`.
    pub fn screen(&self, theme: String) -> Screen {
        capture(&self.sync().terminal, term_theme::by_id(&theme))
    }

    /// The question the connection is waiting on, if any.
    pub fn prompt(&self) -> Option<Prompt> {
        Some(self.sync().pending.as_ref()?.describe())
    }

    /// Trusting a key remembers it. Fails, without connecting, if it cannot be saved.
    pub fn answer_host_key(&self, trust: bool) -> crate::Result<()> {
        let pending = self.sync().pending.take();
        prompt::answer_host_key(pending, trust, &self.save_host_key)
    }

    /// `None` cancels the connection.
    pub fn answer_credential(&self, secret: Option<String>) {
        let pending = self.sync().pending.take();
        prompt::answer_credential(pending, secret);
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

    /// Positive values scroll towards older output. Programs that handle scrolling themselves
    /// receive it as a mouse wheel at that cell, or as arrow keys. Returns whether our own history
    /// moved, so a fling knows when to stop.
    pub fn scroll(&self, lines: i32, col: u32, row: u32) -> bool {
        let mut inner = self.sync();
        match inner
            .terminal
            .wheel_bytes(lines, col as usize, row as usize)
        {
            Some(bytes) => {
                inner.send(bytes);
                false
            }
            None => {
                let before = inner.terminal.scroll_info().0;
                inner.terminal.scroll_display(lines);
                inner.terminal.scroll_info().0 != before
            }
        }
    }

    pub fn scroll_to_bottom(&self) {
        self.sync().terminal.scroll_to_offset(0);
    }

    /// Selects the word under a visible cell.
    pub fn select_word(&self, col: u32, row: u32) {
        self.sync().terminal.select_word(col as usize, row as usize);
    }

    pub fn select_to(&self, col: u32, row: u32) {
        let mut inner = self.sync();
        inner.terminal.update_selection(col as usize, row as usize);
    }

    pub fn clear_selection(&self) {
        self.sync().terminal.clear_selection();
    }

    /// Selects the next match, older or newer than the selected one. Returns whether there is any.
    pub fn find(&self, text: &str, older: bool) -> bool {
        self.sync().terminal.find(text, older)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.sync().terminal.selection_text()
    }

    /// Not named `close`: Kotlin objects already have that, to release their memory.
    pub fn disconnect(&self) {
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
