use crate::core::sftp::{
    FileEntry, SftpCommand, SftpEvent, SftpHandle, list_local_dir, local_chmod, local_copy,
    local_create_dir, local_delete, local_rename, spawn_sftp_session,
};
use crate::core::ssh::{
    CredentialKind, CredentialPrompt, HostKeyDecision, HostKeyPrompt, SshCommand, SshEvent,
    SshSession, spawn_ssh_session,
};
use crate::core::terminal::{TermEvent, TerminalState};
use crate::i18n::tr;
use crate::storage::gist_sync::{
    SyncConfig, create_vault_gist, decode_encrypted_vault, encode_encrypted_vault,
    fetch_vault_gist, find_existing_vault_gist, load_sync_config, merge_vaults, push_vault_merged,
    save_sync_config, vaults_equivalent,
};
use crate::storage::known_hosts::{
    HostKeyCheckResult, KnownHostEntry, load_os_known_hosts, now_unix_secs, remove_os_known_host,
};
use crate::storage::ssh_config::{find_unimported_ssh_hosts, import_ssh_config_into_vault};
use crate::storage::store::{
    AppSettings, default_settings_path, default_sync_config_path, default_vault_path,
    load_app_settings, load_plain_vault, save_app_settings, save_plain_vault,
    validate_master_password,
};
use crate::storage::{Host, HostSource, OsKind, Vault};
use crate::ui::background::paint_backdrop;
use crate::ui::connecting::{ConnectingAction, render_connecting_screen};
use crate::ui::host_grid::{HostGridAction, HostSortMode, HostViewMode, render_host_grid};
use crate::ui::host_modal::{HostModalAction, HostModalState, render_host_panel};
use crate::ui::icons::{self, IconStyle};
use crate::ui::settings_modal::{
    SettingsModalState, SyncOnboardingStep, SyncUiAction, render_settings_modal,
};
use crate::ui::sftp::{
    PaneSide, PaneStatus, PaneViewInfo, PanelState, ReuploadChoice, SftpDialog, SftpUiState,
    SftpViewAction, join_path, parent_path, render_sftp_view,
};
use crate::ui::sidebar::{NavSection, render_sidebar};
use crate::ui::terminal_view::{estimate_terminal_grid, render_terminal};
use crate::ui::theme;
use crate::ui::titlebar::{
    ActiveTab, GistSyncState, SessionTabView, TitlebarAction, render_titlebar,
};
use anyhow::Context;
use chrono::Utc;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, ResizeDirection, RichText, Stroke, ViewportCommand,
    vec2,
};
use std::path::PathBuf;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use uuid::Uuid;
use zeroize::Zeroizing;

enum SyncEvent {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabConnectionState {
    Connecting,
    Connected,
    Disconnected,
}

impl TabConnectionState {
    fn is_connected(self) -> bool {
        self == Self::Connected
    }

    fn shows_terminal(self) -> bool {
        matches!(self, Self::Connected | Self::Disconnected)
    }

    fn on_connected(&mut self) {
        *self = Self::Connected;
    }

    fn on_disconnected(&mut self) {
        *self = Self::Disconnected;
    }
}

fn open_with_os(path: &std::path::Path) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn();
}

const SFTP_LEFT_TAB_ID: Uuid = Uuid::from_u128(1);
const SFTP_RIGHT_TAB_ID: Uuid = Uuid::from_u128(2);

fn sftp_tab_id(side: PaneSide) -> Uuid {
    match side {
        PaneSide::Left => SFTP_LEFT_TAB_ID,
        PaneSide::Right => SFTP_RIGHT_TAB_ID,
    }
}

struct SftpPaneState {
    panel: PanelState,
    status: PaneStatus,
    handle: Option<SftpHandle>,
    host: Option<Host>,
    os: OsKind,
    source: HostSource,
    title: String,
    hostname: String,
    port: u16,
    show_logs: bool,
    logs: Vec<String>,
}

impl SftpPaneState {
    fn new_empty() -> Self {
        Self {
            panel: PanelState::new("/".to_string()),
            status: PaneStatus::NoHost,
            handle: None,
            host: None,
            os: OsKind::Unknown,
            source: HostSource::Manual,
            title: String::new(),
            hostname: String::new(),
            port: 22,
            show_logs: false,
            logs: Vec::new(),
        }
    }

    fn new_local() -> Self {
        let mut s = Self::new_empty();
        s.open_local();
        s
    }

    fn open_local(&mut self) {
        let mut panel = PanelState::new_local();
        let initial_path = panel.path.clone();
        match list_local_dir(std::path::Path::new(&initial_path)) {
            Ok(entries) => panel.set_entries(entries),
            Err(err) => panel.error = Some(err.to_string()),
        }
        self.panel = panel;
        self.status = PaneStatus::Local;
        self.host = None;
        self.show_logs = false;
        self.logs.clear();
    }
}

struct WatchedOpenFile {
    side: PaneSide,
    file_name: String,
    remote_path: String,
    remote_dir: String,
    local_path: PathBuf,
    last_modified: Option<std::time::SystemTime>,
    always_upload: bool,
    prompted_modified: Option<std::time::SystemTime>,
}

struct SftpTabState {
    left: SftpPaneState,
    right: SftpPaneState,
    ui_state: SftpUiState,
    watched_files: Vec<WatchedOpenFile>,
    last_watch_check: std::time::Instant,
}

impl SftpTabState {
    fn new() -> Self {
        Self {
            left: SftpPaneState::new_local(),
            right: SftpPaneState::new_empty(),
            ui_state: SftpUiState::default(),
            watched_files: Vec::new(),
            last_watch_check: std::time::Instant::now(),
        }
    }

    fn pane(&self, side: PaneSide) -> &SftpPaneState {
        match side {
            PaneSide::Left => &self.left,
            PaneSide::Right => &self.right,
        }
    }

    fn pane_mut(&mut self, side: PaneSide) -> &mut SftpPaneState {
        match side {
            PaneSide::Left => &mut self.left,
            PaneSide::Right => &mut self.right,
        }
    }
}

struct TerminalTab {
    id: Uuid,
    host_id: Uuid,
    os: OsKind,
    source: HostSource,
    title: String,
    hostname: String,
    port: u16,
    state: TabConnectionState,
    show_logs: bool,
    logs: Vec<String>,
    terminal: TerminalState,
    ssh: SshSession,
}

struct PushRequest {
    token: String,
    gist_id: String,
    vault: Vault,
    password: Zeroizing<String>,
    ctx: egui::Context,
}

pub struct RustmiusApp {
    rt: Runtime,
    vault_path: PathBuf,
    sync_path: PathBuf,
    settings_path: PathBuf,
    vault: Vault,
    ghost_hosts: Vec<Host>,
    nav: NavSection,
    active: ActiveTab,
    quick_connect: String,
    empty_host_input: String,
    tabs: Vec<TerminalTab>,
    modal: Option<HostModalState>,
    panel_open: bool,
    view_mode: HostViewMode,
    view_menu_open: bool,
    sort_mode: HostSortMode,
    sort_menu_open: bool,
    new_host_menu_open: bool,
    titlebar_menu_open: bool,
    settings_modal: SettingsModalState,
    app_settings: AppSettings,
    sync_locked: bool,
    unlock_password: String,
    unlock_show_password: bool,
    unlock_error: Option<String>,
    sync_cfg: Option<SyncConfig>,
    master_password: Option<Zeroizing<String>>,
    sync_in_progress: usize,
    sync_tx: mpsc::UnboundedSender<SyncEvent>,
    sync_rx: mpsc::UnboundedReceiver<SyncEvent>,
    push_tx: mpsc::UnboundedSender<PushRequest>,
    pending_host_keys: std::collections::VecDeque<PendingHostKey>,
    os_known_hosts_cache: Option<Vec<KnownHostEntry>>,
    pending_credentials: std::collections::VecDeque<PendingCredential>,
    sftp: SftpTabState,
}

struct PendingCredential {
    tab_id: Uuid,
    prompt: CredentialPrompt,
    input: String,
    reply: std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<Option<String>>>>>,
}

struct PendingHostKey {
    tab_id: Uuid,
    prompt: HostKeyPrompt,
    reply: std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<HostKeyDecision>>>>,
}

fn resolve_startup_paths() -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    let vault_path = default_vault_path().context("Failed to resolve vault.json path")?;
    let sync_path = default_sync_config_path().context("Failed to resolve sync.enc path")?;
    let settings_path = default_settings_path().context("Failed to resolve settings.json path")?;
    Ok((vault_path, sync_path, settings_path))
}

impl RustmiusApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> anyhow::Result<Self> {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        theme::apply_termius_theme(&cc.egui_ctx);
        let rt = Runtime::new().context("Failed to start Tokio runtime")?;
        let (vault_path, sync_path, settings_path) = resolve_startup_paths()?;
        let app_settings = load_app_settings(&settings_path);
        let mut sync_locked = sync_path.exists();
        let mut sync_cfg = None;
        let mut master_password = None;
        let mut initial_pull = false;
        if sync_locked
            && let Some(pw) = &app_settings.auto_unlock_password
            && let Ok(cfg) = load_sync_config(&sync_path, pw)
        {
            initial_pull = cfg.auto_sync;
            sync_cfg = Some(cfg);
            master_password = Some(Zeroizing::new(pw.clone()));
            sync_locked = false;
        }

