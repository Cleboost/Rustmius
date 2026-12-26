use super::{RustmiusApp, VaultGate};
use crate::core::ssh::{CredentialPrompt, HostKeyDecision, HostKeyPrompt};
use crate::storage::Vault;
use crate::storage::gist_sync::load_sync_config;
use crate::storage::known_hosts::{
    KnownHostEntry, load_os_known_hosts, now_unix_secs, remove_os_known_host,
};
use crate::storage::local_vault::{self, OpenVault, OsKeyring, VaultKey};
use crate::storage::ssh_config::find_unimported_ssh_hosts;
use crate::storage::store::save_app_settings;
use crate::ui::modals::credential::render_credential_modal as render_credential_ui;
use crate::ui::modals::host_key::render_host_key_modal as render_host_key_ui;
use crate::ui::views::known_hosts::render_known_hosts_view as render_known_hosts_ui;
use crate::ui::views::unlock::{
    UnlockCard, VaultErrorAction, render_unlock_screen as render_unlock_ui, render_vault_error,
};
use rust_i18n::t;
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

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
        let os_entries = self
            .os_known_hosts_cache
            .get_or_insert_with(load_os_known_hosts)
            .clone();
        let mut combined: Vec<(KnownHostEntry, bool)> = self
            .vault
            .known_hosts
            .iter()
            .cloned()
            .map(|e| (e, true))
            .collect();
        for os_e in os_entries {
            if !combined
                .iter()
                .any(|(e, _)| e.host.eq_ignore_ascii_case(&os_e.host) && e.port == os_e.port)
            {
                combined.push((os_e, false));
            }
        }

        if let Some((h, p)) = render_known_hosts_ui(ui, &combined) {
            self.vault
                .known_hosts
                .retain(|e| !(e.host.eq_ignore_ascii_case(&h) && e.port == p));
            let _ = remove_os_known_host(&h, p);
            self.os_known_hosts_cache = None;
            self.persist_vault(Some(ctx));
        }
    }

    pub(super) fn is_locked(&self) -> bool {
        self.sync_locked || !matches!(self.vault_gate, VaultGate::Open)
    }

    pub(super) fn split_open_vault(opened: OpenVault) -> (Vault, Option<VaultKey>, VaultGate) {
        let gate = match opened {
            OpenVault::Ready(vault, key) => return (vault, Some(key), VaultGate::Open),
            OpenVault::NeedsPassword => VaultGate::Unlock,
            OpenVault::NeedsNewPassword => VaultGate::Create,
            OpenVault::Failed(error) => {
                tracing::error!("Failed to open the local vault: {error}");
                VaultGate::Failed {
                    error,
                    confirm_reset: false,
                }
            }
        };
        (Vault::new(), None, gate)
    }

    /// Must not run while the vault is locked: the pull result is merged into it and saved.
    pub(super) fn pull_if_auto_sync(&mut self, ctx: &egui::Context) {
        if !self.is_locked() && self.sync_cfg.as_ref().is_some_and(|cfg| cfg.auto_sync) {
            self.spawn_pull(ctx.clone());
        }
    }

    fn reopen_vault(&mut self, ctx: &egui::Context) {
        let opened = local_vault::open(&self.vault_path, &OsKeyring);
        (self.vault, self.vault_key, self.vault_gate) = Self::split_open_vault(opened);
        self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
        self.pull_if_auto_sync(ctx);
    }

    fn unlock_sync(&mut self, password: Zeroizing<String>) -> anyhow::Result<()> {
        self.sync_cfg = Some(load_sync_config(&self.sync_path, &password)?);
        self.master_password = Some(password);
        self.sync_locked = false;
        // The user has just typed it, so the legacy plaintext copy is no longer the only one.
        if self.app_settings.auto_unlock_password.take().is_some()
            && let Err(e) = save_app_settings(&self.settings_path, &self.app_settings)
        {
            self.report_write_error("Failed to save settings", e);
        }
        Ok(())
    }

    pub(super) fn render_vault_gate(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let creating = match &mut self.vault_gate {
            VaultGate::Open => return,
            VaultGate::Unlock => false,
            VaultGate::Create => true,
            VaultGate::Failed {
                error,
                confirm_reset,
            } => {
                match render_vault_error(ui, error, *confirm_reset) {
                    VaultErrorAction::None => {}
                    VaultErrorAction::Retry => self.reopen_vault(ctx),
                    VaultErrorAction::StartEmpty if !*confirm_reset => *confirm_reset = true,
                    VaultErrorAction::StartEmpty => {
                        match local_vault::set_aside(&self.vault_path) {
                            Ok(dir) => {
                                tracing::warn!("Previous vault files moved to {}", dir.display());
                                self.reopen_vault(ctx);
                            }
                            Err(e) => *error = format!("{e:#}"),
                        }
                    }
                }
                return;
            }
        };

        let (title, desc, submit) = if creating {
            (
                t!("vault_create_title"),
                t!("vault_create_desc"),
                t!("vault_create_btn"),
            )
        } else {
            (
                t!("vault_unlock_title"),
                t!("vault_unlock_desc"),
                t!("unlock_btn"),
            )
        };
        let card = UnlockCard {
            title: &title,
            desc: &desc,
            submit: &submit,
        };
        let confirm = creating.then_some(&mut self.unlock_confirm);
        if !render_unlock_ui(
            ui,
            card,
            &mut self.unlock_password,
            confirm,
            &mut self.unlock_show_password,
            self.unlock_error.as_deref(),
        ) {
            return;
        }
        if creating && self.unlock_password != self.unlock_confirm {
            self.unlock_error = Some(t!("vault_pw_mismatch").to_string());
            return;
        }
        let result = if creating {
            local_vault::create_with_password(&self.vault_path, &self.unlock_password)
        } else {
            local_vault::unlock_with_password(&self.vault_path, &self.unlock_password)
        };
        match result {
            Ok((vault, key)) => {
                self.vault = vault;
                self.vault_key = Some(key);
                self.vault_gate = VaultGate::Open;
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                self.unlock_error = None;
                self.unlock_confirm.zeroize();
                let password = Zeroizing::new(std::mem::take(&mut self.unlock_password));
                // Spare a second prompt when both vaults share the same password.
                if self.sync_locked {
                    let _ = self.unlock_sync(password);
                }
                self.pull_if_auto_sync(ctx);
            }
            Err(e) => self.unlock_error = Some(format!("{e:#}")),
        }
    }

    pub(super) fn render_unlock_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (title, desc, submit) = (t!("unlock_title"), t!("unlock_desc"), t!("unlock_btn"));
        let card = UnlockCard {
            title: &title,
            desc: &desc,
            submit: &submit,
        };
        if render_unlock_ui(
            ui,
            card,
            &mut self.unlock_password,
            None,
            &mut self.unlock_show_password,
            self.unlock_error.as_deref(),
        ) {
            match self.unlock_sync(Zeroizing::new(self.unlock_password.clone())) {
                Ok(()) => {
                    self.unlock_password.zeroize();
                    self.unlock_error = None;
                    self.pull_if_auto_sync(ctx);
                }
                Err(e) => self.unlock_error = Some(format!("{e}")),
            }
        }
    }
}
