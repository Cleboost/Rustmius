use super::RustmiusApp;
use crate::core::ssh::{CredentialPrompt, HostKeyDecision, HostKeyPrompt};
use crate::storage::gist_sync::load_sync_config;
use crate::storage::known_hosts::{
    KnownHostEntry, load_os_known_hosts, now_unix_secs, remove_os_known_host,
};
use crate::ui::modals::credential::render_credential_modal as render_credential_ui;
use crate::ui::modals::host_key::render_host_key_modal as render_host_key_ui;
use crate::ui::views::known_hosts::render_known_hosts_view as render_known_hosts_ui;
use crate::ui::views::unlock::render_unlock_screen as render_unlock_ui;
use uuid::Uuid;
use zeroize::Zeroizing;

pub(super) struct PendingCredential {
    pub(super) tab_id: Uuid,
    pub(super) prompt: CredentialPrompt,
    pub(super) input: String,
    pub(super) show_secret: bool,
    pub(super) reply:
        std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<Option<String>>>>>,
}

pub(super) struct PendingHostKey {
    pub(super) tab_id: Uuid,
    pub(super) prompt: HostKeyPrompt,
    pub(super) reply:
        std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<HostKeyDecision>>>>,
}

impl RustmiusApp {
    pub(super) fn render_host_key_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_host_keys.pop_front() else {
            return;
        };
        if let Some(dec) = render_host_key_ui(ctx, &pending.prompt) {
            if dec == HostKeyDecision::TrustAndSave {
                let entry = KnownHostEntry {
                    host: pending.prompt.host.clone(),
                    port: pending.prompt.port,
                    algorithm: pending.prompt.algorithm.clone(),
                    public_key_b64: pending.prompt.public_key_b64.clone(),
                    fingerprint_sha256: pending.prompt.fingerprint_sha256.clone(),
                    added_at: now_unix_secs(),
                };
                self.vault.known_hosts.retain(|e| {
                    !(e.host.eq_ignore_ascii_case(&entry.host) && e.port == entry.port)
                });
                self.vault.known_hosts.push(entry);
                self.os_known_hosts_cache = None;
                self.combined_known_hosts_cache = None;
                self.persist_vault(Some(ctx));
            }
            if let Ok(mut guard) = pending.reply.lock()
                && let Some(tx) = guard.take()
            {
                let _ = tx.send(dec);
            }
        } else {
            self.pending_host_keys.push_front(pending);
        }
    }

    pub(super) fn render_credential_modal(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.pending_credentials.pop_front() else {
            return;
        };
        if let Some(res) = render_credential_ui(
            ctx,
            &pending.prompt,
            &mut pending.input,
            &mut pending.show_secret,
        ) {
            if let Ok(mut guard) = pending.reply.lock()
                && let Some(tx) = guard.take()
            {
                let _ = tx.send(res);
            }
        } else {
            self.pending_credentials.push_front(pending);
        }
    }

    pub(super) fn render_known_hosts_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let vault_len = self.vault.known_hosts.len();
        let needs_rebuild = match &self.combined_known_hosts_cache {
            Some((cached_len, _)) => {
                *cached_len != vault_len || self.os_known_hosts_cache.is_none()
            }
            None => true,
        };
        if needs_rebuild {
            let os_entries = self
                .os_known_hosts_cache
                .get_or_insert_with(load_os_known_hosts);
            let mut combined: Vec<(KnownHostEntry, bool)> =
                Vec::with_capacity(self.vault.known_hosts.len() + os_entries.len());
            let mut seen: std::collections::HashSet<(String, u16)> =
                std::collections::HashSet::with_capacity(self.vault.known_hosts.len());
            for e in &self.vault.known_hosts {
                seen.insert((e.host.to_ascii_lowercase(), e.port));
                combined.push((e.clone(), true));
            }
            for os_e in os_entries.iter() {
                if !seen.contains(&(os_e.host.to_ascii_lowercase(), os_e.port)) {
                    combined.push((os_e.clone(), false));
                }
            }
            self.combined_known_hosts_cache = Some((vault_len, combined));
        }

        let combined = &self.combined_known_hosts_cache.as_ref().unwrap().1;
        if let Some((h, p)) = render_known_hosts_ui(ui, combined) {
            self.vault
                .known_hosts
                .retain(|e| !(e.host.eq_ignore_ascii_case(&h) && e.port == p));
            let _ = remove_os_known_host(&h, p);
            self.os_known_hosts_cache = None;
            self.combined_known_hosts_cache = None;
            self.persist_vault(Some(ctx));
        }
    }

    pub(super) fn render_unlock_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if render_unlock_ui(
            ui,
            &mut self.unlock_password,
            &mut self.unlock_show_password,
            self.unlock_error.as_deref(),
        ) {
            match load_sync_config(&self.sync_path, &self.unlock_password) {
                Ok(cfg) => {
                    let auto = cfg.auto_sync;
                    let pw = std::mem::take(&mut self.unlock_password);
                    self.sync_cfg = Some(cfg);
                    self.master_password = Some(Zeroizing::new(pw));
                    self.unlock_error = None;
                    self.sync_locked = false;
                    if auto {
                        self.spawn_pull(ctx.clone());
                    }
                }
                Err(e) => {
                    self.unlock_error = Some(format!("{e}"));
                }
            }
        }
    }
}