        let vault = load_plain_vault(&vault_path).unwrap_or_else(|e| {
            tracing::error!("Failed to load vault.json: {e:#}");
            Vault::new()
        });
        if !vault_path.exists()
            && let Err(e) = save_plain_vault(&vault_path, &vault)
        {
            tracing::error!("Failed to initialize vault.json: {e:#}");
        }
        let ghost_hosts = find_unimported_ssh_hosts(&vault);
        let (sync_tx, sync_rx) = mpsc::unbounded_channel();
        let (push_tx, push_rx) = mpsc::unbounded_channel::<PushRequest>();
        Self::spawn_push_worker(&rt, push_rx, sync_tx.clone());

        let mut app = Self {
            rt,
            vault_path,
            sync_path,
            settings_path,
            vault,
            ghost_hosts,
            nav: NavSection::Hosts,
            active: ActiveTab::Vaults,
            quick_connect: String::new(),
            empty_host_input: String::new(),
            tabs: Vec::new(),
            modal: None,
            panel_open: false,
            view_mode: HostViewMode::Grid,
            view_menu_open: false,
            sort_mode: app_settings.host_sort_mode,
            sort_menu_open: false,
            new_host_menu_open: false,
            titlebar_menu_open: false,
            settings_modal: SettingsModalState::default(),
            app_settings,
            sync_locked,
            unlock_password: String::new(),
            unlock_show_password: false,
            unlock_error: None,
            sync_cfg,
            master_password,
            sync_in_progress: 0,
            sync_tx,
            sync_rx,
            push_tx,
            pending_host_keys: std::collections::VecDeque::new(),
            os_known_hosts_cache: None,
            pending_credentials: std::collections::VecDeque::new(),
            sftp: SftpTabState::new(),
        };
        if initial_pull {
            app.spawn_pull(cc.egui_ctx.clone());
        }
        Ok(app)
    }

    fn report_write_error(&mut self, action: &str, err: anyhow::Error) {
        let msg = format!("{action}: {err:#}");
        tracing::error!("{msg}");
        self.settings_modal.sync_error = Some(msg);
    }

    fn persist_vault(&mut self, ctx: Option<&egui::Context>) {
        if let Err(e) = save_plain_vault(&self.vault_path, &self.vault) {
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
        let s = tr(self.app_settings.language);
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(s.sync_status_creating.to_string());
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
        let s = tr(self.app_settings.language);
        let not_found_msg = s.sync_err_not_found;
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(s.sync_status_searching.to_string());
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

    fn spawn_pull(&mut self, ctx: egui::Context) {
        let (Some(cfg), Some(pw)) = (&self.sync_cfg, &self.master_password) else {
            return;
        };
        let s = tr(self.app_settings.language);
        self.settings_modal.sync_busy = true;
        self.settings_modal.sync_error = None;
        self.settings_modal.sync_status = Some(s.sync_status_syncing.to_string());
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

    fn spawn_push_worker(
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

    fn drain_sync_events(&mut self, ctx: &egui::Context) {
        let s = tr(self.app_settings.language);
        while let Ok(evt) = self.sync_rx.try_recv() {
            self.sync_in_progress = self.sync_in_progress.saturating_sub(1);
            match evt {
                SyncEvent::Created { cfg, password } => {
                    self.spawn_save_sync_config(cfg.clone(), password.clone(), ctx.clone());
                    self.sync_cfg = Some(cfg);
                    self.master_password = Some(password);
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_error = None;
                    self.settings_modal.sync_status = Some(s.sync_status_created.to_string());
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
                    if let Err(e) = save_plain_vault(&self.vault_path, &self.vault) {
                        self.report_write_error("Failed to save vault", e);
                    }
                    self.spawn_save_sync_config(cfg.clone(), password.clone(), ctx.clone());
                    let token = cfg.github_token.clone();
                    let gist_id = cfg.gist_id.clone();
                    self.sync_cfg = Some(cfg);
                    self.master_password = Some(password.clone());
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_error = None;
                    self.settings_modal.sync_status = Some(s.sync_status_connected.to_string());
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
                    if local_changed && let Err(e) = save_plain_vault(&self.vault_path, &self.vault)
                    {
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
                    self.settings_modal.sync_status = Some(s.sync_status_synced.to_string());
                }
                SyncEvent::Pushed { merged_vault } => {
                    self.vault = merge_vaults(&self.vault, &merged_vault);
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                    let _ = save_plain_vault(&self.vault_path, &self.vault);
                    if let (Some(cfg), Some(pw)) = (&mut self.sync_cfg, &self.master_password) {
                        cfg.last_sync = Some(Utc::now());
                        let cfg_clone = cfg.clone();
                        let pw_clone = pw.clone();
                        self.spawn_save_sync_config(cfg_clone, pw_clone, ctx.clone());
                    }
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_status = Some(s.sync_status_synced.to_string());
                }
                SyncEvent::Error(err) => {
                    self.settings_modal.sync_busy = false;
                    self.settings_modal.sync_status = None;
                    self.settings_modal.sync_error = Some(err);
                }
            }
        }
    }

    fn connect_host(&mut self, host: Host, ctx: &egui::Context) {
        let id = Uuid::new_v4();
        let content_size = ctx.content_rect().size();
        let avail = egui::vec2(content_size.x, (content_size.y - 40.0).max(100.0));
        let (cols, rows) = estimate_terminal_grid(ctx, self.app_settings.text_size, avail);
        let ssh = spawn_ssh_session(
            self.rt.handle(),
            host.clone(),
            cols as u32,
            rows as u32,
            self.vault.known_hosts.clone(),
            ctx.clone(),
        );
        let initial_log = format!(
            "Connecting to {}@{}:{}...",
            host.username, host.hostname, host.port
        );
        self.tabs.push(TerminalTab {
            id,
            host_id: host.id,
            os: host.os,
            source: host.source.clone(),
            title: host.label.clone(),
            hostname: host.hostname.clone(),
            port: host.port,
            state: TabConnectionState::Connecting,
            show_logs: false,
            logs: vec![initial_log],
            terminal: TerminalState::new(cols, rows),
            ssh,
        });
        self.active = ActiveTab::Session(id);
    }

    fn close_session(&mut self, id: Uuid) {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let removed = self.tabs.remove(pos);
            self.pending_host_keys.retain(|p| p.tab_id != id);
            self.pending_credentials.retain(|c| c.tab_id != id);
            if removed.state.is_connected() {
                let _ = removed.ssh.cmd_tx.send(SshCommand::Close);
            } else {
                removed.ssh.abort();
            }
            if self.active == ActiveTab::Session(id) {
                self.active = self
                    .tabs
                    .last()
                    .map(|t| ActiveTab::Session(t.id))
                    .unwrap_or(ActiveTab::Vaults);
            }
        }
    }

    fn drain_ssh_events(&mut self, ctx: &egui::Context) {
        let s = tr(self.app_settings.language);
        let mut os_updates = Vec::new();
        for tab in self.tabs.iter_mut() {
            while let Ok(evt) = tab.ssh.evt_rx.try_recv() {
                match evt {
                    SshEvent::Connected => {
                        tab.state.on_connected();
                        tab.logs.push("SSH session established.".to_string());
                    }
                    SshEvent::OsDetected(os) => {
                        tab.os = os;
                        tab.logs.push(format!("Detected OS: {os:?}"));
                        os_updates.push((tab.host_id, os));
                    }
                    SshEvent::Output(bytes) => {
                        tab.state.on_connected();
                        tab.terminal.feed_bytes(&bytes);
                        for term_evt in tab.terminal.drain_events() {
                            match term_evt {
                                TermEvent::PtyWrite(reply) => {
                                    let _ =
                                        tab.ssh.cmd_tx.send(SshCommand::Data(reply.into_bytes()));
                                }
                                TermEvent::Title(title) => {
                                    tab.title = title;
                                }
                                TermEvent::ClipboardStore(text) => {
                                    ctx.copy_text(text);
                                }
                            }
                        }
                    }
                    SshEvent::ExitStatus(code) => {
                        tab.logs.push(format!("Process exited with status {code}."));
                    }
                    SshEvent::Error(err) => {
                        tab.state.on_disconnected();
                        tab.logs.push(format!("Error: {err}"));
                        tab.terminal.feed_bytes(
                            format!("\r\n\x1b[31m[{}] {err}\x1b[0m\r\n", s.term_ssh_error)
                                .as_bytes(),
                        );
                    }
                    SshEvent::Closed => {
                        tab.state.on_disconnected();
                        tab.logs.push("Session closed.".to_string());
                        tab.terminal.feed_bytes(
                            format!("\r\n\x1b[33m[{}]\x1b[0m\r\n", s.term_session_closed)
                                .as_bytes(),
                        );
                    }
                    SshEvent::HostKeyVerification(prompt, reply) => {
                        self.pending_host_keys.push_back(PendingHostKey {
                            tab_id: tab.id,
                            prompt,
                            reply,
                        });
                    }
                    SshEvent::CredentialPrompt(prompt, reply) => {
                        self.pending_credentials.push_back(PendingCredential {
                            tab_id: tab.id,
                            prompt,
                            input: String::new(),
                            reply,
                        });
                    }
                }
            }
        }
        if !os_updates.is_empty() {
            let mut changed = false;
            for (host_id, os) in os_updates {
                if let Some(h) = self.vault.hosts.iter_mut().find(|h| h.id == host_id)
                    && h.os != os
                {
                    h.os = os;
                    h.updated_at = Utc::now();
                    changed = true;
                }
            }
            if changed {
                self.persist_vault(Some(ctx));
            }
        }
    }

    fn load_local_sftp_dir(&mut self, side: PaneSide, path: &str) {
        let pane = self.sftp.pane_mut(side);
        pane.panel.loading = false;
        match list_local_dir(std::path::Path::new(path)) {
            Ok(entries) => {
                pane.panel.path = path.to_string();
                pane.panel.set_entries(entries);
            }
            Err(err) => {
                pane.panel.error = Some(err.to_string());
            }
        }
    }

    fn connect_sftp_host(&mut self, side: PaneSide, host: Host, ctx: &egui::Context) {
        self.close_sftp_pane(side);
        let initial_log = format!(
            "Connecting SFTP to {}@{}:{}...",
            host.username, host.hostname, host.port
        );
        let handle = spawn_sftp_session(
            self.rt.handle(),
            host.clone(),
            self.vault.known_hosts.clone(),
            ctx.clone(),
        );
        let pane = self.sftp.pane_mut(side);
        pane.os = host.os;
        pane.source = host.source.clone();
        pane.title = host.label.clone();
        pane.hostname = host.hostname.clone();
        pane.port = host.port;
        pane.show_logs = false;
        pane.logs = vec![initial_log];
        pane.panel = PanelState::new("/".to_string());
        pane.status = PaneStatus::Connecting;
        pane.host = Some(host);
        pane.handle = Some(handle);
    }

    fn close_sftp_pane(&mut self, side: PaneSide) {
        let tab_id = sftp_tab_id(side);
        self.pending_host_keys.retain(|p| p.tab_id != tab_id);
        self.pending_credentials.retain(|c| c.tab_id != tab_id);
        let pane = self.sftp.pane_mut(side);
        if let Some(handle) = pane.handle.take() {
            if pane.status == PaneStatus::Connected {
                let _ = handle.cmd_tx.send(SftpCommand::Close);
            } else {
                handle.abort();
            }
        }
        pane.status = PaneStatus::NoHost;
        pane.panel = PanelState::new("/".to_string());
        pane.show_logs = false;
        pane.logs.clear();
    }

    fn drain_sftp_pane_events(&mut self, side: PaneSide, ctx: &egui::Context) {
        let tab_id = sftp_tab_id(side);
        let mut os_update: Option<(Uuid, OsKind)> = None;
        let mut clear_handle = false;
        let mut refresh_other_local = false;
        let mut relays: Vec<(PathBuf, String, bool)> = Vec::new();
        let mut open_files: Vec<PathBuf> = Vec::new();
        let mut transfer_updates: Vec<crate::ui::sftp::SftpTransfer> = Vec::new();
        let mut transfer_done: Vec<u64> = Vec::new();

        {
            let pane = self.sftp.pane_mut(side);
            if let Some(handle) = &mut pane.handle {
                while let Ok(evt) = handle.evt_rx.try_recv() {
                    match evt {
                        SftpEvent::Ssh(ssh_evt) => match ssh_evt {
                            SshEvent::Connected => {
                                pane.status = PaneStatus::Connected;
                                pane.logs.push("SFTP session established.".to_string());
                            }
                            SshEvent::OsDetected(os) => {
                                pane.os = os;
                                pane.logs.push(format!("Detected OS: {os:?}"));
                                if let Some(host) = &pane.host {
                                    os_update = Some((host.id, os));
                                }
                            }
                            SshEvent::Error(err) => {
                                pane.logs.push(format!("Error: {err}"));
                                pane.status = PaneStatus::Error(err);
                            }
                            SshEvent::Closed => {
                                pane.logs.push("SFTP session closed.".to_string());
                                if !matches!(pane.status, PaneStatus::Error(_)) {
                                    pane.status = PaneStatus::NoHost;
                                }
                                clear_handle = true;
                            }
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
                                    reply,
                                });
                            }
                            SshEvent::Output(_) | SshEvent::ExitStatus(_) => {}
                        },
                        SftpEvent::Log(msg) => {
                            pane.logs.push(msg);
                        }
                        SftpEvent::Home(home) => {
                            let show_hidden = pane.panel.show_hidden;
                            pane.panel = PanelState::new(home);
                            pane.panel.show_hidden = show_hidden;
                            pane.panel.loading = true;
                        }
                        SftpEvent::Listing { path, entries } => {
                            if path == pane.panel.path {
                                pane.panel.set_entries(entries);
                            }
                        }
                        SftpEvent::ListError { path, err } => {
                            if path == pane.panel.path {
                                pane.panel.loading = false;
                                pane.panel.error = Some(err);
                            }
                        }
                        SftpEvent::LocalRefreshNeeded => {
                            refresh_other_local = true;
                        }
                        SftpEvent::RelayReady {
                            temp_path,
                            target_name,
                            is_dir,
                        } => {
                            relays.push((temp_path, target_name, is_dir));
                        }
                        SftpEvent::OpenLocalFile(path) => {
                            open_files.push(path);
                        }
                        SftpEvent::TransferProgress {
                            id,
                            file_name,
                            transferred,
                            total,
                            is_upload,
                        } => {
                            transfer_updates.push(crate::ui::sftp::SftpTransfer {
                                id,
                                file_name,
                                transferred,
                                total,
                                is_upload,
                            });
                        }
                        SftpEvent::TransferDone(id) => {
                            transfer_done.push(id);
                        }
                        SftpEvent::OpError(err) => {
                            pane.panel.error = Some(err);
                        }
                    }
                }
            }
            if clear_handle {
                pane.handle = None;
            }
        }

        for upd in transfer_updates {
            if let Some(t) = self
                .sftp
                .ui_state
                .transfers
                .iter_mut()
                .find(|t| t.id == upd.id)
            {
                t.transferred = upd.transferred;
                t.total = upd.total;
            } else {
                self.sftp.ui_state.transfers.push(upd);
            }
        }
        for id in transfer_done {
            self.sftp.ui_state.transfers.retain(|t| t.id != id);
        }

        for path in open_files {
            if let Some(w) = self
                .sftp
                .watched_files
                .iter_mut()
                .find(|w| w.local_path == path)
            {
                w.last_modified = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                w.prompted_modified = None;
            }
            open_with_os(&path);
        }

        let other = side.opposite();
        if refresh_other_local && self.sftp.pane(other).status == PaneStatus::Local {
            let p = self.sftp.pane(other).panel.path.clone();
            self.load_local_sftp_dir(other, &p);
        }

        for (temp_path, target_name, is_dir) in relays {
            let other_pane = self.sftp.pane(other);
            if let Some(handle) = &other_pane.handle {
                let remote_dir = other_pane.panel.path.clone();
                let remote_path = join_path(&remote_dir, &target_name);
                let _ = handle.cmd_tx.send(SftpCommand::Upload {
                    local_path: temp_path,
                    remote_path,
                    is_dir,
                    refresh_dir: remote_dir,
                    cleanup_local: true,
                });
            } else {
                let _ = local_delete(&temp_path, is_dir);
            }
        }

        if let Some((host_id, os)) = os_update
            && let Some(h) = self.vault.hosts.iter_mut().find(|h| h.id == host_id)
            && h.os != os
        {
            h.os = os;
            h.updated_at = Utc::now();
            self.persist_vault(Some(ctx));
        }
    }

    fn drain_sftp_events(&mut self, ctx: &egui::Context) {
        self.drain_sftp_pane_events(PaneSide::Left, ctx);
        self.drain_sftp_pane_events(PaneSide::Right, ctx);
        self.poll_watched_open_files();
    }

    fn poll_watched_open_files(&mut self) {
        if self.sftp.watched_files.is_empty()
            || self.sftp.last_watch_check.elapsed() < std::time::Duration::from_millis(800)
        {
            return;
        }
        self.sftp.last_watch_check = std::time::Instant::now();
        let mut auto_uploads: Vec<(PaneSide, PathBuf, String, String)> = Vec::new();
        let mut prompt_target: Option<(String, PathBuf)> = None;

        for w in &mut self.sftp.watched_files {
            let Ok(meta) = std::fs::metadata(&w.local_path) else {
                continue;
            };
            let Ok(mtime) = meta.modified() else {
                continue;
            };
            if w.last_modified.is_some_and(|prev| mtime > prev) {
                if w.always_upload {
                    w.last_modified = Some(mtime);
                    w.prompted_modified = None;
                    auto_uploads.push((
                        w.side,
                        w.local_path.clone(),
                        w.remote_path.clone(),
                        w.remote_dir.clone(),
                    ));
                } else if w.prompted_modified != Some(mtime) && self.sftp.ui_state.dialog.is_none()
                {
                    w.prompted_modified = Some(mtime);
                    prompt_target = Some((w.file_name.clone(), w.local_path.clone()));
                }
            }
        }

        for (side, local_path, remote_path, refresh_dir) in auto_uploads {
            if let Some(handle) = &self.sftp.pane(side).handle {
                let _ = handle.cmd_tx.send(SftpCommand::Upload {
                    local_path,
                    remote_path,
                    is_dir: false,
                    refresh_dir,
                    cleanup_local: false,
                });
            }
        }

        if let Some((file_name, local_path)) = prompt_target {
            self.sftp.ui_state.dialog = Some(SftpDialog::ReuploadConfirm {
                file_name,
                local_path,
            });
        }
    }

    fn copy_between_sftp_panes(&mut self, from: PaneSide, entry: FileEntry, target_name: String) {
        let to = from.opposite();
        let from_status = self.sftp.pane(from).status.clone();
        let to_status = self.sftp.pane(to).status.clone();
        let from_dir = self.sftp.pane(from).panel.path.clone();
        let to_dir = self.sftp.pane(to).panel.path.clone();

        match (from_status, to_status) {
            (PaneStatus::Local, PaneStatus::Local) => {
                let src = std::path::Path::new(&from_dir).join(&entry.name);
                let dst = std::path::Path::new(&to_dir).join(&target_name);
                if let Err(e) = local_copy(&src, &dst, entry.is_dir) {
                    self.sftp.pane_mut(to).panel.error = Some(e.to_string());
                } else {
                    self.load_local_sftp_dir(to, &to_dir);
                }
            }
            (PaneStatus::Local, PaneStatus::Connected) => {
                if let Some(handle) = &self.sftp.pane(to).handle {
                    let local_path = std::path::Path::new(&from_dir).join(&entry.name);
                    let remote_path = join_path(&to_dir, &target_name);
                    let _ = handle.cmd_tx.send(SftpCommand::Upload {
                        local_path,
                        remote_path,
                        is_dir: entry.is_dir,
                        refresh_dir: to_dir,
                        cleanup_local: false,
                    });
                }
            }
            (PaneStatus::Connected, PaneStatus::Local) => {
                if let Some(handle) = &self.sftp.pane(from).handle {
                    let remote_path = join_path(&from_dir, &entry.name);
                    let local_path = std::path::Path::new(&to_dir).join(&target_name);
                    let _ = handle.cmd_tx.send(SftpCommand::Download {
                        remote_path,
                        local_path,
                        is_dir: entry.is_dir,
                    });
                }
            }
            (PaneStatus::Connected, PaneStatus::Connected) => {
                if let Some(handle) = &self.sftp.pane(from).handle {
                    let remote_path = join_path(&from_dir, &entry.name);
                    let temp_path =
                        std::env::temp_dir().join(format!("rustmius_relay_{}", Uuid::new_v4()));
                    let _ = handle.cmd_tx.send(SftpCommand::DownloadForRelay {
                        remote_path,
                        temp_path,
                        is_dir: entry.is_dir,
                        target_name,
                    });
                }
            }
            _ => {}
        }
    }

    fn handle_host_action(&mut self, action: HostGridAction, ctx: &egui::Context) {
        match action {
            HostGridAction::Connect(host) => self.connect_host(host, ctx),
            HostGridAction::QuickConnect(cmd) => {
                if let Some(host) = parse_quick_connect(&cmd) {
                    self.quick_connect.clear();
                    self.connect_host(host, ctx);
                }
            }
            HostGridAction::NewHost => {
                self.modal = Some(HostModalState::new_empty());
                self.panel_open = true;
            }
            HostGridAction::NewHostWithAddress(addr) => {
                let mut m = HostModalState::new_empty();
                m.hostname = addr.clone();
                m.label = addr;
                self.modal = Some(m);
                self.panel_open = true;
            }
            HostGridAction::EditHost(host) => {
                self.modal = Some(HostModalState::from_host(&host));
                self.panel_open = true;
            }
            HostGridAction::DeleteHost(id) => {
                self.vault.hosts.retain(|h| h.id != id);
                self.vault.deleted_hosts.insert(id, Utc::now());
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
            }
            HostGridAction::ReorderHost { host_id, new_index } => {
                match self.sort_mode {
                    HostSortMode::Custom => {}
                    HostSortMode::Az => {
                        self.vault
                            .hosts
                            .sort_by_key(|h| h.label.to_ascii_lowercase());
                    }
                    HostSortMode::Za => {
                        self.vault
                            .hosts
                            .sort_by_key(|h| std::cmp::Reverse(h.label.to_ascii_lowercase()));
                    }
                    HostSortMode::NewestFirst => {
                        self.vault
                            .hosts
                            .sort_by_key(|h| std::cmp::Reverse(h.updated_at));
                    }
                    HostSortMode::OldestFirst => {
                        self.vault.hosts.sort_by_key(|h| h.updated_at);
                    }
                }
                if let Some(old_index) = self.vault.hosts.iter().position(|h| h.id == host_id) {
                    let host = self.vault.hosts.remove(old_index);
                    let target = new_index.min(self.vault.hosts.len());
                    self.vault.hosts.insert(target, host);
                    self.sort_mode = HostSortMode::Custom;
                    self.app_settings.host_sort_mode = HostSortMode::Custom;
                    if let Err(err) = crate::storage::store::save_app_settings(
                        &self.settings_path,
                        &self.app_settings,
                    ) {
                        tracing::error!(error = %err, "Failed to persist app settings");
                    }
                    self.persist_vault(Some(ctx));
                }
            }
            HostGridAction::ImportSshConfig => {
                if import_ssh_config_into_vault(&mut self.vault) > 0 {
                    self.persist_vault(Some(ctx));
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                }
            }
            HostGridAction::ImportGhost(host) => {
                self.vault.hosts.push(host);
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
            }
            HostGridAction::None => {}
        }
    }
}

