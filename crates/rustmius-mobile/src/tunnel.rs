//! A running port forward.

use crate::prompt::{self, Pending, Prompt, SaveHostKey};
use rustmius_core::core::forward::ForwardHandle;
use rustmius_core::core::ssh::SshEvent;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum TunnelState {
    Starting,
    Active,
    Closed { error: Option<String> },
}

struct Inner {
    /// `None` once stopped. Dropping it closes the port and its connections.
    handle: Option<ForwardHandle>,
    state: TunnelState,
    pending: Option<Pending>,
}

#[derive(uniffi::Object)]
pub struct Tunnel {
    inner: Mutex<Inner>,
    save_host_key: SaveHostKey,
}

impl Tunnel {
    pub(crate) fn new(handle: ForwardHandle, save_host_key: SaveHostKey) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                handle: Some(handle),
                state: TunnelState::Starting,
                pending: None,
            }),
            save_host_key,
        })
    }

    fn sync(&self) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        while inner.pending.is_none()
            && let Some(event) = inner.handle.as_mut().and_then(|h| h.evt_rx.try_recv().ok())
        {
            match Pending::from_event(event) {
                Ok(pending) => inner.pending = Some(pending),
                Err(event) => match *event {
                    SshEvent::Connected => inner.state = TunnelState::Active,
                    SshEvent::Error(e) => inner.state = TunnelState::Closed { error: Some(e) },
                    SshEvent::Closed => {
                        inner.handle = None;
                        if !matches!(inner.state, TunnelState::Closed { .. }) {
                            inner.state = TunnelState::Closed { error: None };
                        }
                    }
                    _ => {}
                },
            }
        }
        inner
    }
}

#[uniffi::export]
impl Tunnel {
    pub fn state(&self) -> TunnelState {
        self.sync().state.clone()
    }

    /// The question the connection is waiting on, if any.
    pub fn prompt(&self) -> Option<Prompt> {
        Some(self.sync().pending.as_ref()?.describe())
    }

    pub fn answer_host_key(&self, trust: bool) -> crate::Result<()> {
        let pending = self.sync().pending.take();
        prompt::answer_host_key(pending, trust, &self.save_host_key)
    }

    pub fn answer_credential(&self, secret: Option<String>) {
        let pending = self.sync().pending.take();
        prompt::answer_credential(pending, secret);
    }

    pub fn stop(&self) {
        let mut inner = self.sync();
        inner.pending = None;
        inner.handle = None;
        if !matches!(inner.state, TunnelState::Closed { .. }) {
            inner.state = TunnelState::Closed { error: None };
        }
    }
}
