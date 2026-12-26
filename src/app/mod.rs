mod forwards;
mod modals;
mod quick_connect;
mod sftp;
mod shortcuts;
mod snippets;
mod sync;

use crate::core::serial::{SerialConfig, SerialEvent, SerialSession, spawn_serial_session};
use crate::core::ssh::{SshCommand, SshEvent, SshSession, spawn_ssh_session};
use crate::core::term_theme;
use crate::core::terminal::{TermEvent, TerminalState};
use crate::storage::gist_sync::{SyncConfig, load_sync_config};
use crate::storage::jump::resolve_target;
use crate::storage::known_hosts::KnownHostEntry;
use crate::storage::local_vault::{self, OsKeyring, VaultKey};
use crate::storage::ssh_config::{find_unimported_ssh_hosts, import_ssh_config_into_vault};
use crate::storage::store::{
    AppSettings, default_settings_path, default_sync_config_path, default_vault_path,
    load_app_settings, save_app_settings,
};
use crate::storage::{Host, HostSource, OsKind, Vault};
use crate::ui::layout::background::paint_backdrop;
use crate::ui::layout::sidebar::{NavSection, render_sidebar};
use crate::ui::layout::titlebar::{
    ActiveTab, GistSyncState, SessionTabView, SplitWith, TitlebarAction, render_titlebar,
};
use crate::ui::modals::settings::{SettingsModalState, render_settings_modal};
use crate::ui::theme;
use crate::ui::views::connecting::{
    ConnectingAction, DisconnectedAction, render_connecting_screen, render_disconnected_bar,
};
use crate::ui::views::hosts::{
    HostGridAction, HostSortMode, HostViewMode, focus_host_search, render_host_grid, sort_hosts,
};
use crate::ui::views::hosts::{HostModalAction, HostModalState, render_host_panel};
use crate::ui::views::hosts::{SerialModalAction, SerialModalState, render_serial_panel};
use crate::ui::views::sftp::{PaneViewInfo, SftpViewAction, render_sftp_view};
use crate::ui::views::terminal::bar::{TERM_BAR_H, TermBarAction, render_terminal_bar};
use crate::ui::views::terminal::search::{TerminalSearch, render_search};
use crate::ui::views::terminal::snippets_popover::{
    TermSnippetsAction, render_terminal_snippets_popover,
};
use crate::ui::views::terminal::{estimate_terminal_grid, render_terminal};
use anyhow::Context;
use chrono::Utc;
use egui::{Align2, CursorIcon, ResizeDirection, ViewportCommand};
use modals::{PendingCredential, PendingHostKey};
use quick_connect::parse_quick_connect;
use rust_i18n::t;
use rustmius_core::repaint::Repaint;
use sftp::SftpTabState;
use shortcuts::Shortcut;
use std::path::PathBuf;
use sync::{PushRequest, SyncEvent};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use uuid::Uuid;
use zeroize::Zeroizing;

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

enum SessionTransport {
    Ssh(SshSession),
    Serial {
        session: SerialSession,
        cmd_tx: mpsc::UnboundedSender<SshCommand>,
        cmd_rx: mpsc::UnboundedReceiver<SshCommand>,
    },
}

struct TerminalTab {
    id: Uuid,
    host_id: Uuid,
    /// What to connect to again after a disconnection. SSH sessions of our own only.
    reconnect_to: Option<Host>,
    os: OsKind,
    source: HostSource,
    title: String,
    hostname: String,
    port: u16,
    state: TabConnectionState,
    show_logs: bool,
    logs: Vec<String>,
    terminal: TerminalState,
    transport: SessionTransport,
    share_host: Option<crate::core::multiplayer::ShareHost>,
    share_starting: bool,
    search: Option<TerminalSearch>,
    raw_history: Vec<u8>,
    is_guest: bool,
    guest_room_state:
        Option<std::sync::Arc<std::sync::Mutex<Option<crate::core::multiplayer::RoomState>>>>,
}

impl TerminalTab {
    fn is_serial(&self) -> bool {
        matches!(self.transport, SessionTransport::Serial { .. })
    }

    fn sync_guest_term_size(&mut self) {
        if !self.is_guest {
            return;
        }
        if let Some((cols, rows)) = self.guest_room_state.as_ref().and_then(|rs| {
            rs.lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()?
                .host_term_size
        }) {
            self.terminal.resize(cols as usize, rows as usize);
        }
    }
}

enum PendingMultiplayerAction {
    HostCopyLink(Uuid),
    JoinTicket(String),
}

/// What the user must resolve before the local vault can be used.
enum VaultGate {
    Open,
    Unlock,
    Create,
    Failed { error: String, confirm_reset: bool },
}

#[derive(Default)]
struct CsvImportDialog {
    path: String,
    /// Outcome of the last attempt.
    message: Option<String>,
}

pub struct RustmiusApp {
    rt: Runtime,
    vault_path: PathBuf,
    sync_path: PathBuf,
    settings_path: PathBuf,
    vault: Vault,
    vault_key: Option<VaultKey>,
    vault_gate: VaultGate,
    ghost_hosts: Vec<Host>,
    nav: NavSection,
    active: ActiveTab,
    /// Two sessions shown side by side, while either is the active tab.
    split: Option<[Uuid; 2]>,
    quick_connect: String,
    empty_host_input: String,
    tabs: Vec<TerminalTab>,
    modal: Option<HostModalState>,
    panel_open: bool,
    pending_delete_host_id: Option<Uuid>,
    serial_modal: Option<SerialModalState>,
    serial_panel_open: bool,
    view_mode: HostViewMode,
    view_menu_open: bool,
    sort_mode: HostSortMode,
    sort_menu_open: bool,
    new_host_menu_open: bool,
    keychain_state: crate::ui::views::keychain::KeychainViewState,
    titlebar_menu_open: bool,
    settings_modal: SettingsModalState,
    app_settings: AppSettings,
    sync_locked: bool,
    unlock_password: String,
    unlock_confirm: String,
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
    forwards: forwards::ForwardsState,
    snippets: crate::ui::views::snippets::SnippetsState,
    term_snippets_open: Option<Uuid>,
    term_snippets_query: String,
    csv_import: Option<CsvImportDialog>,
    ipc_rx: std::sync::mpsc::Receiver<String>,
    pending_ipc_uris: std::collections::VecDeque<String>,
    pending_multiplayer: std::collections::VecDeque<PendingMultiplayerAction>,
    nickname_input: String,
    join_req_tx: tokio::sync::mpsc::UnboundedSender<crate::core::multiplayer::JoinRequest>,
    join_req_rx: tokio::sync::mpsc::UnboundedReceiver<crate::core::multiplayer::JoinRequest>,
    pending_join_requests: std::collections::VecDeque<crate::core::multiplayer::JoinRequest>,
    share_start_tx: tokio::sync::mpsc::UnboundedSender<(
        Uuid,
        anyhow::Result<crate::core::multiplayer::ShareHost>,
    )>,
    share_start_rx: tokio::sync::mpsc::UnboundedReceiver<(
        Uuid,
        anyhow::Result<crate::core::multiplayer::ShareHost>,
    )>,
}

/// Imports a Termius export (JSON) or a CSV file, returning a summary for the user.
fn import_hosts_file(vault: &mut Vault, data: &[u8]) -> anyhow::Result<String> {
    if data.trim_ascii_start().starts_with(b"{") {
        let r = crate::storage::termius_import::import_termius(vault, data)?;
        return Ok(t!(
            "termius_result",
            hosts = r.hosts,
            keys = r.keys,
            forwards = r.forwards,
            snippets = r.snippets,
            known_hosts = r.known_hosts,
            duplicates = r.duplicates,
            skipped = r.skipped
        )
        .into_owned());
    }
    let r = crate::storage::csv_import::import_csv(vault, data)?;
    Ok(t!(
        "csv_result",
        added = r.added,
        duplicates = r.duplicates,
        skipped = r.skipped
    )
    .into_owned())
}

/// Wakes the interface from background tasks.
fn repaint(ctx: &egui::Context) -> Repaint {
    let ctx = ctx.clone();
    Repaint::new(move || ctx.request_repaint())
}

