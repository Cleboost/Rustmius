use super::RustmiusApp;
use super::modals::{PendingCredential, PendingHostKey};
use crate::core::forward::{ForwardHandle, spawn_forward};
use crate::core::ssh::SshEvent;
use crate::storage::jump::resolve_target;
use crate::ui::views::forwards::{ForwardAction, ForwardForm, ForwardStatus, render_forwards_view};
use anyhow::Context;
use std::collections::HashMap;
use uuid::Uuid;

pub(super) struct ForwardRun {
    /// `None` once the forward has ended; the entry is kept to show why.
    handle: Option<ForwardHandle>,
    status: ForwardStatus,
}

#[derive(Default)]
pub(super) struct ForwardsState {
    form: Option<ForwardForm>,
    /// Keyed by rule id, which is also the `tab_id` of its pending prompts.
    runs: HashMap<Uuid, ForwardRun>,
}

impl RustmiusApp {
    pub(super) fn render_forwards(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let runs = &self.forwards.runs;
        let action = render_forwards_view(
            ui,
            &self.vault.forwards,
            &self.vault.hosts,
            self.forwards.form.as_mut(),
            |id| runs.get(&id).map(|run| run.status.clone()),
        );
        match action {
            None => {}
            Some(ForwardAction::New) => self.forwards.form = Some(ForwardForm::new()),
            Some(ForwardAction::CancelEdit) => self.forwards.form = None,
            Some(ForwardAction::Edit(id)) => {
                let rule = self.vault.forwards.iter().find(|r| r.id == id);
                self.forwards.form = rule.map(ForwardForm::from_rule);
            }
            Some(ForwardAction::Save(rule)) => {
                self.stop_forward(rule.id);
                self.forwards.form = None;
                match self.vault.forwards.iter_mut().find(|r| r.id == rule.id) {
                    Some(existing) => *existing = rule,
                    None => self.vault.forwards.push(rule),
                }
                self.persist_vault(Some(ctx));
            }
            Some(ForwardAction::Delete(id)) => {
                self.stop_forward(id);
                self.forwards.form = None;
                self.vault.forwards.retain(|r| r.id != id);
                self.vault.deleted_forwards.insert(id, chrono::Utc::now());
                self.persist_vault(Some(ctx));
            }
            Some(ForwardAction::Start(id)) => self.start_forward(id, ctx),
            Some(ForwardAction::Stop(id)) => self.stop_forward(id),
        }
    }

    fn start_forward(&mut self, id: Uuid, ctx: &egui::Context) {
        let Some(rule) = self.vault.forwards.iter().find(|r| r.id == id).cloned() else {
            return;
        };
        self.stop_forward(id);
        let target = self
            .vault
            .hosts
            .iter()
            .find(|h| h.id == rule.host_id)
            .context("The host of this rule no longer exists")
            .and_then(|host| resolve_target(&self.vault, &self.ghost_hosts, host));
        let handle = spawn_forward(
            self.rt.handle(),
            target,
            rule,
            self.vault.known_hosts.clone(),
            super::repaint(ctx),
        );
        self.forwards.runs.insert(
            id,
            ForwardRun {
                handle: Some(handle),
                status: ForwardStatus::Starting,
            },
        );
    }

    fn stop_forward(&mut self, id: Uuid) {
        self.forwards.runs.remove(&id);
        self.pending_host_keys.retain(|p| p.tab_id != id);
        self.pending_credentials.retain(|c| c.tab_id != id);
    }

    pub(super) fn drain_forward_events(&mut self) {
        // A sync may delete a rule while it is running.
        let rules = &self.vault.forwards;
        self.forwards
            .runs
            .retain(|id, _| rules.iter().any(|r| r.id == *id));
        for (&tab_id, run) in &mut self.forwards.runs {
            let Some(handle) = &mut run.handle else {
                continue;
            };
            let mut closed = false;
            while let Ok(evt) = handle.evt_rx.try_recv() {
                match evt {
                    SshEvent::Connected => run.status = ForwardStatus::Active,
                    SshEvent::Error(e) => run.status = ForwardStatus::Failed(e),
                    SshEvent::Closed => closed = true,
                    SshEvent::HostKeyVerification(prompt, reply) => {
                        self.pending_host_keys.push_back(PendingHostKey {
                            tab_id,
                            prompt,
                            reply,
                        });
                    }
                    SshEvent::CredentialPrompt(prompt, reply) => {
                        self.pending_credentials.push_back(PendingCredential {
                            tab_id,
                            prompt,
                            input: String::new(),
                            show_secret: false,
                            reply,
                        });
                    }
                    SshEvent::OsDetected(_) | SshEvent::Output(_) | SshEvent::ExitStatus(_) => {}
                }
            }
            if closed {
                run.handle = None;
            }
        }
    }
}