fn parse_quick_connect(input: &str) -> Option<Host> {
    let parts: Vec<&str> = input.split_whitespace().collect();
    let mut target = None;
    let mut port: u16 = 22;
    let mut identity: Option<String> = None;
    let mut login_user: Option<String> = None;
    let mut i = 0;

    while i < parts.len() {
        let tok = parts[i];
        if tok == "ssh" {
            i += 1;
            continue;
        }
        let take_arg = |flag: &str, idx: &mut usize| -> Option<String> {
            if tok == flag && *idx + 1 < parts.len() {
                let val = parts[*idx + 1].to_string();
                *idx += 2;
                Some(val)
            } else if let Some(rest) = tok.strip_prefix(flag)
                && !rest.is_empty()
            {
                *idx += 1;
                Some(rest.to_string())
            } else {
                None
            }
        };

        if let Some(val) = take_arg("-p", &mut i) {
            if let Ok(p) = val.parse::<u16>()
                && p >= 1
            {
                port = p;
            }
            continue;
        }
        if let Some(val) = take_arg("-i", &mut i) {
            identity = Some(val);
            continue;
        }
        if let Some(val) = take_arg("-l", &mut i) {
            login_user = Some(val);
            continue;
        }
        if matches!(
            tok,
            "-J" | "-o"
                | "-F"
                | "-W"
                | "-L"
                | "-R"
                | "-D"
                | "-b"
                | "-c"
                | "-E"
                | "-I"
                | "-m"
                | "-O"
                | "-Q"
                | "-S"
                | "-w"
        ) {
            i += if i + 1 < parts.len() { 2 } else { 1 };
            continue;
        }
        if !tok.starts_with('-') && target.is_none() {
            target = Some(tok);
        }
        i += 1;
    }

    let target = target?;
    let (user, hostname) = match target.split_once('@') {
        Some((u, h)) => (u.to_string(), h.to_string()),
        None => (
            login_user.unwrap_or_else(|| std::env::var("USER").unwrap_or_else(|_| "root".into())),
            target.to_string(),
        ),
    };
    let mut host = Host::new(hostname.clone(), hostname, user);
    host.port = port;
    if let Some(path) = identity {
        host.auth = crate::storage::AuthMethod::PrivateKey { path };
    }
    Some(host)
}

