use super::RustmiusApp;
use crate::storage::Vault;
use crate::storage::gist_sync::{
    SyncConfig, create_vault_gist, decode_encrypted_vault, encode_encrypted_vault,
    fetch_vault_gist, find_existing_vault_gist, merge_vaults, push_vault_merged, save_sync_config,
    vaults_equivalent,
};
use crate::storage::local_vault::{self, OsKeyring, SYNC_PASSWORD_ENTRY, SecretStore};
use crate::storage::ssh_config::find_unimported_ssh_hosts;
use crate::storage::store::{save_app_settings, validate_master_password};
use crate::ui::modals::settings::{SyncOnboardingStep, SyncUiAction};
use chrono::Utc;
use rust_i18n::t;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

pub(super) enum SyncEvent {
    Created {
        cfg: SyncConfig,
        password: Zeroizing<String>,
    },
    Connected {
        cfg: SyncConfig,
        password: Zeroizing<String>,
        remote_vault: Vault,
    },
    Pulled {
        remote_vault: Vault,
    },
    Pushed {
        merged_vault: Vault,
    },
    Error(String),
}

pub(super) struct PushRequest {
    token: String,
    gist_id: String,
    vault: Vault,
    password: Zeroizing<String>,
    ctx: egui::Context,
}

impl RustmiusApp {
    pub(super) fn report_write_error(&mut self, action: &str, err: anyhow::Error) {
        let msg = format!("{action}: {err:#}");
        tracing::error!("{msg}");
        self.settings_modal.sync_error = Some(msg);
    }

