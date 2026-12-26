//! Lets background tasks tell the user interface that there is something new to show.

use std::sync::Arc;

#[derive(Clone)]
pub struct Repaint(Arc<dyn Fn() + Send + Sync>);

impl Repaint {
    pub fn new(callback: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(callback))
    }

    pub fn request_repaint(&self) {
        (self.0)();
    }
}

/// Does nothing, for callers that poll.
impl Default for Repaint {
    fn default() -> Self {
        Self::new(|| {})
    }
}