/// Edge-resize support for the frameless window.
fn handle_window_resize(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let rect = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    const M: f32 = 5.0;
    let (l, r) = (pos.x <= rect.left() + M, pos.x >= rect.right() - M);
    let (t, b) = (pos.y <= rect.top() + M, pos.y >= rect.bottom() - M);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeNorth)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((d, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

fn placeholder(ui: &mut egui::Ui, text: &str) {
    let rect = ui.max_rect();
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::medium(14.0),
        theme::TEXT_MUTED,
    );
}

impl RustmiusApp {
    fn render_host_key_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_host_keys.pop_front() else {
            return;
        };
        let s = tr(self.app_settings.language);
        let mut decision: Option<HostKeyDecision> = None;
        let is_changed = matches!(pending.prompt.status, HostKeyCheckResult::Changed { .. });

        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("host_key_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let _ = ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(95));
            });

        let modal_w = (screen.width() - 64.0).min(520.0);
        let modal_h = if is_changed { 386.0 } else { 276.0 };
        let modal_rect = egui::Rect::from_center_size(screen.center(), vec2(modal_w, modal_h));

        egui::Area::new(egui::Id::unique("host_key_modal"))
            .order(egui::Order::Foreground)
            .fixed_pos(modal_rect.min)
            .show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(modal_w, modal_h), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(
                    rect.translate(vec2(0.0, 6.0)),
                    CornerRadius::same(12),
                    Color32::from_black_alpha(45),
                );
                painter.rect_filled(
                    rect,
                    CornerRadius::same(12),
                    Color32::from_rgb(0xE8, 0xED, 0xEF),
                );
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, theme::shade(24)),
                    egui::StrokeKind::Inside,
                );

                // Header bar
                let header_h = 48.0;
                let header = egui::Rect::from_min_size(rect.min, vec2(modal_w, header_h));
                painter.hline(
                    header.x_range(),
                    header.bottom(),
                    Stroke::new(1.0, theme::SEPARATOR),
                );
                let header_icon_color = if is_changed {
                    theme::DANGER
                } else {
                    theme::ACCENT_BLUE
                };
                icons::paint(
                    painter,
                    egui::pos2(header.left() + 24.0, header.center().y),
                    icons::regular::VAULT,
                    17.0,
                    header_icon_color,
                    IconStyle::Regular,
                );
                let title = if is_changed {
                    s.kh_modal_changed_title
                } else {
                    s.kh_modal_unknown_title
                };
                painter.text(
                    egui::pos2(header.left() + 42.0, header.center().y),
                    Align2::LEFT_CENTER,
                    title,
                    theme::semibold(14.5),
                    theme::TEXT_PRIMARY,
                );

                let close_r = egui::Rect::from_center_size(
                    egui::pos2(header.right() - 24.0, header.center().y),
                    vec2(28.0, 28.0),
                );
                let close_resp = ui
                    .interact(
                        close_r,
                        ui.scope_id().with("kh_modal_close"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if close_resp.hovered() {
                    painter.rect_filled(close_r, CornerRadius::same(6), theme::shade(16));
                }
                icons::paint(
                    painter,
                    close_r.center(),
                    icons::regular::X,
                    14.0,
                    theme::TEXT_MUTED,
                    IconStyle::Regular,
                );
                if close_resp.clicked() {
                    decision = Some(HostKeyDecision::Cancel);
                }

                // Footer bar separator
                let footer_h = 64.0;
                let footer_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), rect.bottom() - footer_h),
                    rect.max,
                );
                painter.hline(
                    footer_rect.x_range(),
                    footer_rect.top(),
                    Stroke::new(1.0, theme::SEPARATOR),
                );

                // Body
                let body_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 20.0, header.bottom() + 16.0),
                    egui::pos2(rect.right() - 20.0, footer_rect.top() - 12.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(body_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );

                if let HostKeyCheckResult::Changed {
                    old_fingerprint,
                    old_algorithm,
                } = &pending.prompt.status
                {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xFC, 0xE8, 0xE8))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(0xF5, 0xA3, 0xA3)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(&mut child, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(s.kh_modal_changed_banner)
                                    .font(theme::semibold(13.0))
                                    .color(Color32::from_rgb(0xB9, 0x1C, 0x1C)),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(s.kh_modal_changed_desc)
                                    .font(theme::regular(12.0))
                                    .color(Color32::from_rgb(0x7F, 0x1D, 0x1D)),
                            );
                        });
                    child.add_space(12.0);

                    egui::Frame::NONE
                        .fill(theme::light(110))
                        .stroke(Stroke::new(1.0, theme::shade(14)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(14))
                        .show(&mut child, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}:", s.kh_host_label))
                                        .font(theme::medium(12.0))
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}:{}",
                                        pending.prompt.host, pending.prompt.port
                                    ))
                                    .font(theme::semibold(13.0))
                                    .color(theme::TEXT_PRIMARY),
                                );
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("{} ({old_algorithm})", s.kh_old_key_label))
                                    .font(theme::medium(11.5))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.label(
                                RichText::new(old_fingerprint)
                                    .monospace()
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} ({})",
                                    s.kh_new_key_label, pending.prompt.algorithm
                                ))
                                .font(theme::medium(11.5))
                                .color(Color32::from_rgb(0xB9, 0x1C, 0x1C)),
                            );
                            ui.label(
                                RichText::new(&pending.prompt.fingerprint_sha256)
                                    .monospace()
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });
                } else {
                    child.label(
                        RichText::new(s.kh_modal_unknown_desc)
                            .font(theme::regular(12.5))
                            .color(theme::TEXT_MUTED),
                    );
                    child.add_space(12.0);

                    egui::Frame::NONE
                        .fill(theme::light(110))
                        .stroke(Stroke::new(1.0, theme::shade(14)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::same(14))
                        .show(&mut child, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}:", s.kh_host_label))
                                        .font(theme::medium(12.0))
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}:{}",
                                        pending.prompt.host, pending.prompt.port
                                    ))
                                    .font(theme::semibold(13.0))
                                    .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(4.0);
                                egui::Frame::NONE
                                    .fill(theme::shade(12))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&pending.prompt.algorithm)
                                                .font(theme::medium(11.0))
                                                .color(theme::TEXT_MUTED),
                                        );
                                    });
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(s.kh_fingerprint_label)
                                    .font(theme::medium(11.5))
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(&pending.prompt.fingerprint_sha256)
                                    .monospace()
                                    .size(12.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });
                }

                // Footer action buttons (centered vertically inside dedicated footer bar)
                let footer_inner = egui::Rect::from_min_max(
                    egui::pos2(footer_rect.left() + 20.0, footer_rect.top() + 14.0),
                    egui::pos2(footer_rect.right() - 20.0, footer_rect.bottom() - 14.0),
                );
                let mut footer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer_inner)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                footer_ui.spacing_mut().button_padding = vec2(14.0, 0.0);
                footer_ui.spacing_mut().item_spacing.x = 8.0;

                let secondary_btn = |ui: &mut egui::Ui, label: &str| {
                    ui.add(
                        egui::Button::new(
                            RichText::new(label)
                                .font(theme::semibold(13.0))
                                .color(theme::TEXT_PRIMARY),
                        )
                        .fill(theme::shade(18))
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(7))
                        .min_size(vec2(0.0, 36.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                };

                // Cancel on the left
                let cancel_label = if is_changed {
                    s.kh_btn_cancel_conn
                } else {
                    s.kh_btn_cancel
                };
                if secondary_btn(&mut footer_ui, cancel_label).clicked() {
                    decision = Some(HostKeyDecision::Cancel);
                }

                // Primary + Allow once on the right
                footer_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = vec2(14.0, 0.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if is_changed {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(s.kh_btn_replace)
                                        .font(theme::semibold(13.0))
                                        .color(Color32::WHITE),
                                )
                                .fill(theme::DANGER)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7))
                                .min_size(vec2(0.0, 36.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            decision = Some(HostKeyDecision::TrustAndSave);
                        }
                        if secondary_btn(ui, s.kh_btn_once).clicked() {
                            decision = Some(HostKeyDecision::AllowOnce);
                        }
                    } else {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(s.kh_btn_add)
                                        .font(theme::semibold(13.0))
                                        .color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7))
                                .min_size(vec2(0.0, 36.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            decision = Some(HostKeyDecision::TrustAndSave);
                        }
                        if secondary_btn(ui, s.kh_btn_once).clicked() {
                            decision = Some(HostKeyDecision::AllowOnce);
                        }
                    }
                });
            });

        if let Some(dec) = decision {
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

    fn render_credential_modal(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.pending_credentials.pop_front() else {
            return;
        };
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("credential_prompt_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let _ = ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(95));
            });

        let mut outcome: Option<Option<String>> = None;
        egui::Window::new("credential_prompt_modal")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(400.0, 0.0))
            .order(egui::Order::Foreground)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xE8, 0xED, 0xEF))
                    .stroke(Stroke::new(1.0, theme::SEPARATOR))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                let title = match &pending.prompt.kind {
                    CredentialKind::Password => "SSH Password Required",
                    CredentialKind::KeyPassphrase { .. } => "Private Key Passphrase",
                };
                ui.label(
                    RichText::new(title)
                        .font(theme::semibold(15.0))
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                let subtitle = match &pending.prompt.kind {
                    CredentialKind::Password => {
                        format!("{}@{}", pending.prompt.username, pending.prompt.host)
                    }
                    CredentialKind::KeyPassphrase { key_path } => {
                        format!(
                            "{}@{} ({key_path})",
                            pending.prompt.username, pending.prompt.host
                        )
                    }
                };
                ui.label(
                    RichText::new(subtitle)
                        .font(egui::FontId::proportional(12.5))
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(12.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut pending.input)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    outcome = Some(Some(pending.input.clone()));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        outcome = Some(None);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Connect").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        outcome = Some(Some(pending.input.clone()));
                    }
                });
            });

        if let Some(res) = outcome {
            if let Ok(mut guard) = pending.reply.lock()
                && let Some(tx) = guard.take()
            {
                let _ = tx.send(res);
            }
        } else {
            self.pending_credentials.push_front(pending);
        }
    }

    fn render_known_hosts_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let s = tr(self.app_settings.language);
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

        let mut to_remove: Option<(String, u16)> = None;

        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(24, 20))
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(s.nav_known_hosts)
                            .font(theme::semibold(18.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    egui::Frame::NONE
                        .fill(theme::shade(14))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(combined.len().to_string())
                                    .font(theme::semibold(11.5))
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(s.kh_subtitle)
                        .font(theme::regular(12.5))
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(16.0);

                if combined.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(
                            RichText::new(icons::regular::GLOBE)
                                .font(icons::font(36.0, IconStyle::Regular))
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(s.kh_empty)
                                .font(theme::medium(13.5))
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    return;
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (entry, in_vault) in &combined {
                            egui::Frame::NONE
                                .fill(theme::light(115))
                                .stroke(Stroke::new(1.0, theme::shade(16)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(16, 12))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        // Left icon badge
                                        let (icon_rect, _) = ui.allocate_exact_size(
                                            vec2(36.0, 36.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            icon_rect,
                                            CornerRadius::same(8),
                                            theme::shade(10),
                                        );
                                        icons::paint(
                                            ui.painter(),
                                            icon_rect.center(),
                                            if *in_vault {
                                                icons::regular::VAULT
                                            } else {
                                                icons::regular::GLOBE
                                            },
                                            18.0,
                                            if *in_vault {
                                                theme::ACCENT_BLUE
                                            } else {
                                                theme::ICON_DARK
                                            },
                                            IconStyle::Regular,
                                        );

                                        ui.add_space(8.0);

                                        // Host info
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                let host_label = if entry.port == 22 {
                                                    entry.host.clone()
                                                } else {
                                                    format!("{}:{}", entry.host, entry.port)
                                                };
                                                ui.label(
                                                    RichText::new(host_label)
                                                        .font(theme::semibold(13.5))
                                                        .color(theme::TEXT_PRIMARY),
                                                );
                                                ui.add_space(4.0);
                                                egui::Frame::NONE
                                                    .fill(theme::shade(12))
                                                    .corner_radius(CornerRadius::same(4))
                                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(&entry.algorithm)
                                                                .font(theme::medium(10.5))
                                                                .color(theme::TEXT_MUTED),
                                                        );
                                                    });
                                                let (src_text, src_bg, src_fg) = if *in_vault {
                                                    (
                                                        s.kh_source_vault_os,
                                                        Color32::from_rgba_unmultiplied(
                                                            0x24, 0x96, 0xEE, 28,
                                                        ),
                                                        theme::ACCENT_BLUE,
                                                    )
                                                } else {
                                                    (
                                                        s.kh_source_os,
                                                        theme::shade(10),
                                                        theme::TEXT_MUTED,
                                                    )
                                                };
                                                egui::Frame::NONE
                                                    .fill(src_bg)
                                                    .corner_radius(CornerRadius::same(4))
                                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(src_text)
                                                                .font(theme::medium(10.5))
                                                                .color(src_fg),
                                                        );
                                                    });
                                            });
                                            ui.add_space(3.0);
                                            ui.label(
                                                RichText::new(&entry.fingerprint_sha256)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });

                                        // Right delete button
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let del_btn = ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(s.kh_delete)
                                                                .font(theme::medium(12.0))
                                                                .color(theme::DANGER),
                                                        )
                                                        .fill(Color32::from_rgba_unmultiplied(
                                                            0xEF, 0x44, 0x44, 18,
                                                        ))
                                                        .stroke(Stroke::new(
                                                            1.0,
                                                            Color32::from_rgba_unmultiplied(
                                                                0xEF, 0x44, 0x44, 55,
                                                            ),
                                                        ))
                                                        .corner_radius(CornerRadius::same(6))
                                                        .min_size(vec2(0.0, 28.0)),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                if del_btn.clicked() {
                                                    to_remove =
                                                        Some((entry.host.clone(), entry.port));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                    });
            });

        if let Some((h, p)) = to_remove {
            self.vault
                .known_hosts
                .retain(|e| !(e.host.eq_ignore_ascii_case(&h) && e.port == p));
            let _ = remove_os_known_host(&h, p);
            self.os_known_hosts_cache = None;
            self.persist_vault(Some(ctx));
        }
    }
}

