use super::{ActiveTab, RustmiusApp, SessionTransport};
use crate::core::ssh::SshCommand;
use crate::core::terminal::snippet_bytes;
use crate::ui::views::snippets::{SnippetAction, render_snippets_view};
use rust_i18n::t;
use uuid::Uuid;

impl RustmiusApp {
    pub(super) fn render_snippets(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let sessions: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.state.is_connected() && !tab.is_guest)
            .map(|tab| (tab.id, tab.title.clone()))
            .collect();
        let state = &mut self.snippets;
        match render_snippets_view(ui, state, &self.vault.snippets, &sessions) {
            None => {}
            Some(SnippetAction::Save(snippet)) => {
                let saved = &mut self.vault.snippets;
                match saved.iter_mut().find(|s| s.id == snippet.id) {
                    Some(existing) => *existing = snippet,
                    None => saved.push(snippet),
                }
                self.persist_vault(Some(ctx));
            }
            Some(SnippetAction::Delete(id)) => {
                self.vault.snippets.retain(|s| s.id != id);
                self.vault.deleted_snippets.insert(id, chrono::Utc::now());
                self.persist_vault(Some(ctx));
            }
            Some(SnippetAction::Send { snippet, tab, run }) => {
                self.snippets.error = None;
                self.send_snippet(snippet, tab, run);
            }
        }
    }

    pub(super) fn send_snippet(&mut self, snippet: Uuid, tab: Uuid, run: bool) {
        let Some(snippet) = self.vault.snippets.iter().find(|s| s.id == snippet) else {
            return;
        };
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab) else {
            return;
        };
        let bracketed = tab.terminal.is_bracketed_paste();
        let Some(bytes) = snippet_bytes(&snippet.command, bracketed, run) else {
            self.snippets.error = Some(t!("snip_multiline_error").to_string());
            return;
        };
        let cmd_tx = match &tab.transport {
            SessionTransport::Ssh(ssh) => &ssh.cmd_tx,
            SessionTransport::Serial { cmd_tx, .. } => cmd_tx,
        };
        let _ = cmd_tx.send(SshCommand::Data(bytes));
        self.active = ActiveTab::Session(tab.id);
    }
}