fn resolve_startup_paths() -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    let vault_path = default_vault_path().context("Failed to resolve vault.enc path")?;
    let sync_path = default_sync_config_path().context("Failed to resolve sync.enc path")?;
    let settings_path = default_settings_path().context("Failed to resolve settings.json path")?;
    Ok((vault_path, sync_path, settings_path))
}

impl RustmiusApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> anyhow::Result<Self> {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let rt = Runtime::new().context("Failed to start Tokio runtime")?;
        crate::ui::media::avatar::store_runtime_handle(&cc.egui_ctx, rt.handle().clone());
        let (vault_path, sync_path, settings_path) = resolve_startup_paths()?;
        let mut app_settings = load_app_settings(&settings_path);
        crate::i18n::apply(app_settings.language);
        theme::apply_termius_theme(&cc.egui_ctx, app_settings.theme);
        let mut sync_locked = sync_path.exists();
        let mut sync_cfg = None;
        let mut master_password = None;
        let mut remembered = None;
        if app_settings.auto_unlock || app_settings.auto_unlock_password.is_some() {
            let (pw, plaintext_removable) = local_vault::sync_password(
                &OsKeyring,
                app_settings.auto_unlock_password.as_deref(),
            );
            remembered = pw;
            if plaintext_removable {
                app_settings.auto_unlock = true;
                app_settings.auto_unlock_password = None;
                if let Err(e) = save_app_settings(&settings_path, &app_settings) {
                    tracing::error!("Failed to remove plaintext password from settings: {e:#}");
                }
            }
        }
        if sync_locked
            && let Some(pw) = remembered
            && let Ok(cfg) = load_sync_config(&sync_path, &pw)
        {
            sync_cfg = Some(cfg);
            master_password = Some(pw);
            sync_locked = false;
        }

        let (vault, vault_key, vault_gate) =
            Self::split_open_vault(local_vault::open(&vault_path, &OsKeyring));
        // Benchmarks run unattended, without a keyring or anyone to type a password.
        #[cfg(feature = "bench")]
        let vault_gate = {
            let _ = vault_gate;
            VaultGate::Open
        };
        let ghost_hosts = find_unimported_ssh_hosts(&vault);
        let (sync_tx, sync_rx) = mpsc::unbounded_channel();
        let (push_tx, push_rx) = mpsc::unbounded_channel::<PushRequest>();
        Self::spawn_push_worker(&rt, push_rx, sync_tx.clone());

