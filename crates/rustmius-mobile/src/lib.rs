//! Kotlin-facing API of Rustmius for Android. All blocking calls must run off the UI thread.

mod files;
mod prompt;
mod screen;
mod session;
mod tunnel;
mod vault;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<anyhow::Error> for MobileError {
    fn from(e: anyhow::Error) -> Self {
        Self::Failed {
            reason: format!("{e:#}"),
        }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for MobileError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed { reason: e.reason }
    }
}

type Result<T> = std::result::Result<T, MobileError>;