impl eframe::App for RustmiusApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG_BASE.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        self.drain_ssh_events(ctx);
        self.drain_sftp_events(ctx);
        self.drain_sync_events(ctx);
        paint_backdrop(ctx, ctx.content_rect());

        // ---- Title bar
        let sessions: Vec<(Uuid, OsKind, String)> = self
            .tabs
            .iter()
            .map(|t| (t.id, t.os, t.title.clone()))
            .collect();
        let mut tb_action = TitlebarAction::None;
        egui::Panel::top("titlebar")
            .exact_size(theme::TITLEBAR_H)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let views: Vec<SessionTabView> = sessions
                    .iter()
                    .map(|(id, os, t)| SessionTabView {
                        id: *id,
                        os: *os,
                        title: t,
                    })
                    .collect();
                let gist_sync = if self.sync_in_progress > 0 {
                    GistSyncState::Syncing
                } else if self.sync_cfg.is_some() {
                    GistSyncState::Synced
                } else {
                    GistSyncState::Disabled
                };
                tb_action = render_titlebar(
                    ui,
                    self.active,
                    &views,
                    &mut self.titlebar_menu_open,
                    self.app_settings.language,
                    gist_sync,
                );
            });

        let s = tr(self.app_settings.language);
        if self.sync_locked {
            self.titlebar_menu_open = false;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let area = ui.max_rect();
                    let card_w = 380.0;
                    let card_h = if self.unlock_error.is_some() {
                        255.0
                    } else {
                        230.0
                    };
                    let card_rect =
                        egui::Rect::from_center_size(area.center(), vec2(card_w, card_h));
                    let painter = ui.painter_at(area);

                    painter.rect_filled(
                        card_rect.translate(vec2(0.0, 6.0)),
                        CornerRadius::same(12),
                        Color32::from_black_alpha(30),
                    );
                    painter.rect_filled(
                        card_rect,
                        CornerRadius::same(12),
                        Color32::from_rgba_unmultiplied(0xF4, 0xF7, 0xF8, 235),
                    );
                    painter.rect_stroke(
                        card_rect,
                        CornerRadius::same(12),
                        Stroke::new(1.0_f32, theme::shade(22)),
                        egui::StrokeKind::Inside,
                    );

                    let mut card_ui =
                        ui.new_child(egui::UiBuilder::new().max_rect(card_rect.shrink(28.0)));
                    card_ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(s.unlock_title)
                                .font(theme::semibold(17.0))
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(s.unlock_desc)
                                .font(theme::regular(12.5))
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(18.0);

                        let field_w = ui.available_width();
                        let (field_rect, _) =
                            ui.allocate_exact_size(vec2(field_w, 36.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            field_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 220),
                        );
                        let edit_rect = egui::Rect::from_min_max(
                            egui::pos2(field_rect.left() + 12.0, field_rect.top()),
                            egui::pos2(field_rect.right() - 34.0, field_rect.bottom()),
                        );
                        let pw_font = theme::regular(13.0);
                        let pw_row_h = ui.fonts_mut(|f| f.row_height(&pw_font));
                        let pw_vpad = ((edit_rect.height() - pw_row_h) * 0.5).max(0.0) as i8;
                        let pw_resp = ui.put(
                            edit_rect,
                            egui::TextEdit::singleline(&mut self.unlock_password)
                                .id_salt("unlock_pw_input")
                                .password(!self.unlock_show_password)
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::symmetric(0, pw_vpad))
                                .font(pw_font.clone())
                                .text_color(theme::TEXT_PRIMARY)
                                .hint_text(
                                    RichText::new(s.panel_password)
                                        .color(theme::TEXT_PLACEHOLDER)
                                        .font(pw_font),
                                )
                                .desired_width(edit_rect.width()),
                        );
                        let init_id = pw_resp.id.with("unlock_initial_focus");
                        let did_focus = ui.data_mut(|d| {
                            let already = d.get_temp::<bool>(init_id).unwrap_or(false);
                            if !already {
                                d.insert_temp(init_id, true);
                            }
                            already
                        });
                        if !did_focus {
                            pw_resp.request_focus();
                        }
                        let eye_r = egui::Rect::from_center_size(
                            egui::pos2(field_rect.right() - 18.0, field_rect.center().y),
                            vec2(26.0, 26.0),
                        );
                        let eye_resp = ui
                            .interact(
                                eye_r,
                                ui.scope_id().with("unlock_pw_eye"),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if eye_resp.hovered() {
                            ui.painter().rect_filled(
                                eye_r,
                                CornerRadius::same(6),
                                theme::shade(12),
                            );
                        }
                        let eye_glyph = if self.unlock_show_password {
                            crate::ui::icons::regular::EYE_SLASH
                        } else {
                            crate::ui::icons::regular::EYE
                        };
                        crate::ui::icons::paint(
                            ui.painter(),
                            eye_r.center(),
                            eye_glyph,
                            14.5,
                            theme::TEXT_MUTED,
                            crate::ui::icons::IconStyle::Regular,
                        );
                        if eye_resp.clicked() {
                            self.unlock_show_password = !self.unlock_show_password;
                        }
                        let ring = if pw_resp.has_focus() {
                            Stroke::new(1.5_f32, theme::FOCUS_RING)
                        } else {
                            Stroke::new(1.0_f32, theme::shade(24))
                        };
                        ui.painter().rect_stroke(
                            field_rect,
                            CornerRadius::same(8),
                            ring,
                            egui::StrokeKind::Inside,
                        );

                        if let Some(err) = &self.unlock_error {
                            ui.add_space(8.0);
                            ui.label(RichText::new(err).color(theme::DANGER).size(12.5));
                        }

                        ui.add_space(16.0);
                        let btn = egui::Button::new(
                            RichText::new(s.unlock_btn)
                                .color(Color32::WHITE)
                                .font(theme::semibold(13.0)),
                        )
                        .fill(theme::ACCENT_BLUE)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(field_w, 38.0));
                        let submitted = ui
                            .add(btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                            || (pw_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        if submitted {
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
                    });
                });
            handle_window_resize(ctx);
            return;
        }
        match tb_action {
            TitlebarAction::Select(ActiveTab::Settings) => self.settings_modal.open = true,
            TitlebarAction::Select(tab) => self.active = tab,
            TitlebarAction::CloseSession(id) => self.close_session(id),
            TitlebarAction::None => {}
        }

        // ---- Sidebar (Vaults view only)
        if self.active == ActiveTab::Vaults {
            egui::Panel::left("sidebar")
                .exact_size(theme::SIDEBAR_W)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    render_sidebar(ui, &mut self.nav, self.app_settings.language)
                });
        }

        // ---- Host editor right panel (smooth slide-in/out)
        let anim_t =
            ctx.animate_bool_with_time(egui::Id::unique("host_panel_anim"), self.panel_open, 0.18);
        if anim_t > 0.0 && self.active == ActiveTab::Vaults {
            if let Some(m) = &mut self.modal {
                let mut panel_action = HostModalAction::None;
                let width = (324.0 * anim_t).max(1.0);
                egui::Panel::right("host_editor_panel")
                    .exact_size(width)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        panel_action = render_host_panel(ui, m, self.app_settings.language);
                    });

                match panel_action {
                    HostModalAction::Save(host) => {
                        if let Some(existing) =
                            self.vault.hosts.iter_mut().find(|h| h.id == host.id)
                        {
                            *existing = host;
                        } else {
                            self.vault.hosts.push(host);
                        }
                        self.persist_vault(Some(ctx));
                        self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                        self.panel_open = false;
                    }
                    HostModalAction::SaveAndConnect(host) => {
                        if let Some(existing) =
                            self.vault.hosts.iter_mut().find(|h| h.id == host.id)
                        {
                            *existing = host.clone();
                        } else {
                            self.vault.hosts.push(host.clone());
                        }
                        self.persist_vault(Some(ctx));
                        self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                        self.panel_open = false;
                        self.connect_host(host, ctx);
                    }
                    HostModalAction::Cancel => {
                        self.panel_open = false;
                    }
                    HostModalAction::None => {}
                }
            }
        } else if !self.panel_open && anim_t == 0.0 {
            self.modal = None;
        }

        // ---- Main content
        let mut host_action = HostGridAction::None;
        let mut sftp_action = SftpViewAction::None;
        let mut close_tab_id: Option<Uuid> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| match self.active {
                ActiveTab::Session(id) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        if tab.state.shows_terminal() {
                            ui.push_id(tab.id, |ui| {
                                render_terminal(
                                    ui,
                                    &mut tab.terminal,
                                    &tab.ssh.cmd_tx,
                                    self.app_settings.text_size,
                                    self.app_settings.copy_on_select,
                                    self.app_settings.bright_bold,
                                    self.app_settings.language,
                                );
                            });
                        } else {
                            match render_connecting_screen(
                                ui,
                                &tab.title,
                                &tab.hostname,
                                tab.port,
                                tab.os,
                                &tab.source,
                                tab.show_logs,
                                &tab.logs,
                                self.app_settings.language,
                            ) {
                                ConnectingAction::Close => close_tab_id = Some(tab.id),
                                ConnectingAction::ToggleLogs => tab.show_logs = !tab.show_logs,
                                ConnectingAction::None => {}
                            }
                        }
                    }
                }
                ActiveTab::Sftp => {
                    let left_info = PaneViewInfo {
                        status: &self.sftp.left.status,
                        title: &self.sftp.left.title,
                        hostname: &self.sftp.left.hostname,
                        port: self.sftp.left.port,
                        os: self.sftp.left.os,
                        source: &self.sftp.left.source,
                        show_logs: self.sftp.left.show_logs,
                        logs: &self.sftp.left.logs,
                    };
                    let right_info = PaneViewInfo {
                        status: &self.sftp.right.status,
                        title: &self.sftp.right.title,
                        hostname: &self.sftp.right.hostname,
                        port: self.sftp.right.port,
                        os: self.sftp.right.os,
                        source: &self.sftp.right.source,
                        show_logs: self.sftp.right.show_logs,
                        logs: &self.sftp.right.logs,
                    };
                    sftp_action = render_sftp_view(
                        ui,
                        &mut self.sftp.left.panel,
                        &left_info,
                        &mut self.sftp.right.panel,
                        &right_info,
                        &self.vault.hosts,
                        &mut self.sftp.ui_state,
                        self.app_settings.language,
                    );
                }
                ActiveTab::Settings => {
                    placeholder(ui, &format!("{} — {}", s.menu_settings, s.coming_soon))
                }
                ActiveTab::Vaults => match self.nav {
                    NavSection::Hosts => {
                        let prev_sort_mode = self.sort_mode;
                        host_action = render_host_grid(
                            ui,
                            &self.vault,
                            &self.ghost_hosts,
                            &mut self.quick_connect,
                            &mut self.empty_host_input,
                            &mut self.view_mode,
                            &mut self.view_menu_open,
                            &mut self.sort_mode,
                            &mut self.sort_menu_open,
                            &mut self.new_host_menu_open,
                            self.app_settings.language,
                        );
                        if self.sort_mode != prev_sort_mode {
                            self.app_settings.host_sort_mode = self.sort_mode;
                            if let Err(err) = crate::storage::store::save_app_settings(
                                &self.settings_path,
                                &self.app_settings,
                            ) {
                                tracing::error!(error = %err, "Failed to persist app settings");
                            }
                        }
                    }
                    NavSection::Keychain => {
                        placeholder(ui, &format!("{} — {}", s.nav_keychain, s.coming_soon))
                    }
                    NavSection::PortForwarding => placeholder(
                        ui,
                        &format!("{} — {}", s.nav_port_forwarding, s.coming_soon),
                    ),
                    NavSection::Snippets => {
                        placeholder(ui, &format!("{} — {}", s.nav_snippets, s.coming_soon))
                    }
                    NavSection::KnownHosts => {
                        self.render_known_hosts_view(ui, ctx);
                    }
                    NavSection::Logs => {
                        placeholder(ui, &format!("{} — {}", s.nav_logs, s.coming_soon))
                    }
                },
            });
        self.handle_host_action(host_action, ctx);
        match sftp_action {
            SftpViewAction::Navigate { side, path } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    self.load_local_sftp_dir(side, &path);
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let tx = handle.cmd_tx.clone();
                    self.sftp.pane_mut(side).panel.loading = true;
                    let _ = tx.send(SftpCommand::ListDir(path));
                }
            }
            SftpViewAction::Refresh(side) => {
                let p = self.sftp.pane(side).panel.path.clone();
                if self.sftp.pane(side).status == PaneStatus::Local {
                    self.load_local_sftp_dir(side, &p);
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let tx = handle.cmd_tx.clone();
                    self.sftp.pane_mut(side).panel.loading = true;
                    let _ = tx.send(SftpCommand::ListDir(p));
                }
            }
            SftpViewAction::SelectLocal(side) => {
                self.close_sftp_pane(side);
                self.sftp.pane_mut(side).open_local();
            }
            SftpViewAction::SelectHost { side, host } => {
                self.connect_sftp_host(side, host, ctx);
            }
            SftpViewAction::RetryHost(side) => {
                if let Some(host) = self.sftp.pane(side).host.clone() {
                    self.connect_sftp_host(side, host, ctx);
                }
            }
            SftpViewAction::ClosePane(side) => self.close_sftp_pane(side),
            SftpViewAction::ToggleLogs(side) => {
                let pane = self.sftp.pane_mut(side);
                pane.show_logs = !pane.show_logs;
            }
            SftpViewAction::CreateDir {
                side,
                parent_path: dir,
                name,
            } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    let target = std::path::Path::new(&dir).join(&name);
                    if let Err(e) = local_create_dir(&target) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        self.load_local_sftp_dir(side, &dir);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let target = join_path(&dir, &name);
                    let _ = handle.cmd_tx.send(SftpCommand::CreateDir {
                        path: target,
                        refresh_dir: dir,
                    });
                }
            }
            SftpViewAction::Rename {
                side,
                old_path,
                new_name,
            } => {
                let parent = parent_path(&old_path).unwrap_or_else(|| "/".to_string());
                let new_path = join_path(&parent, &new_name);
                if self.sftp.pane(side).status == PaneStatus::Local {
                    if let Err(e) = local_rename(
                        std::path::Path::new(&old_path),
                        std::path::Path::new(&new_path),
                    ) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        let p = self.sftp.pane(side).panel.path.clone();
                        self.load_local_sftp_dir(side, &p);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Rename {
                        old_path,
                        new_path,
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::Delete { side, items } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    let mut first_err: Option<String> = None;
                    for item in &items {
                        if let Err(e) = local_delete(std::path::Path::new(&item.path), item.is_dir)
                            && first_err.is_none()
                        {
                            first_err = Some(e.to_string());
                        }
                    }
                    let p = self.sftp.pane(side).panel.path.clone();
                    self.load_local_sftp_dir(side, &p);
                    if let Some(err) = first_err {
                        self.sftp.pane_mut(side).panel.error = Some(err);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Delete {
                        items: items.into_iter().map(|i| (i.path, i.is_dir)).collect(),
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::Chmod { side, path, mode } => {
                if self.sftp.pane(side).status == PaneStatus::Local {
                    if let Err(e) = local_chmod(std::path::Path::new(&path), mode) {
                        self.sftp.pane_mut(side).panel.error = Some(e.to_string());
                    } else {
                        let p = self.sftp.pane(side).panel.path.clone();
                        self.load_local_sftp_dir(side, &p);
                    }
                } else if let Some(handle) = &self.sftp.pane(side).handle {
                    let refresh_dir = self.sftp.pane(side).panel.path.clone();
                    let _ = handle.cmd_tx.send(SftpCommand::Chmod {
                        path,
                        mode,
                        refresh_dir,
                    });
                }
            }
            SftpViewAction::CopyToTarget { from, entries } => {
                let to = from.opposite();
                let mut first_conflict: Option<FileEntry> = None;
                for entry in entries {
                    let exists = self
                        .sftp
                        .pane(to)
                        .panel
                        .entries
                        .iter()
                        .any(|e| e.name == entry.name);
                    if exists {
                        if first_conflict.is_none() {
                            first_conflict = Some(entry);
                        }
                    } else {
                        let target_name = entry.name.clone();
                        self.copy_between_sftp_panes(from, entry, target_name);
                    }
                }
                if let Some(entry) = first_conflict {
                    self.sftp.ui_state.dialog = Some(SftpDialog::FileExists { from, entry });
                }
            }
            SftpViewAction::CopyWithTargetName {
                from,
                entry,
                target_name,
            } => {
                self.copy_between_sftp_panes(from, entry, target_name);
            }
            SftpViewAction::OpenWith { side, entry } => {
                let pane = self.sftp.pane(side);
                if pane.status == PaneStatus::Local {
                    let path = std::path::Path::new(&pane.panel.path).join(&entry.name);
                    open_with_os(&path);
                } else if let Some(handle) = &pane.handle {
                    let remote_dir = pane.panel.path.clone();
                    let remote_path = join_path(&remote_dir, &entry.name);
                    let temp_path = std::env::temp_dir().join("rustmius_open").join(format!(
                        "{}_{}",
                        Uuid::new_v4(),
                        entry.name
                    ));
                    let tx = handle.cmd_tx.clone();
                    self.sftp.watched_files.push(WatchedOpenFile {
                        side,
                        file_name: entry.name.clone(),
                        remote_path: remote_path.clone(),
                        remote_dir,
                        local_path: temp_path.clone(),
                        last_modified: None,
                        always_upload: false,
                        prompted_modified: None,
                    });
                    let _ = tx.send(SftpCommand::DownloadAndOpen {
                        remote_path,
                        temp_path,
                    });
                }
            }
            SftpViewAction::ReuploadDecision { local_path, choice } => {
                let mtime = std::fs::metadata(&local_path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                let mut upload_info = None;
                if let Some(w) = self
                    .sftp
                    .watched_files
                    .iter_mut()
                    .find(|w| w.local_path == local_path)
                {
                    if let Some(t) = mtime {
                        w.last_modified = Some(t);
                    }
                    w.prompted_modified = None;
                    match choice {
                        ReuploadChoice::Cancel => {}
                        ReuploadChoice::UploadOnce => {
                            upload_info = Some((
                                w.side,
                                w.local_path.clone(),
                                w.remote_path.clone(),
                                w.remote_dir.clone(),
                            ));
                        }
                        ReuploadChoice::AlwaysUpload => {
                            w.always_upload = true;
                            upload_info = Some((
                                w.side,
                                w.local_path.clone(),
                                w.remote_path.clone(),
                                w.remote_dir.clone(),
                            ));
                        }
                    }
                }
                if let Some((side, lpath, rpath, rdir)) = upload_info
                    && let Some(handle) = &self.sftp.pane(side).handle
                {
                    let _ = handle.cmd_tx.send(SftpCommand::Upload {
                        local_path: lpath,
                        remote_path: rpath,
                        is_dir: false,
                        refresh_dir: rdir,
                        cleanup_local: false,
                    });
                }
            }
            SftpViewAction::None => {}
        }
        if let Some(cid) = close_tab_id {
            self.close_session(cid);
        }

        let (sync_action, settings_changed) = render_settings_modal(
            ctx,
            &mut self.settings_modal,
            &mut self.app_settings,
            self.sync_cfg.as_ref(),
        );
        if settings_changed
            && let Err(e) = save_app_settings(&self.settings_path, &self.app_settings)
        {
            self.report_write_error("Failed to save settings", e);
        }
        self.render_host_key_modal(ctx);
        self.render_credential_modal(ctx);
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
                self.app_settings.auto_unlock_password = if enabled {
                    self.master_password.as_ref().map(|p| (**p).clone())
                } else {
                    None
                };
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
            }
            SyncUiAction::Disconnect => {
                let _ = std::fs::remove_file(&self.sync_path);
                self.sync_cfg = None;
                self.master_password = None;
                self.app_settings.auto_unlock_password = None;
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
                self.settings_modal.sync_step = SyncOnboardingStep::ChooseMode;
                self.settings_modal.sync_status = None;
                self.settings_modal.sync_error = None;
            }
            SyncUiAction::None => {}
        }
        handle_window_resize(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingHostKey, TabConnectionState, parse_quick_connect, resolve_startup_paths};
    use crate::core::ssh::{HostKeyDecision, HostKeyPrompt};
    use crate::storage::gist_sync::{SyncConfig, load_sync_config, save_sync_config};
    use crate::storage::known_hosts::HostKeyCheckResult;
    use crate::storage::store::save_plain_vault;
    use crate::storage::{AuthMethod, Vault};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc;
    use uuid::Uuid;

    fn make_pending(
        tab_id: Uuid,
        host: &str,
    ) -> (
        PendingHostKey,
        tokio::sync::oneshot::Receiver<HostKeyDecision>,
    ) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let pending = PendingHostKey {
            tab_id,
            prompt: HostKeyPrompt {
                host: host.to_string(),
                port: 22,
                algorithm: "ssh-ed25519".to_string(),
                public_key_b64: "key".to_string(),
                fingerprint_sha256: "SHA256:test".to_string(),
                status: HostKeyCheckResult::Unknown,
            },
            reply: Arc::new(Mutex::new(Some(tx))),
        };
        (pending, rx)
    }

    #[test]
    fn queued_host_key_prompts_do_not_overwrite_each_other_and_drop_on_tab_close() {
        let tab1 = Uuid::new_v4();
        let tab2 = Uuid::new_v4();
        let (p1, mut rx1) = make_pending(tab1, "host1");
        let (p2, mut rx2) = make_pending(tab2, "host2");

        let mut queue = VecDeque::new();
        queue.push_back(p1);
        queue.push_back(p2);
        assert_eq!(queue.len(), 2);
        assert!(rx1.try_recv().is_err());
        assert!(rx2.try_recv().is_err());

        // Closing tab1 removes only tab1's prompt and cancels its receiver.
        queue.retain(|p| p.tab_id != tab1);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.front().unwrap().prompt.host, "host2");
        assert!(matches!(
            rx1.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed)
        ));
        assert!(matches!(
            rx2.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
    }

    #[test]
    fn save_plain_vault_returns_err_when_target_is_a_directory() {
        let dir = std::env::temp_dir().join(format!("rustmius_test_werr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Passing a directory as target path causes rename/write to fail cleanly.
        assert!(save_plain_vault(&dir, &Vault::new()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn save_sync_config_runs_cleanly_on_blocking_pool() {
        let dir =
            std::env::temp_dir().join(format!("rustmius_test_async_cfg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sync.enc");
        let cfg = SyncConfig {
            github_token: "tok".to_string(),
            gist_id: "gist1".to_string(),
            auto_sync: true,
            last_sync: None,
        };
        let p_save = path.clone();
        let cfg_save = cfg.clone();
        tokio::task::spawn_blocking(move || save_sync_config(&p_save, &cfg_save, "pw-12345"))
            .await
            .unwrap()
            .unwrap();

        let loaded = load_sync_config(&path, "pw-12345").unwrap();
        assert_eq!(loaded.gist_id, "gist1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn serialized_push_queue_coalesces_rapid_updates_to_latest() {
        let (tx, mut rx) = mpsc::unbounded_channel::<u32>();
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        tx.send(3).unwrap();

        let mut latest = rx.recv().await.unwrap();
        while let Ok(newer) = rx.try_recv() {
            latest = newer;
        }
        assert_eq!(latest, 3);
    }

    #[test]
    fn parse_quick_connect_handles_i_l_p_and_j_flags() {
        let host = parse_quick_connect(
            "ssh -i ~/.ssh/custom_key -l deploy -J bastion.example.com -p 2222 10.0.0.5",
        )
        .expect("should parse target host");

        assert_eq!(host.hostname, "10.0.0.5");
        assert_eq!(host.username, "deploy");
        assert_eq!(host.port, 2222);
        assert_eq!(
            host.auth,
            AuthMethod::PrivateKey {
                path: "~/.ssh/custom_key".to_string()
            }
        );
    }

    #[test]
    fn resolve_startup_paths_returns_ok_without_panicking() {
        let res = resolve_startup_paths();
        assert!(res.is_ok());
    }

    #[test]
    fn tab_connection_state_distinguishes_connected_from_disconnected_terminal() {
        let mut state = TabConnectionState::Connecting;
        assert!(!state.is_connected());
        assert!(!state.shows_terminal());

        state.on_connected();
        assert!(state.is_connected());
        assert!(state.shows_terminal());

        state.on_disconnected();
        assert!(!state.is_connected());
        assert!(state.shows_terminal());
    }
}