        let (join_req_tx, join_req_rx) = tokio::sync::mpsc::unbounded_channel();
        let (share_start_tx, share_start_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = Self {
            rt,
            vault_path,
            sync_path,
            settings_path,
            vault,
            vault_key,
            vault_gate,
            ghost_hosts,
            nav: NavSection::Hosts,
            active: ActiveTab::Vaults,
            quick_connect: String::new(),
            empty_host_input: String::new(),
            tabs: Vec::new(),
            modal: None,
            panel_open: false,
            pending_delete_host_id: None,
            serial_modal: None,
            serial_panel_open: false,
            view_mode: HostViewMode::Grid,
            view_menu_open: false,
            split: None,
            sort_mode: app_settings.host_sort_mode,
            sort_menu_open: false,
            new_host_menu_open: false,
            keychain_state: crate::ui::views::keychain::KeychainViewState::default(),
            titlebar_menu_open: false,
            settings_modal: SettingsModalState::default(),
            app_settings,
            sync_locked,
            unlock_password: String::new(),
            unlock_confirm: String::new(),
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
            forwards: Default::default(),
            snippets: Default::default(),
            term_snippets_open: None,
            term_snippets_query: String::new(),
            csv_import: None,
            ipc_rx: {
                let (ipc_tx, ipc_rx) = std::sync::mpsc::channel();
                let ctx_ipc = cc.egui_ctx.clone();
                crate::core::ipc::start_listener(ipc_tx, move || {
                    ctx_ipc.request_repaint();
                });
                ipc_rx
            },
            pending_ipc_uris: std::collections::VecDeque::new(),
            pending_multiplayer: std::collections::VecDeque::new(),
            nickname_input: String::new(),
            join_req_tx,
            join_req_rx,
            pending_join_requests: std::collections::VecDeque::new(),
            share_start_tx,
            share_start_rx,
        };
        app.pull_if_auto_sync(&cc.egui_ctx);
        if let Some(gh) = &app.app_settings.multiplayer_github {
            cc.egui_ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique("titlebar_share_github_input"), gh.clone());
            });
        }
        for arg in std::env::args().skip(1) {
            if let Some(ticket) = crate::core::multiplayer::parse_join_uri(&arg) {
                if app.is_locked() {
                    app.pending_ipc_uris.push_back(arg);
                } else if app.app_settings.multiplayer_nickname.is_some() {
                    app.open_shared_tab(&cc.egui_ctx, ticket);
                } else {
                    app.pending_multiplayer
                        .push_back(PendingMultiplayerAction::JoinTicket(ticket));
                }
            }
        }
        #[cfg(feature = "bench")]
        if let Ok(count_str) = std::env::var("RUSTMIUS_BENCH_TABS")
            && let Ok(count) = count_str.parse::<usize>()
        {
            let hostname =
                std::env::var("RUSTMIUS_BENCH_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
            let port = std::env::var("RUSTMIUS_BENCH_PORT")
                .ok()
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(2222);
            let username =
                std::env::var("RUSTMIUS_BENCH_USER").unwrap_or_else(|_| "dev".to_string());
            let password =
                std::env::var("RUSTMIUS_BENCH_PASSWORD").unwrap_or_else(|_| "dev".to_string());
            for i in 0..count {
                let mut host = Host::new(format!("Bench #{i}"), hostname.clone(), username.clone());
                host.port = port;
                host.auth = crate::storage::AuthMethod::Password;
                host.password = Some(password.clone());
                app.connect_host(host, &cc.egui_ctx);
            }
        }
        Ok(app)
    }

    fn connect_host(&mut self, host: Host, ctx: &egui::Context) {
        let id = Uuid::new_v4();
        let content_size = ctx.content_rect().size();
        let avail = egui::vec2(content_size.x, (content_size.y - 40.0).max(100.0));
        let (cols, rows) = estimate_terminal_grid(ctx, self.app_settings.text_size, avail);
        let target = resolve_target(&self.vault, &self.ghost_hosts, &host);
        let ssh = spawn_ssh_session(
            self.rt.handle(),
            target,
            cols as u32,
            rows as u32,
            self.vault.known_hosts.clone(),
            repaint(ctx),
        );
        let initial_log = format!(
            "Connecting to {}@{}:{}...",
            host.username, host.hostname, host.port
        );
        self.tabs.push(TerminalTab {
            id,
            host_id: host.id,
            reconnect_to: Some(host.clone()),
            os: host.os,
            source: host.source.clone(),
            title: host.label.clone(),
            hostname: host.hostname.clone(),
            port: host.port,
            state: TabConnectionState::Connecting,
            show_logs: false,
            logs: vec![initial_log],
            terminal: TerminalState::new(cols, rows),
            transport: SessionTransport::Ssh(ssh),
            share_host: None,
            share_starting: false,
            search: None,
            raw_history: Vec::new(),
            is_guest: false,
            guest_room_state: None,
        });
        self.active = ActiveTab::Session(id);
    }

    fn open_serial_session(&mut self, config: SerialConfig, ctx: &egui::Context) {
        let id = Uuid::new_v4();
        let title = config.short_title();
        let port_name = config.port.clone();
        let cols = 100;
        let rows = 30;
        let session = spawn_serial_session(config, ctx.clone());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        self.tabs.push(TerminalTab {
            id,
            host_id: Uuid::nil(),
            reconnect_to: None,
            os: OsKind::Unknown,
            source: HostSource::Manual,
            title,
            hostname: port_name.clone(),
            port: 0,
            state: TabConnectionState::Connecting,
            show_logs: false,
            logs: vec![format!("Opening serial port {port_name}...")],
            terminal: TerminalState::new(cols, rows),
            transport: SessionTransport::Serial {
                session,
                cmd_tx,
                cmd_rx,
            },
            share_host: None,
            share_starting: false,
            search: None,
            raw_history: Vec::new(),
            is_guest: false,
            guest_room_state: None,
        });
        self.active = ActiveTab::Session(id);
    }

    fn render_join_request_modal(&mut self, ctx: &egui::Context) {
        self.pending_join_requests
            .retain(|req| !req.reply.is_closed());
        let Some(front) = self.pending_join_requests.front() else {
            return;
        };
        if let Some(accepted) = crate::ui::modals::multiplayer::render_join_request_modal(
            ctx,
            &front.nickname,
            front.github_username.as_deref(),
            &front.session_title,
        ) && let Some(req) = self.pending_join_requests.pop_front()
        {
            let _ = req.reply.send(accepted);
        }
    }

    fn copy_share_link(&mut self, ctx: &egui::Context, id: Uuid) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if !tab.state.is_connected() || tab.is_guest {
            return;
        }
        if let Some(host) = &tab.share_host {
            ctx.copy_text(host.share_url());
            return;
        }
        if tab.share_starting {
            return;
        }
        tab.share_starting = true;
        let title = tab.title.clone();
        let cmd_tx = match &tab.transport {
            SessionTransport::Ssh(ssh) => ssh.cmd_tx.clone(),
            SessionTransport::Serial { cmd_tx, .. } => cmd_tx.clone(),
        };
        let mode_key = egui::Id::unique(("titlebar_share_mode_rw", id));
        let is_rw = ctx.data(|d| d.get_temp::<bool>(mode_key)).unwrap_or(false);
        let initial_mode = if is_rw {
            crate::core::multiplayer::ShareMode::Rw
        } else {
            crate::core::multiplayer::ShareMode::Ro
        };
        let host_nickname = self
            .app_settings
            .multiplayer_nickname
            .clone()
            .unwrap_or_else(|| "Host".to_string());
        let host_github = self.app_settings.multiplayer_github.clone();
        let (initial_cols, initial_rows) = {
            use alacritty_terminal::grid::Dimensions;
            let term = tab.terminal.term();
            (term.columns() as u32, term.screen_lines() as u32)
        };
        let join_req_tx = self.join_req_tx.clone();
        let share_start_tx = self.share_start_tx.clone();
        let ctx_clone = ctx.clone();
        self.rt.spawn(async move {
            let result = crate::core::multiplayer::start_host(
                id,
                title,
                initial_mode,
                host_nickname,
                host_github,
                initial_cols,
                initial_rows,
                cmd_tx,
                join_req_tx,
                ctx_clone.clone(),
            )
            .await;
            let _ = share_start_tx.send((id, result));
            ctx_clone.request_repaint();
        });
    }

    fn drain_share_start_events(&mut self, ctx: &egui::Context) {
        while let Ok((id, result)) = self.share_start_rx.try_recv() {
            let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
                if let Ok(host) = result {
                    host.stop();
                }
                continue;
            };
            tab.share_starting = false;
            match result {
                Ok(host) => {
                    {
                        use alacritty_terminal::grid::Dimensions;
                        let term = tab.terminal.term();
                        host.broadcast_resize(term.columns() as u32, term.screen_lines() as u32);
                    }
                    if !tab.raw_history.is_empty() {
                        host.broadcast_output(&tab.raw_history);
                    }
                    let url = host.share_url();
                    ctx.copy_text(url.clone());
                    let copied_key = egui::Id::unique("titlebar_share_copied_until");
                    let now = ctx.input(|i| i.time);
                    ctx.data_mut(|d| d.insert_temp(copied_key, now + 1.5));
                    tab.logs
                        .push(t!("mp_sharing_enabled", url = url).into_owned());
                    tab.share_host = Some(host);
                }
                Err(e) => {
                    tab.logs
                        .push(t!("mp_sharing_failed", err = format!("{e:#}")).into_owned());
                }
            }
        }
    }

    fn render_csv_import_modal(&mut self, ctx: &egui::Context) {
        use crate::ui::components::modal::{PromptResult, show_prompt_dialog};
        let Some(dialog) = &mut self.csv_import else {
            return;
        };
        let desc = t!("csv_desc");
        let subtitle = dialog.message.as_deref().unwrap_or(&desc);
        let result = show_prompt_dialog(
            ctx,
            "csv_import",
            &t!("import_csv"),
            Some(subtitle),
            &mut dialog.path,
            "~/termius.json",
            &t!("import_btn"),
            &t!("close"),
            None,
            true,
        );
        match result {
            PromptResult::None => {}
            PromptResult::Cancel => self.csv_import = None,
            PromptResult::Submit => {
                let path = crate::core::ssh::expand_tilde(dialog.path.trim());
                let before = self.vault.clone();
                let imported = std::fs::read(path)
                    .map_err(anyhow::Error::from)
                    .and_then(|data| import_hosts_file(&mut self.vault, &data));
                match imported {
                    Ok(message) => {
                        dialog.message = Some(message);
                        if self.vault != before {
                            self.persist_vault(Some(ctx));
                            self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                        }
                    }
                    Err(e) => dialog.message = Some(format!("{e:#}")),
                }
            }
        }
    }

    fn render_delete_host_modal(&mut self, ctx: &egui::Context) {
        let Some(delete_id) = self.pending_delete_host_id else {
            return;
        };
        let host_name = self
            .vault
            .hosts
            .iter()
            .find(|h| h.id == delete_id)
            .map(|h| h.label.clone())
            .unwrap_or_default();
        let msg = t!("host_delete_desc").replace("{name}", &host_name);

        match crate::ui::components::modal::show_confirm_dialog(
            ctx,
            "host_delete_modal",
            &t!("host_delete_title"),
            &msg,
            &t!("ctx_delete"),
            &t!("host_delete_cancel"),
            true,
        ) {
            crate::ui::components::modal::ConfirmResult::Confirm => {
                self.vault.hosts.retain(|h| h.id != delete_id);
                self.vault.deleted_hosts.insert(delete_id, Utc::now());
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                self.pending_delete_host_id = None;
            }
            crate::ui::components::modal::ConfirmResult::Cancel => {
                self.pending_delete_host_id = None;
            }
            crate::ui::components::modal::ConfirmResult::None => {}
        }
    }

    fn render_nickname_modal(&mut self, ctx: &egui::Context) {
        if self.pending_multiplayer.is_empty() {
            return;
        }
        match crate::ui::modals::multiplayer::render_nickname_modal(ctx, &mut self.nickname_input) {
            crate::ui::components::modal::PromptResult::Cancel => {
                self.pending_multiplayer.clear();
            }
            crate::ui::components::modal::PromptResult::Submit => {
                let trimmed = self.nickname_input.trim();
                if trimmed.is_empty() {
                    return;
                }
                self.app_settings.multiplayer_nickname = Some(trimmed.to_owned());
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
                while let Some(pending) = self.pending_multiplayer.pop_front() {
                    match pending {
                        PendingMultiplayerAction::HostCopyLink(id) => self.copy_share_link(ctx, id),
                        PendingMultiplayerAction::JoinTicket(ticket) => {
                            self.open_shared_tab(ctx, ticket);
                        }
                    }
                }
            }
            crate::ui::components::modal::PromptResult::None => {}
        }
    }

    fn open_shared_tab(&mut self, ctx: &egui::Context, ticket: String) {
        let id = Uuid::new_v4();
        let nickname = self
            .app_settings
            .multiplayer_nickname
            .clone()
            .unwrap_or_else(|| "Guest".to_string());
        let github_username = self.app_settings.multiplayer_github.clone();
        let (title, ssh, room_state) = match crate::core::multiplayer::spawn_guest_session(
            self.rt.handle(),
            ctx.clone(),
            ticket,
            nickname,
            github_username,
        ) {
            Ok(tuple) => tuple,
            Err(e) => {
                let err_msg = format!("{e:#}");
                tracing::error!("failed to open shared tab: {err_msg}");
                let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
                drop(cmd_rx);
                let (evt_tx, evt_rx) = mpsc::channel(1);
                drop(evt_tx);
                let abort_handle = self.rt.spawn(async {}).abort_handle();
                let ssh = SshSession {
                    cmd_tx,
                    evt_rx,
                    abort_handle,
                };
                let mut terminal = TerminalState::new(100, 30);
                terminal.feed_bytes(
                    format!(
                        "\r\n\x1b[31m[{}] {err_msg}\x1b[0m\r\n",
                        &*t!("mp_join_failed_label")
                    )
                    .as_bytes(),
                );
                self.tabs.push(TerminalTab {
                    id,
                    host_id: id,
                    reconnect_to: None,
                    os: OsKind::Unknown,
                    source: HostSource::Manual,
                    title: t!("mp_shared_terminal").into_owned(),
                    hostname: "shared".to_string(),
                    port: 0,
                    state: TabConnectionState::Disconnected,
                    show_logs: false,
                    logs: vec![format!("Failed to open shared tab: {err_msg}")],
                    terminal,
                    transport: SessionTransport::Ssh(ssh),
                    share_host: None,
                    share_starting: false,
                    search: None,
                    raw_history: Vec::new(),
                    is_guest: true,
                    guest_room_state: None,
                });
                self.active = ActiveTab::Session(id);
                return;
            }
        };
        let initial_log = t!("mp_joining_log", title = title).into_owned();
        self.tabs.push(TerminalTab {
            id,
            host_id: id,
            reconnect_to: None,
            os: OsKind::Unknown,
            source: HostSource::Manual,
            title,
            hostname: "shared".to_string(),
            port: 0,
            state: TabConnectionState::Connecting,
            show_logs: false,
            logs: vec![initial_log],
            terminal: TerminalState::new(100, 30),
            transport: SessionTransport::Ssh(ssh),
            share_host: None,
            share_starting: false,
            search: None,
            raw_history: Vec::new(),
            is_guest: true,
            guest_room_state: Some(room_state),
        });
        self.active = ActiveTab::Session(id);
    }

    /// Connects a disconnected tab again, keeping its place and what it shows.
    fn reconnect_session(&mut self, id: Uuid, ctx: &egui::Context) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let Some(saved) = tab.reconnect_to.clone() else {
            return;
        };
        // The host may have been edited since, for example to fix its password.
        let host = match self.vault.hosts.iter().find(|h| h.id == saved.id) {
            Some(current) => current.clone(),
            None => saved,
        };
        self.pending_host_keys.retain(|p| p.tab_id != id);
        self.pending_credentials.retain(|c| c.tab_id != id);
        let (cols, rows) = tab.terminal.size();
        let ssh = spawn_ssh_session(
            self.rt.handle(),
            resolve_target(&self.vault, &self.ghost_hosts, &host),
            cols as u32,
            rows as u32,
            self.vault.known_hosts.clone(),
            repaint(ctx),
        );
        if let SessionTransport::Ssh(old) =
            std::mem::replace(&mut tab.transport, SessionTransport::Ssh(ssh))
        {
            old.abort();
        }
        tab.terminal.leave_program_modes();
        tab.hostname = host.hostname.clone();
        tab.port = host.port;
        tab.logs.push(format!(
            "Connecting to {}@{}:{}...",
            host.username, host.hostname, host.port
        ));
        tab.reconnect_to = Some(host);
        tab.state = TabConnectionState::Connecting;
    }

    fn handle_shortcut(&mut self, shortcut: Shortcut, ctx: &egui::Context) {
        match shortcut {
            Shortcut::FindHost => {
                self.active = ActiveTab::Vaults;
                self.nav = NavSection::Hosts;
                focus_host_search(ctx);
            }
            Shortcut::CloseTab => {
                if self.settings_modal.open {
                    self.settings_modal.open = false;
                } else if let ActiveTab::Session(id) = self.active {
                    self.close_session(id);
                }
            }
            Shortcut::FindText => {
                if let ActiveTab::Session(id) = self.active
                    && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
                    && tab.state.shows_terminal()
                {
                    tab.search = Some(TerminalSearch::default());
                }
            }
            Shortcut::Split => {
                let split = self.split_shown().is_some();
                let with = if split {
                    SplitWith::Nothing
                } else {
                    SplitWith::New
                };
                self.split_screen(with, ctx);
            }
            Shortcut::SelectTab(position) => {
                let tab = match position {
                    0 => Some(ActiveTab::Vaults),
                    1 => Some(ActiveTab::Sftp),
                    n => self.tabs.get(n - 2).map(|t| ActiveTab::Session(t.id)),
                };
                if let Some(tab) = tab {
                    self.active = tab;
                }
            }
        }
    }

    /// The two sessions on screen, if it is split now.
    fn split_shown(&self) -> Option<[Uuid; 2]> {
        let ActiveTab::Session(id) = self.active else {
            return None;
        };
        self.split.filter(|pair| pair.contains(&id))
    }

    fn split_screen(&mut self, with: SplitWith, ctx: &egui::Context) {
        let ActiveTab::Session(id) = self.active else {
            return;
        };
        let other = match with {
            SplitWith::Nothing => {
                self.split = None;
                return;
            }
            SplitWith::Session(other) => other,
            SplitWith::New => {
                let tab = self.tabs.iter().find(|t| t.id == id);
                let Some(saved) = tab.and_then(|t| t.reconnect_to.clone()) else {
                    return;
                };
                let current = self.vault.hosts.iter().find(|h| h.id == saved.id);
                self.connect_host(current.cloned().unwrap_or(saved), ctx);
                match self.active {
                    ActiveTab::Session(new) => new,
                    _ => return,
                }
            }
        };
        self.split = (other != id).then_some([id, other]);
        self.active = ActiveTab::Session(other);
    }

    fn close_session(&mut self, id: Uuid) {
        let beside = self.split.filter(|pair| pair.contains(&id));
        if beside.is_some() {
            self.split = None;
        }
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let removed = self.tabs.remove(pos);
            self.pending_host_keys.retain(|p| p.tab_id != id);
            self.pending_credentials.retain(|c| c.tab_id != id);
            self.pending_join_requests.retain(|r| r.tab_id != id);
            if let Some(host) = removed.share_host {
                host.stop();
            }
            match removed.transport {
                SessionTransport::Ssh(ssh) => {
                    if removed.is_guest || removed.state.is_connected() {
                        let _ = ssh.cmd_tx.send(SshCommand::Close);
                    } else {
                        ssh.abort();
                    }
                }
                SessionTransport::Serial { session, .. } => {
                    session.close();
                }
            }
            if self.active == ActiveTab::Session(id) {
                let beside = beside.and_then(|pair| pair.into_iter().find(|b| *b != id));
                self.active = beside
                    .or(self.tabs.last().map(|t| t.id))
                    .map(ActiveTab::Session)
                    .unwrap_or(ActiveTab::Vaults);
            }
        }
    }

    fn shutdown_on_exit(&mut self) {
        self.pending_join_requests.clear();
        let mut hosts = Vec::new();
        let mut guest_handles = Vec::new();
        for tab in self.tabs.drain(..) {
            if let Some(host) = tab.share_host {
                hosts.push(host);
            }
            match tab.transport {
                SessionTransport::Ssh(ssh) => {
                    if tab.is_guest {
                        let _ = ssh.cmd_tx.send(SshCommand::Close);
                        guest_handles.push(ssh.abort_handle);
                    } else if tab.state.is_connected() {
                        let _ = ssh.cmd_tx.send(SshCommand::Close);
                    } else {
                        ssh.abort();
                    }
                }
                SessionTransport::Serial { session, .. } => {
                    session.close();
                }
            }
        }
        if !hosts.is_empty() || !guest_handles.is_empty() {
            let _ = self.rt.block_on(tokio::time::timeout(
                std::time::Duration::from_millis(500),
                async move {
                    let mut tasks = tokio::task::JoinSet::new();
                    for host in hosts {
                        tasks.spawn(async move {
                            host.shutdown().await;
                        });
                    }
                    while tasks.join_next().await.is_some() {}
                    if !guest_handles.is_empty() {
                        let mut interval =
                            tokio::time::interval(std::time::Duration::from_millis(10));
                        while guest_handles.iter().any(|h| !h.is_finished()) {
                            interval.tick().await;
                        }
                    }
                },
            ));
        }
    }

    fn drain_ssh_events(&mut self, ctx: &egui::Context) {
        let mut os_updates = Vec::new();
        for tab in self.tabs.iter_mut() {
            tab.sync_guest_term_size();
            match &mut tab.transport {
                SessionTransport::Ssh(ssh) => {
                    while let Ok(evt) = ssh.evt_rx.try_recv() {
                        match evt {
                            SshEvent::Connected => {
                                tab.state.on_connected();
                                let msg = if tab.is_guest {
                                    t!("mp_connected_log").into_owned()
                                } else {
                                    "SSH session established.".to_string()
                                };
                                tab.logs.push(msg);
                            }
                            SshEvent::OsDetected(os) => {
                                tab.os = os;
                                tab.logs.push(format!("Detected OS: {os:?}"));
                                os_updates.push((tab.host_id, os));
                            }
                            SshEvent::Output(bytes) => {
                                crate::core::multiplayer::push_ring_capped(
                                    &mut tab.raw_history,
                                    &bytes,
                                    64 * 1024,
                                );
                                if let Some(host) = &tab.share_host {
                                    host.broadcast_output(&bytes);
                                }
                                tab.state.on_connected();
                                tab.terminal.feed_bytes(&bytes);
                                for term_evt in tab.terminal.drain_events() {
                                    match term_evt {
                                        TermEvent::PtyWrite(reply) => {
                                            if !tab.is_guest {
                                                let _ = ssh
                                                    .cmd_tx
                                                    .send(SshCommand::Data(reply.into_bytes()));
                                            }
                                        }
                                        TermEvent::Title(title) => {
                                            tab.title = title;
                                        }
                                        TermEvent::ClipboardStore(text) => {
                                            if !tab.is_guest {
                                                ctx.copy_text(text);
                                            }
                                        }
                                    }
                                }
                            }
                            SshEvent::ExitStatus(code) => {
                                tab.logs.push(format!("Process exited with status {code}."));
                            }
                            SshEvent::Error(err) => {
                                tab.state.on_disconnected();
                                if !tab.is_guest {
                                    teardown_tab_share(
                                        tab.id,
                                        &mut tab.share_host,
                                        &mut tab.share_starting,
                                        &mut self.pending_join_requests,
                                    );
                                }
                                tab.logs.push(format!("Error: {err}"));
                                let err_label = if tab.is_guest {
                                    t!("mp_error_label")
                                } else {
                                    t!("term_ssh_error")
                                };
                                tab.terminal.feed_bytes(
                                    format!("\r\n\x1b[31m[{}] {err}\x1b[0m\r\n", &*err_label)
                                        .as_bytes(),
                                );
                            }
                            SshEvent::Closed => {
                                tab.state.on_disconnected();
                                if !tab.is_guest {
                                    teardown_tab_share(
                                        tab.id,
                                        &mut tab.share_host,
                                        &mut tab.share_starting,
                                        &mut self.pending_join_requests,
                                    );
                                }
                                tab.logs.push("Session closed.".to_string());
                                tab.terminal.feed_bytes(
                                    format!(
                                        "\r\n\x1b[33m[{}]\x1b[0m\r\n",
                                        &*t!("term_session_closed")
                                    )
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
                                    show_secret: false,
                                    reply,
                                });
                            }
                        }
                    }
                }
                SessionTransport::Serial {
                    session, cmd_rx, ..
                } => {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            SshCommand::Data(bytes) => session.send_bytes(bytes),
                            SshCommand::Close => session.close(),
                            SshCommand::Resize { .. } => {}
                        }
                    }
                    while let Ok(evt) = session.evt_rx.try_recv() {
                        match evt {
                            SerialEvent::Connected => {
                                tab.state.on_connected();
                                tab.logs.push("Serial port opened.".to_string());
                            }
                            SerialEvent::Output(bytes) => {
                                crate::core::multiplayer::push_ring_capped(
                                    &mut tab.raw_history,
                                    &bytes,
                                    64 * 1024,
                                );
                                if let Some(host) = &tab.share_host {
                                    host.broadcast_output(&bytes);
                                }
                                tab.state.on_connected();
                                tab.terminal.feed_bytes(&bytes);
                                for term_evt in tab.terminal.drain_events() {
                                    match term_evt {
                                        TermEvent::PtyWrite(reply) => {
                                            session.send_bytes(reply.into_bytes());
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
                            SerialEvent::Error(err) => {
                                tab.state.on_disconnected();
                                teardown_tab_share(
                                    tab.id,
                                    &mut tab.share_host,
                                    &mut tab.share_starting,
                                    &mut self.pending_join_requests,
                                );
                                tab.logs.push(format!("Error: {err}"));
                                tab.terminal.feed_bytes(
                                    format!("\r\n\x1b[31m[Serial] {err}\x1b[0m\r\n").as_bytes(),
                                );
                            }
                            SerialEvent::Closed => {
                                tab.state.on_disconnected();
                                teardown_tab_share(
                                    tab.id,
                                    &mut tab.share_host,
                                    &mut tab.share_starting,
                                    &mut self.pending_join_requests,
                                );
                            }
                        }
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

    fn persist_app_settings(&self) {
        if let Err(err) = save_app_settings(&self.settings_path, &self.app_settings) {
            tracing::error!(error = %err, "Failed to persist app settings");
        }
    }

    fn handle_host_action(&mut self, action: HostGridAction, ctx: &egui::Context) {
        match action {
            HostGridAction::Connect(host) => self.connect_host(host, ctx),
            HostGridAction::OpenSftp(host) => self.open_host_in_sftp(host, ctx),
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
                self.modal = Some(HostModalState::from_host(&host, &self.vault));
                self.panel_open = true;
            }
            HostGridAction::DeleteHost(id) => {
                self.pending_delete_host_id = Some(id);
            }
            HostGridAction::ReorderHost { host_id, target } => {
                sort_hosts(&mut self.vault.hosts, self.sort_mode);
                let position = |id| self.vault.hosts.iter().position(|h| h.id == id);
                if let (Some(old), Some(new)) = (position(host_id), position(target)) {
                    let group_id = self.vault.hosts[new].group_id;
                    let mut host = self.vault.hosts.remove(old);
                    if host.group_id != group_id {
                        host.group_id = group_id;
                        host.updated_at = Utc::now();
                    }
                    self.vault.hosts.insert(new, host);
                    self.sort_mode = HostSortMode::Custom;
                    self.app_settings.host_sort_mode = HostSortMode::Custom;
                    self.persist_app_settings();
                    self.persist_vault(Some(ctx));
                }
            }
            HostGridAction::ImportSshConfig => {
                if import_ssh_config_into_vault(&mut self.vault) > 0 {
                    self.persist_vault(Some(ctx));
                    self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                }
            }
            HostGridAction::ImportCsv => self.csv_import = Some(CsvImportDialog::default()),
            HostGridAction::ImportGhost(host) => {
                self.vault.hosts.push(host);
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
            }
            HostGridAction::OpenSerial => {
                self.modal = None;
                self.panel_open = false;
                self.serial_modal = Some(SerialModalState::open_with_scan());
                self.serial_panel_open = true;
            }
            HostGridAction::None => {}
        }
    }
}

/// Edge-resize support for the frameless window.
fn handle_window_resize(ctx: &egui::Context) {
    if theme::NATIVE_CONTROLS || ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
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

fn teardown_tab_share(
    tab_id: Uuid,
    share_host: &mut Option<crate::core::multiplayer::ShareHost>,
    share_starting: &mut bool,
    pending_join_requests: &mut std::collections::VecDeque<crate::core::multiplayer::JoinRequest>,
) {
    if let Some(host) = share_host.take() {
        host.stop();
    }
    *share_starting = false;
    pending_join_requests.retain(|r| r.tab_id != tab_id);
}

fn placeholder(ui: &mut egui::Ui, text: &str) {
    let rect = ui.max_rect();
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::medium(14.0),
        theme::text_muted(),
    );
}

impl eframe::App for RustmiusApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::bg_base().to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        theme::sync_app_theme(ctx, self.app_settings.theme);
        self.drain_ssh_events(ctx);
        self.drain_share_start_events(ctx);
        self.drain_sftp_events(ctx);
        self.drain_forward_events();
        self.drain_sync_events(ctx);
        while let Ok(uri) = self.ipc_rx.try_recv() {
            self.pending_ipc_uris.push_back(uri);
        }
        if !self.is_locked() {
            while let Some(uri) = self.pending_ipc_uris.pop_front() {
                if let Some(ticket) = crate::core::multiplayer::parse_join_uri(&uri) {
                    if self.app_settings.multiplayer_nickname.is_some() {
                        self.open_shared_tab(ctx, ticket);
                    } else {
                        self.pending_multiplayer
                            .push_back(PendingMultiplayerAction::JoinTicket(ticket));
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }
        paint_backdrop(ctx, ctx.content_rect());

        // ---- Title bar
        let nickname_key = egui::Id::unique("titlebar_share_nickname");
        let gh_saved_name_key = egui::Id::unique("titlebar_share_github_saved_name");
        ctx.data_mut(|d| {
            match &self.app_settings.multiplayer_nickname {
                Some(nick) if !nick.is_empty() => {
                    d.insert_temp(nickname_key, nick.clone());
                }
                _ => d.remove::<String>(nickname_key),
            }
            match &self.app_settings.multiplayer_github {
                Some(gh) if !gh.is_empty() => {
                    d.insert_temp(gh_saved_name_key, gh.clone());
                }
                _ => d.remove::<String>(gh_saved_name_key),
            }
        });
        for t in &self.tabs {
            let can_share_key = egui::Id::unique(("titlebar_can_share_tab", t.id));
            let is_sharing_key = egui::Id::unique(("titlebar_is_sharing_tab", t.id));
            ctx.data_mut(|d| {
                d.insert_temp(can_share_key, !t.is_guest);
                d.insert_temp(is_sharing_key, t.share_host.is_some());
            });
            let peers_key = egui::Id::unique(("titlebar_share_peers", t.id));
            let guest_host_key = egui::Id::unique(("titlebar_guest_host", t.id));
            let guest_my_mode_key = egui::Id::unique(("titlebar_guest_my_mode", t.id));
            if t.is_guest {
                let room = t
                    .guest_room_state
                    .as_ref()
                    .and_then(|rs| rs.lock().unwrap_or_else(|e| e.into_inner()).clone());
                #[allow(clippy::type_complexity)]
                let (guest_host, peers, guest_my_mode_rw): (
                    Option<(String, Option<String>)>,
                    Vec<(Uuid, String, Option<String>, bool)>,
                    bool,
                ) = match room {
                    Some(rs) => {
                        let host = (!rs.host_nickname.is_empty())
                            .then_some((rs.host_nickname, rs.host_github));
                        (
                            host,
                            rs.peers
                                .into_iter()
                                .map(|p| {
                                    (
                                        p.id,
                                        p.nickname,
                                        p.github_username,
                                        p.mode == crate::core::multiplayer::ShareMode::Rw,
                                    )
                                })
                                .collect(),
                            rs.my_mode == crate::core::multiplayer::ShareMode::Rw,
                        )
                    }
                    None => (None, Vec::new(), false),
                };
                ctx.data_mut(|d| {
                    d.insert_temp(guest_host_key, guest_host);
                    d.insert_temp(peers_key, peers);
                    d.insert_temp(guest_my_mode_key, guest_my_mode_rw);
                });
            } else {
                let peers: Vec<(Uuid, String, Option<String>, bool)> = t
                    .share_host
                    .as_ref()
                    .map(|h| {
                        h.peers()
                            .into_iter()
                            .map(|p| {
                                (
                                    p.id,
                                    p.nickname,
                                    p.github_username,
                                    p.mode == crate::core::multiplayer::ShareMode::Rw,
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                ctx.data_mut(|d| {
                    d.remove::<Option<(String, Option<String>)>>(guest_host_key);
                    d.remove::<bool>(guest_my_mode_key);
                    d.insert_temp(peers_key, peers);
                });
            }
            if let Some(h) = &t.share_host {
                let mode_key = egui::Id::unique(("titlebar_share_mode_rw", t.id));
                let is_rw = h.default_mode() == crate::core::multiplayer::ShareMode::Rw;
                ctx.data_mut(|d| {
                    d.insert_temp(mode_key, is_rw);
                });
            }
        }
        let split = self.split_shown();
        let mut tb_action = TitlebarAction::None;
        egui::Panel::top("titlebar")
            .exact_size(theme::TITLEBAR_H)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let views: Vec<SessionTabView> = self
                    .tabs
                    .iter()
                    .map(|t| SessionTabView {
                        id: t.id,
                        os: t.os,
                        is_serial: t.is_serial(),
                        title: &t.title,
                        is_sharing: t.share_host.is_some(),
                        peer_count: t.share_host.as_ref().map_or(0, |h| h.peers().len()),
                        is_connected: t.state.is_connected(),
                        can_repeat: t.reconnect_to.is_some(),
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
                    split.is_some(),
                );
            });

        if self.is_locked() {
            self.titlebar_menu_open = false;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    if matches!(self.vault_gate, VaultGate::Open) {
                        self.render_unlock_screen(ui, ctx);
                    } else {
                        self.render_vault_gate(ui, ctx);
                    }
                });
            handle_window_resize(ctx);
            return;
        }
        if let Some(shortcut) = ctx.input_mut(shortcuts::take_shortcut) {
            self.handle_shortcut(shortcut, ctx);
        }
        match tb_action {
            TitlebarAction::Select(ActiveTab::Settings) => self.settings_modal.open = true,
            TitlebarAction::Select(tab) => self.active = tab,
            TitlebarAction::CloseSession(id) => self.close_session(id),
            TitlebarAction::FindText => self.handle_shortcut(Shortcut::FindText, ctx),
            TitlebarAction::Split(with) => self.split_screen(with, ctx),
            TitlebarAction::CopyShareLink(id) => {
                if self
                    .tabs
                    .iter()
                    .any(|t| t.id == id && t.state.is_connected() && !t.is_guest)
                {
                    if self.app_settings.multiplayer_nickname.is_some() {
                        self.copy_share_link(ctx, id);
                    } else {
                        self.pending_multiplayer
                            .push_back(PendingMultiplayerAction::HostCopyLink(id));
                    }
                }
            }
            TitlebarAction::SaveGithubUsername(gh) => {
                self.app_settings.multiplayer_github = if gh.is_empty() {
                    None
                } else {
                    Some(gh.clone())
                };
                if self.app_settings.multiplayer_nickname.is_none() && !gh.is_empty() {
                    self.app_settings.multiplayer_nickname = Some(gh);
                }
                if let Err(e) = save_app_settings(&self.settings_path, &self.app_settings) {
                    self.report_write_error("Failed to save settings", e);
                }
            }
            TitlebarAction::SetSessionShareMode(id, is_rw) => {
                let mode = if is_rw {
                    crate::core::multiplayer::ShareMode::Rw
                } else {
                    crate::core::multiplayer::ShareMode::Ro
                };
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
                    && let Some(host) = &mut tab.share_host
                {
                    host.set_default_mode(mode);
                }
            }
            TitlebarAction::SetPeerShareMode(id, peer_id, is_rw) => {
                let mode = if is_rw {
                    crate::core::multiplayer::ShareMode::Rw
                } else {
                    crate::core::multiplayer::ShareMode::Ro
                };
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
                    && let Some(host) = &tab.share_host
                {
                    host.set_peer_mode(peer_id, mode);
                }
            }
            TitlebarAction::KickPeer(id, peer_id) => {
                if let Some(tab) = self.tabs.iter().find(|t| t.id == id)
                    && let Some(host) = &tab.share_host
                {
                    host.kick_peer(peer_id);
                }
            }
            TitlebarAction::StopSharing(id) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    if let Some(host) = tab.share_host.take() {
                        host.stop();
                    }
                    tab.share_starting = false;
                    tab.logs.push(t!("mp_sharing_stopped").into_owned());
                }
            }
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
                    let prev_nav = self.nav;
                    render_sidebar(ui, &mut self.nav, self.app_settings.language);
                    if self.nav != prev_nav {
                        self.panel_open = false;
                        self.keychain_state.panel_mode =
                            crate::ui::views::keychain::KeychainPanelMode::None;
                    }
                });
        }

        // ---- Host editor right panel (smooth slide-in/out)
        let _ = crate::ui::components::side_panel::side_panel_anim_t(
            ctx,
            "keychain_editor_panel",
            !matches!(
                self.keychain_state.panel_mode,
                crate::ui::views::keychain::KeychainPanelMode::None
            ),
        );
        let host_open =
            self.panel_open && self.active == ActiveTab::Vaults && self.nav == NavSection::Hosts;
        let mut panel_action = HostModalAction::None;
        let host_anim_t = crate::ui::components::side_panel::show_animated_side_panel(
            ui,
            "host_editor_panel",
            host_open,
            324.0,
            |ui| {
                if let Some(m) = &mut self.modal {
                    panel_action =
                        render_host_panel(ui, m, &mut self.vault, self.app_settings.language);
                }
            },
        );
        match panel_action {
            HostModalAction::Save(host) => {
                if let Some(existing) = self.vault.hosts.iter_mut().find(|h| h.id == host.id) {
                    *existing = host;
                } else {
                    self.vault.hosts.push(host);
                }
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
                self.panel_open = false;
            }
            HostModalAction::SaveAndConnect(host) => {
                if let Some(existing) = self.vault.hosts.iter_mut().find(|h| h.id == host.id) {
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
        if !self.panel_open && host_anim_t == 0.0 {
            self.modal = None;
        }

        // Right-hand side drawer for Serial port connection
        let serial_open = self.serial_panel_open && !self.panel_open;
        let mut serial_action = SerialModalAction::None;
        let serial_anim_t = crate::ui::components::side_panel::show_animated_side_panel(
            ui,
            "serial_panel",
            serial_open,
            310.0,
            |ui| {
                if let Some(ref mut sm) = self.serial_modal {
                    serial_action = render_serial_panel(ui, sm);
                }
            },
        );
        match serial_action {
            SerialModalAction::None => {}
            SerialModalAction::Close => {
                self.serial_panel_open = false;
            }
            SerialModalAction::Connect(cfg) => {
                self.serial_panel_open = false;
                self.open_serial_session(cfg, ctx);
            }
        }
        if !self.serial_panel_open && serial_anim_t == 0.0 {
            self.serial_modal = None;
        }

        // ---- Main content
        let mut host_action = HostGridAction::None;
        let mut sftp_action = SftpViewAction::None;
        let mut close_tab_id: Option<Uuid> = None;
        let mut reconnect_tab_id: Option<Uuid> = None;
        let mut open_sftp_host: Option<Host> = None;
        let mut open_snippets_nav = false;
        let mut insert_snippet: Option<(Uuid, Uuid)> = None;
        let mut toggle_split_from_bar = false;
        let split = self.split_shown();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| match self.active {
                ActiveTab::Session(id) => {
                    let area = ui.max_rect();
                    let panes = match split {
                        None => vec![(id, area)],
                        Some([left, right]) => {
                            let middle = area.center().x;
                            let gap = 1.0;
                            ui.painter()
                                .vline(middle, area.y_range(), (2.0, theme::DARK_SURFACE));
                            vec![
                                (left, area.with_max_x(middle - gap)),
                                (right, area.with_min_x(middle + gap)),
                            ]
                        }
                    };
                    for (pane, area) in panes {
                        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == pane) else {
                            continue;
                        };
                        let pane_ui = egui::UiBuilder::new().max_rect(area).id_salt(pane);
                        let ui = &mut ui.new_child(pane_ui);
                        let pressed = ui.input(|i| {
                            i.pointer.any_pressed()
                                && i.pointer.interact_pos().is_some_and(|p| area.contains(p))
                        });
                        if pressed {
                            self.active = ActiveTab::Session(pane);
                        }
                        if tab.state.shows_terminal() {
                            if tab.state == TabConnectionState::Disconnected
                                && tab.reconnect_to.is_some()
                            {
                                match render_disconnected_bar(ui, tab.id, &tab.hostname) {
                                    DisconnectedAction::Reconnect => {
                                        reconnect_tab_id = Some(tab.id);
                                    }
                                    DisconnectedAction::Close => close_tab_id = Some(tab.id),
                                    DisconnectedAction::None => {}
                                }
                            }
                            let full_area = ui.available_rect_before_wrap();
                            let bar_rect = egui::Rect::from_min_max(
                                egui::pos2(full_area.left(), (full_area.bottom() - TERM_BAR_H).max(full_area.top())),
                                full_area.max,
                            );
                            let term_rect = egui::Rect::from_min_max(
                                full_area.min,
                                egui::pos2(full_area.right(), bar_rect.top()),
                            );
                            let term_theme = term_theme::by_id(&self.app_settings.terminal_theme);
                            let mut term_ui = ui.new_child(egui::UiBuilder::new().max_rect(term_rect));
                            term_ui.push_id(tab.id, |ui| {
                                let cmd_tx = match &tab.transport {
                                    SessionTransport::Ssh(ssh) => &ssh.cmd_tx,
                                    SessionTransport::Serial { cmd_tx, .. } => cmd_tx,
                                };
                                let guest_read_only = tab.is_guest
                                    && tab
                                        .guest_room_state
                                        .as_ref()
                                        .and_then(|rs| {
                                            rs.lock()
                                                .unwrap_or_else(|e| e.into_inner())
                                                .as_ref()
                                                .map(|r| r.my_mode)
                                        })
                                        .unwrap_or(crate::core::multiplayer::ShareMode::Ro)
                                        == crate::core::multiplayer::ShareMode::Ro;
                                if let Some((cols, rows)) = render_terminal(
                                    ui,
                                    &mut tab.terminal,
                                    cmd_tx,
                                    term_theme,
                                    self.app_settings.text_size,
                                    self.app_settings.copy_on_select,
                                    self.app_settings.bright_bold,
                                    self.app_settings.language,
                                    guest_read_only,
                                    tab.is_guest,
                                    // The search box or snippets popover, when open, keeps the keys.
                                    tab.id == id
                                        && tab.search.is_none()
                                        && self.term_snippets_open != Some(tab.id),
                                ) && let Some(host) = &tab.share_host
                                {
                                    host.broadcast_resize(cols as u32, rows as u32);
                                }
                            });
                            render_search(ui, tab.id, term_rect, &mut tab.terminal, &mut tab.search);
                            match render_terminal_bar(
                                ui,
                                tab.id,
                                bar_rect,
                                term_theme,
                                &tab.title,
                                &tab.hostname,
                                tab.port,
                                tab.state.is_connected(),
                                tab.reconnect_to.is_some(),
                                tab.reconnect_to.is_some() || split.is_some(),
                                split.is_some(),
                                pane == id,
                            ) {
                                TermBarAction::OpenSftp => {
                                    open_sftp_host = tab.reconnect_to.clone();
                                }
                                TermBarAction::OpenSnippets => {
                                    self.active = ActiveTab::Session(tab.id);
                                    if self.term_snippets_open == Some(tab.id) {
                                        self.term_snippets_open = None;
                                    } else {
                                        self.term_snippets_open = Some(tab.id);
                                        self.term_snippets_query.clear();
                                    }
                                }
                                TermBarAction::ToggleFind => {
                                    self.active = ActiveTab::Session(tab.id);
                                    if tab.search.is_some() {
                                        tab.search = None;
                                    } else {
                                        tab.search = Some(TerminalSearch::default());
                                    }
                                }
                                TermBarAction::ToggleSplit => {
                                    self.active = ActiveTab::Session(tab.id);
                                    toggle_split_from_bar = true;
                                }
                                TermBarAction::Reconnect => {
                                    reconnect_tab_id = Some(tab.id);
                                }
                                TermBarAction::None => {}
                            }
                            if self.term_snippets_open == Some(tab.id) {
                                match render_terminal_snippets_popover(
                                    ctx,
                                    tab.id,
                                    term_rect,
                                    &self.vault.snippets,
                                    &mut self.term_snippets_query,
                                ) {
                                    TermSnippetsAction::Insert(snip_id) => {
                                        insert_snippet = Some((snip_id, tab.id));
                                        self.term_snippets_open = None;
                                    }
                                    TermSnippetsAction::Manage => {
                                        self.term_snippets_open = None;
                                        open_snippets_nav = true;
                                    }
                                    TermSnippetsAction::Close => {
                                        self.term_snippets_open = None;
                                    }
                                    TermSnippetsAction::None => {}
                                }
                            }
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
                                tab.is_guest,
                            ) {
                                ConnectingAction::Close => close_tab_id = Some(tab.id),
                                ConnectingAction::ToggleLogs => tab.show_logs = !tab.show_logs,
                                ConnectingAction::None => {}
                            }
                        }
                        if split.is_some() && pane == id {
                            let top = area.with_max_y(area.top() + 2.0);
                            ui.painter().rect_filled(top, 0.0, theme::accent());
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
                ActiveTab::Settings => placeholder(
                    ui,
                    &format!("{} — {}", &*t!("menu_settings"), &*t!("coming_soon")),
                ),
                ActiveTab::Vaults => match self.nav {
                    NavSection::Hosts => {
                        let prev_sort_mode = self.sort_mode;
                        host_action = render_host_grid(
                            ui,
                            &self.vault,
                            &self.ghost_hosts,
                            self.modal.as_ref().and_then(|m| m.editing_id),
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
                            self.persist_app_settings();
                        }
                    }
                    NavSection::Keychain => {
                        let kc_action = crate::ui::views::keychain::render_keychain_view(
                            ui,
                            &self.vault.keys,
                            &mut self.keychain_state,
                        );
                        match kc_action {
                            crate::ui::views::keychain::KeychainAction::None => {}
                            crate::ui::views::keychain::KeychainAction::Generate {
                                label,
                                key_type,
                                ecdsa_bits,
                                rsa_bits,
                                passphrase,
                                save_passphrase,
                            } => match crate::storage::keychain::generate_ssh_key(
                                label,
                                key_type,
                                ecdsa_bits,
                                rsa_bits,
                                passphrase.as_deref(),
                                save_passphrase,
                            ) {
                                Ok(entry) => {
                                    let id = entry.id;
                                    self.vault.keys.push(entry);
                                    self.keychain_state.selected_key_id = Some(id);
                                    self.keychain_state.panel_mode =
                                        crate::ui::views::keychain::KeychainPanelMode::None;
                                    self.persist_vault(Some(ctx));
                                }
                                Err(err) => {
                                    if let crate::ui::views::keychain::KeychainPanelMode::GenerateKey(
                                        ref mut form,
                                    ) = self.keychain_state.panel_mode
                                    {
                                        form.error = Some(format!("{err:#}"));
                                    }
                                }
                            },
                            crate::ui::views::keychain::KeychainAction::Import {
                                label,
                                private_key_pem,
                                passphrase,
                                save_passphrase,
                            } => match crate::storage::keychain::import_ssh_key_pem(
                                label,
                                &private_key_pem,
                                passphrase.as_deref(),
                                save_passphrase,
                            ) {
                                Ok(entry) => {
                                    let id = entry.id;
                                    self.vault.keys.push(entry);
                                    self.keychain_state.selected_key_id = Some(id);
                                    self.keychain_state.panel_mode =
                                        crate::ui::views::keychain::KeychainPanelMode::None;
                                    self.persist_vault(Some(ctx));
                                }
                                Err(err) => {
                                    if let crate::ui::views::keychain::KeychainPanelMode::ImportKey(
                                        ref mut form,
                                    ) = self.keychain_state.panel_mode
                                    {
                                        form.error = Some(format!("{err:#}"));
                                    }
                                }
                            },
                            crate::ui::views::keychain::KeychainAction::Rename { id, label } => {
                                if let Some(entry) = self.vault.keys.iter_mut().find(|k| k.id == id)
                                {
                                    entry.label = label.trim().to_string();
                                    entry.updated_at = chrono::Utc::now();
                                    self.persist_vault(Some(ctx));
                                }
                            }
                            crate::ui::views::keychain::KeychainAction::Delete(id) => {
                                self.vault.keys.retain(|k| k.id != id);
                                self.vault.deleted_keys.insert(id, chrono::Utc::now());
                                if self.keychain_state.selected_key_id == Some(id) {
                                    self.keychain_state.selected_key_id = None;
                                }
                                self.persist_vault(Some(ctx));
                            }
                            crate::ui::views::keychain::KeychainAction::CopyPublicKey(pub_key) => {
                                ctx.copy_text(pub_key);
                            }
                        }
                    }
                    NavSection::PortForwarding => self.render_forwards(ui, ctx),
                    NavSection::Snippets => self.render_snippets(ui, ctx),
                    NavSection::KnownHosts => {
                        self.render_known_hosts_view(ui, ctx);
                    }
                    NavSection::Logs => placeholder(
                        ui,
                        &format!("{} — {}", &*t!("nav_logs"), &*t!("coming_soon")),
                    ),
                },
            });
        self.handle_host_action(host_action, ctx);
        self.handle_sftp_action(sftp_action, ctx);
        if let Some(host) = open_sftp_host {
            self.open_host_in_sftp(host, ctx);
        }
        if let Some((snip_id, tab_id)) = insert_snippet {
            self.send_snippet(snip_id, tab_id, false);
        }
        if open_snippets_nav {
            self.active = ActiveTab::Vaults;
            self.nav = NavSection::Snippets;
        }
        if toggle_split_from_bar {
            let with = if self.split_shown().is_some() {
                SplitWith::Nothing
            } else {
                SplitWith::New
            };
            self.split_screen(with, ctx);
        }
        if let Some(id) = reconnect_tab_id {
            self.reconnect_session(id, ctx);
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
        self.render_nickname_modal(ctx);
        self.render_delete_host_modal(ctx);
        self.render_csv_import_modal(ctx);
        while let Ok(req) = self.join_req_rx.try_recv() {
            self.pending_join_requests.push_back(req);
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.render_join_request_modal(ctx);
        self.handle_sync_action(sync_action, ctx);
        handle_window_resize(ctx);
    }

    #[cfg(not(target_os = "macos"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown_on_exit();
    }

    #[cfg(target_os = "macos")]
    fn on_exit(&mut self) {
        self.shutdown_on_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::modals::PendingHostKey;
    use super::quick_connect::parse_quick_connect;
    use super::{TabConnectionState, resolve_startup_paths};
    use crate::core::ssh::{HostKeyDecision, HostKeyPrompt};
    use crate::storage::AuthMethod;
    use crate::storage::gist_sync::{SyncConfig, load_sync_config, save_sync_config};
    use crate::storage::known_hosts::HostKeyCheckResult;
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
            host.jump,
            crate::storage::jump::from_config_value("bastion.example.com")
        );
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

    #[test]
    fn teardown_tab_share_purges_only_matching_join_requests_and_clears_starting() {
        let tab1 = Uuid::new_v4();
        let tab2 = Uuid::new_v4();
        let (tx1, mut rx1) = tokio::sync::oneshot::channel();
        let (tx2, mut rx2) = tokio::sync::oneshot::channel();
        let mut pending = VecDeque::new();
        pending.push_back(crate::core::multiplayer::JoinRequest {
            tab_id: tab1,
            session_title: "tab1".into(),
            nickname: "Alice".into(),
            github_username: None,
            reply: tx1,
        });
        pending.push_back(crate::core::multiplayer::JoinRequest {
            tab_id: tab2,
            session_title: "tab2".into(),
            nickname: "Bob".into(),
            github_username: None,
            reply: tx2,
        });
        let mut share_host = None;
        let mut share_starting = true;

        super::teardown_tab_share(tab1, &mut share_host, &mut share_starting, &mut pending);

        assert!(!share_starting);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending.front().unwrap().tab_id, tab2);
        assert!(matches!(
            rx1.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed)
        ));
        assert!(matches!(
            rx2.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
    }
}