    fn save_vault(&self) -> anyhow::Result<()> {
        let key = self
            .vault_key
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("The local vault is locked"))?;
        local_vault::save(&self.vault_path, &self.vault, key)
    }

    /// Drops the remembered sync password from the keyring and from legacy settings.
    fn forget_sync_password(&mut self) {
        self.app_settings.auto_unlock = false;
        self.app_settings.auto_unlock_password = None;
        if let Err(e) = OsKeyring.delete(SYNC_PASSWORD_ENTRY) {
            tracing::warn!("Failed to remove the sync password from the system keyring: {e:#}");
        }
    }

    pub(super) fn persist_vault(&mut self, ctx: Option<&egui::Context>) {
        if let Err(e) = self.save_vault() {
            self.report_write_error("Failed to save vault", e);
        }
        if let (Some(cfg), Some(pw), Some(ctx)) = (&self.sync_cfg, &self.master_password, ctx)
            && cfg.auto_sync
        {
            self.spawn_push(
                cfg.github_token.clone(),
                cfg.gist_id.clone(),
                pw.clone(),
                ctx.clone(),
            );
        }
    }

    fn spawn_create_sync(&mut self, token: String, password: String, ctx: egui::Context) {
        let password = Zeroizing::new(password);
        self.sync_in_progress += 1;
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(t!("sync_status_creating").to_string());
        let vault = self.vault.clone();
        let tx = self.sync_tx.clone();
        self.rt.spawn(async move {
            let res = async {
                let b64 = encode_encrypted_vault(&vault, &password)?;
                let gist_id = create_vault_gist(&token, &b64).await?;
                Ok::<SyncConfig, anyhow::Error>(SyncConfig {
                    github_token: token,
                    gist_id,
                    auto_sync: true,
                    last_sync: Some(Utc::now()),
                })
            }
            .await;
            match res {
                Ok(cfg) => {
                    let _ = tx.send(SyncEvent::Created { cfg, password });
                }
                Err(e) => {
                    let _ = tx.send(SyncEvent::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_connect_existing(&mut self, token: String, password: String, ctx: egui::Context) {
        let password = Zeroizing::new(password);
        self.sync_in_progress += 1;
        let not_found_msg = t!("sync_err_not_found").into_owned();
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(t!("sync_status_searching").to_string());
        let tx = self.sync_tx.clone();
        self.rt.spawn(async move {
            let res = async {
                let found = find_existing_vault_gist(&token).await?;
                let Some((gist_id, content)) = found else {
                    anyhow::bail!("{not_found_msg}");
                };
                let remote_vault = decode_encrypted_vault(&content, &password)?;
                let cfg = SyncConfig {
                    github_token: token,
                    gist_id,
                    auto_sync: true,
                    last_sync: Some(Utc::now()),
                };
                Ok::<(SyncConfig, Vault), anyhow::Error>((cfg, remote_vault))
            }
            .await;
            match res {
                Ok((cfg, remote_vault)) => {
                    let _ = tx.send(SyncEvent::Connected {
                        cfg,
                        password,
                        remote_vault,
                    });
                }
                Err(e) => {
                    let _ = tx.send(SyncEvent::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    pub(super) fn spawn_pull(&mut self, ctx: egui::Context) {
        let (Some(cfg), Some(pw)) = (&self.sync_cfg, &self.master_password) else {
            return;
        };
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(t!("sync_status_syncing").to_string());
        let token = cfg.github_token.clone();
        let gist_id = cfg.gist_id.clone();
        self.sync_in_progress += 1;
        let password = pw.clone();
        let tx = self.sync_tx.clone();
        self.rt.spawn(async move {
            let res = async {
                let content = fetch_vault_gist(&token, &gist_id).await?;
                decode_encrypted_vault(&content, &password)
            }
            .await;
            match res {
                Ok(remote_vault) => {
                    let _ = tx.send(SyncEvent::Pulled { remote_vault });
                }
                Err(e) => {
                    let _ = tx.send(SyncEvent::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    pub(super) fn spawn_push_worker(
        rt: &Runtime,
        mut push_rx: mpsc::UnboundedReceiver<PushRequest>,
        tx: mpsc::UnboundedSender<SyncEvent>,
    ) {
        rt.spawn(async move {
            while let Some(mut req) = push_rx.recv().await {
                let mut coalesced = 0usize;
                // Debounce rapid edits so only the latest snapshot is pushed sequentially.
                let deadline = tokio::time::sleep(std::time::Duration::from_millis(300));
                tokio::pin!(deadline);
                loop {
                    tokio::select! {
                        _ = &mut deadline => break,
                        next = push_rx.recv() => {
                            match next {
                                Some(newer) => {
                                    req = newer;
                                    coalesced += 1;
                                }
                                None => break,
                            }
                        }
                    }
                }

                let res =
                    push_vault_merged(&req.token, &req.gist_id, &req.vault, &req.password).await;
                for _ in 0..=coalesced {
                    match &res {
                        Ok(merged_vault) => {
                            let _ = tx.send(SyncEvent::Pushed {
                                merged_vault: merged_vault.clone(),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(SyncEvent::Error(format!("{e:#}")));
                        }
                    }
                }
                req.ctx.request_repaint();
            }
        });
    }

    fn spawn_push(
        &mut self,
        token: String,
        gist_id: String,
        password: Zeroizing<String>,
        ctx: egui::Context,
    ) {
        self.sync_in_progress += 1;
        let _ = self.push_tx.send(PushRequest {
            token,
            gist_id,
            vault: self.vault.clone(),
            password,
            ctx,
        });
    }

    fn spawn_save_sync_config(
        &self,
        cfg: SyncConfig,
        password: Zeroizing<String>,
        ctx: egui::Context,
    ) {
        let path = self.sync_path.clone();
        let tx = self.sync_tx.clone();
        self.rt.spawn(async move {
            let res =
                tokio::task::spawn_blocking(move || save_sync_config(&path, &cfg, &password)).await;
            match res {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    let _ = tx.send(SyncEvent::Error(format!(
                        "Failed to save sync config: {e:#}"
                    )));
                    ctx.request_repaint();
                }
                Err(e) => {
                    let _ = tx.send(SyncEvent::Error(format!("Sync config task failed: {e}")));
                    ctx.request_repaint();
                }
            }
        });
    }

    pub(super) fn drain_sync_events(&mut self, ctx: &egui::Context) {
        while let Ok(evt) = self.sync_rx.try_recv() {
            self.sync_in_progress = self.sync_in_progress.saturating_sub(1);
            match evt {
                SyncEvent::Created { cfg, password } => {
                    self.spawn_save_sync_config(cfg.clone(), password.clone(), ctx.clone());
                    self.sync_cfg = Some(cfg);
                    self.master_password = Some(password);
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_error = None;
                    self.settings_modal.sync_status = Some(t!("sync_status_created").to_string());
                    self.settings_modal.token_input.clear();
                    self.settings_modal.password_input.clear();
                    self.settings_modal.confirm_password_input.clear();
                }
                SyncEvent::Connected {
                    cfg,
                    password,
                    remote_vault,
                } => {
                    self.vault = merge_vaults(&self.vault, &remote_vault);
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                    if let Err(e) = self.save_vault() {
                        self.report_write_error("Failed to save vault", e);
                    }
                    self.spawn_save_sync_config(cfg.clone(), password.clone(), ctx.clone());
                    let token = cfg.github_token.clone();
                    let gist_id = cfg.gist_id.clone();
                    self.sync_cfg = Some(cfg);
                    self.master_password = Some(password.clone());
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_error = None;
                    self.settings_modal.sync_status = Some(t!("sync_status_connected").to_string());
                    self.settings_modal.token_input.clear();
                    self.settings_modal.password_input.clear();
                    self.settings_modal.confirm_password_input.clear();
                    self.spawn_push(token, gist_id, password, ctx.clone());
                }
                SyncEvent::Pulled { remote_vault } => {
                    let merged = merge_vaults(&self.vault, &remote_vault);
                    let local_changed = !vaults_equivalent(&merged, &self.vault);
                    let remote_needs_update = !vaults_equivalent(&merged, &remote_vault);
                    self.vault = merged;
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                    if local_changed && let Err(e) = self.save_vault() {
                        self.report_write_error("Failed to save vault", e);
                    }
                    if let (Some(cfg), Some(pw)) = (&mut self.sync_cfg, &self.master_password) {
                        cfg.last_sync = Some(Utc::now());
                        let cfg_clone = cfg.clone();
                        let pw_clone = pw.clone();
                        let token = cfg.github_token.clone();
                        let gist_id = cfg.gist_id.clone();
                        let password = pw.clone();
                        self.spawn_save_sync_config(cfg_clone, pw_clone, ctx.clone());
                        if remote_needs_update {
                            self.spawn_push(token, gist_id, password, ctx.clone());
                        }
                    }
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_status = Some(t!("sync_status_synced").to_string());
                }
                SyncEvent::Pushed { merged_vault } => {
                    self.vault = merge_vaults(&self.vault, &merged_vault);
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                    if let Err(e) = self.save_vault() {
                        self.report_write_error("Failed to save vault", e);
                    }
                    if let (Some(cfg), Some(pw)) = (&mut self.sync_cfg, &self.master_password) {
                        cfg.last_sync = Some(Utc::now());
                        let cfg_clone = cfg.clone();
                        let pw_clone = pw.clone();
                        self.spawn_save_sync_config(cfg_clone, pw_clone, ctx.clone());
                    }
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_status = Some(t!("sync_status_synced").to_string());
                }
                SyncEvent::Error(err) => {
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_status = None;
                    self.settings_modal.sync_error = Some(err);
                }
            }
        }
    }

    pub(super) fn handle_sync_action(&mut self, sync_action: SyncUiAction, ctx: &egui::Context) {
        match sync_action {
            SyncUiAction::CreateNew { token, password } => {
                if let Err(err) = validate_master_password(&password) {
                    self.settings_modal.sync_error = Some(err.to_string());
                } else {
                    self.spawn_create_sync(token, password, ctx.clone());
                }
            }
            SyncUiAction::ConnectExisting { token, password } => {
                self.spawn_connect_existing(token, password, ctx.clone());
            }
            SyncUiAction::SyncNow => {
                self.spawn_pull(ctx.clone());
            }
            SyncUiAction::ToggleAutoSync(enabled) => {
                if let (Some(cfg), Some(pw)) = (&mut self.sync_cfg, &self.master_password) {
                    cfg.auto_sync = enabled;
                    let cfg_clone = cfg.clone();
                    let pw_clone = pw.clone();
                    self.spawn_save_sync_config(cfg_clone, pw_clone, ctx.clone());
                }
            }
            SyncUiAction::ToggleAutoUnlock(enabled) => {
                let mut keyring_err = None;
                if !enabled {
                    self.forget_sync_password();
                } else if let Some(pw) = &self.master_password {
                    match local_vault::set_verified(&OsKeyring, SYNC_PASSWORD_ENTRY, pw.as_bytes())
                    {
                        Ok(()) => {
                            self.app_settings.auto_unlock = true;
                            self.app_settings.auto_unlock_password = None;
                        }
                        Err(e) => keyring_err = Some(e),
                    }
                }
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
                if let Some(e) = keyring_err {
                    self.report_write_error("System keyring unavailable", e);
                }
            }
            SyncUiAction::Disconnect => {
                let _ = std::fs::remove_file(&self.sync_path);
                self.sync_cfg = None;
                self.master_password = None;
                self.forget_sync_password();
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
                self.settings_modal.sync_step = SyncOnboardingStep::ChooseMode;
                self.settings_modal.sync_status = None;
                self.settings_modal.sync_error = None;
            }
            SyncUiAction::None => {}
        }
    }
}
