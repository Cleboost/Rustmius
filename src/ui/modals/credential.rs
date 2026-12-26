//! SSH password / private-key passphrase prompt modal (extracted from `src/app/modals.rs`).

use crate::core::ssh::{CredentialKind, CredentialPrompt};
use crate::ui::components::modal::{PromptResult, show_prompt_dialog};
use rust_i18n::t;

/// Renders the credential prompt dialog.
/// Returns `Some(Some(secret))` on submit, `Some(None)` on cancel, or `None` while still open.
pub fn render_credential_modal(
    ctx: &egui::Context,
    prompt: &CredentialPrompt,
    input: &mut String,
    show_secret: &mut bool,
) -> Option<Option<String>> {
    let title = match &prompt.kind {
        CredentialKind::Password => t!("credential_password"),
        CredentialKind::KeyPassphrase { .. } => t!("credential_passphrase"),
    };
    let subtitle = match &prompt.kind {
        CredentialKind::Password => format!("{}@{}", prompt.username, prompt.host),
        CredentialKind::KeyPassphrase { key_path } => {
            format!("{}@{} ({key_path})", prompt.username, prompt.host)
        }
    };

    match show_prompt_dialog(
        ctx,
        "credential_prompt_modal",
        &title,
        Some(&subtitle),
        input,
        "",
        &t!("connect"),
        &t!("host_delete_cancel"),
        Some(show_secret),
        false,
    ) {
        PromptResult::Submit => Some(Some(input.clone())),
        PromptResult::Cancel => Some(None),
        PromptResult::None => None,
    }
}
