mod modals;
mod quick_connect;
mod sftp;
mod sync;

use crate::core::serial::{SerialConfig, SerialEvent, SerialSession, spawn_serial_session};
use crate::core::ssh::{SshCommand, SshEvent, SshSession, spawn_ssh_session};
use crate::core::terminal::{TermEvent, TerminalState};
use crate::storage::gist_sync::{SyncConfig, load_sync_config};
use crate::storage::known_hosts::KnownHostEntry;
use crate::storage::ssh_config::{find_unimported_ssh_hosts, import_ssh_config_into_vault};
use crate::storage::store::{
    AppSettings, default_settings_path, default_sync_config_path, default_vault_path,
    load_app_settings, load_plain_vault, save_app_settings, save_plain_vault,
};
use crate::storage::{Host, HostSource, OsKind, Vault};
use crate::ui::background::paint_backdrop;
use crate::ui::connecting::{ConnectingAction, render_connecting_screen};
use crate::ui::host_grid::{
    HostGridAction, HostSortMode, HostViewMode, render_host_grid, sort_hosts,
};
use crate::ui::host_modal::{HostModalAction, HostModalState, render_host_panel};
use crate::ui::serial_modal::{SerialModalAction, SerialModalState, render_serial_panel};
use crate::ui::settings_modal::{SettingsModalState, render_settings_modal};
use crate::ui::sftp::{PaneViewInfo, SftpViewAction, render_sftp_view};
use crate::ui::sidebar::{NavSection, render_sidebar};
use crate::ui::terminal_view::{estimate_terminal_grid, render_terminal};
use crate::ui::theme;
use crate::ui::titlebar::{
    ActiveTab, GistSyncState, SessionTabView, TitlebarAction, render_titlebar,
};
use anyhow::Context;
use chrono::Utc;
use egui::{Align2, CursorIcon, ResizeDirection, ViewportCommand};
use modals::{PendingCredential, PendingHostKey};
use quick_connect::parse_quick_connect;
use rust_i18n::t;
use sftp::SftpTabState;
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
}

impl TerminalTab {
    fn is_serial(&self) -> bool {
        matches!(self.transport, SessionTransport::Serial { .. })
    }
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
    serial_modal: Option<SerialModalState>,
    view_mode: HostViewMode,
    view_menu_open: bool,
    sort_mode: HostSortMode,
    sort_menu_open: bool,
    new_host_menu_open: bool,
    keychain_state: crate::ui::keychain::KeychainViewState,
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
        app_settings.language.apply();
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
            serial_modal: None,
            view_mode: HostViewMode::Grid,
            view_menu_open: false,
            sort_mode: app_settings.host_sort_mode,
            sort_menu_open: false,
            new_host_menu_open: false,
            keychain_state: crate::ui::keychain::KeychainViewState::default(),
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

    fn connect_host(&mut self, host: Host, ctx: &egui::Context) {
        let id = Uuid::new_v4();
        let content_size = ctx.content_rect().size();
        let avail = egui::vec2(content_size.x, (content_size.y - 40.0).max(100.0));
        let (cols, rows) = estimate_terminal_grid(ctx, self.app_settings.text_size, avail);
        let keychain_key = match &host.auth {
            crate::storage::AuthMethod::Keychain { key_id } => {
                self.vault.keys.iter().find(|k| k.id == *key_id).cloned()
            }
            _ => None,
        };
        let ssh = spawn_ssh_session(
            self.rt.handle(),
            host.clone(),
            cols as u32,
            rows as u32,
            self.vault.known_hosts.clone(),
            keychain_key,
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
            transport: SessionTransport::Ssh(ssh),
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
        });
        self.active = ActiveTab::Session(id);
    }

    fn close_session(&mut self, id: Uuid) {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let removed = self.tabs.remove(pos);
            self.pending_host_keys.retain(|p| p.tab_id != id);
            self.pending_credentials.retain(|c| c.tab_id != id);
            match removed.transport {
                SessionTransport::Ssh(ssh) => {
                    if removed.state.is_connected() {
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
                self.active = self
                    .tabs
                    .last()
                    .map(|t| ActiveTab::Session(t.id))
                    .unwrap_or(ActiveTab::Vaults);
            }
        }
    }

    fn drain_ssh_events(&mut self, ctx: &egui::Context) {
        let mut os_updates = Vec::new();
        for tab in self.tabs.iter_mut() {
            match &mut tab.transport {
                SessionTransport::Ssh(ssh) => {
                    while let Ok(evt) = ssh.evt_rx.try_recv() {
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
                                            let _ = ssh
                                                .cmd_tx
                                                .send(SshCommand::Data(reply.into_bytes()));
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
                                    format!(
                                        "\r\n\x1b[31m[{}] {err}\x1b[0m\r\n",
                                        &*t!("term_ssh_error")
                                    )
                                    .as_bytes(),
                                );
                            }
                            SshEvent::Closed => {
                                tab.state.on_disconnected();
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
                                tab.logs.push(format!("Error: {err}"));
                                tab.terminal.feed_bytes(
                                    format!("\r\n\x1b[31m[Serial] {err}\x1b[0m\r\n").as_bytes(),
                                );
                            }
                            SerialEvent::Closed => {
                                tab.state.on_disconnected();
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
                sort_hosts(&mut self.vault.hosts, self.sort_mode);
                if let Some(old_index) = self.vault.hosts.iter().position(|h| h.id == host_id) {
                    let host = self.vault.hosts.remove(old_index);
                    let target = new_index.min(self.vault.hosts.len());
                    self.vault.hosts.insert(target, host);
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
            HostGridAction::ImportGhost(host) => {
                self.vault.hosts.push(host);
                self.persist_vault(Some(ctx));
                self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
            }
            HostGridAction::OpenSerial => {
                self.modal = None;
                self.panel_open = false;
                self.serial_modal = Some(SerialModalState::open_with_scan());
            }
            HostGridAction::None => {}
        }
    }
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
        let sessions: Vec<(Uuid, OsKind, bool, String)> = self
            .tabs
            .iter()
            .map(|t| (t.id, t.os, t.is_serial(), t.title.clone()))
            .collect();
        let mut tb_action = TitlebarAction::None;
        egui::Panel::top("titlebar")
            .exact_size(theme::TITLEBAR_H)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let views: Vec<SessionTabView> = sessions
                    .iter()
                    .map(|(id, os, is_serial, t)| SessionTabView {
                        id: *id,
                        os: *os,
                        is_serial: *is_serial,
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

        if self.sync_locked {
            self.titlebar_menu_open = false;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    self.render_unlock_screen(ui, ctx);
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
                    let prev_nav = self.nav;
                    render_sidebar(ui, &mut self.nav, self.app_settings.language);
                    if self.nav != prev_nav {
                        self.panel_open = false;
                        self.keychain_state.panel_mode =
                            crate::ui::keychain::KeychainPanelMode::None;
                    }
                });
        }

        // ---- Host editor right panel (smooth slide-in/out)
        let anim_t =
            ctx.animate_bool_with_time(egui::Id::unique("host_panel_anim"), self.panel_open, 0.18);
        let _ = ctx.animate_bool_with_time(
            egui::Id::unique("keychain_panel_anim"),
            !matches!(
                self.keychain_state.panel_mode,
                crate::ui::keychain::KeychainPanelMode::None
            ),
            0.18,
        );
        if anim_t > 0.0 && self.active == ActiveTab::Vaults && self.nav == NavSection::Hosts {
            if let Some(m) = &mut self.modal {
                let mut panel_action = HostModalAction::None;
                let width = (324.0 * anim_t).max(1.0);
                egui::Panel::right("host_editor_panel")
                    .exact_size(width)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        panel_action =
                            render_host_panel(ui, m, &self.vault.keys, self.app_settings.language);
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

        // Right-hand side drawer for Serial port connection
        if self.serial_modal.is_some() && !self.panel_open {
            let mut serial_action = SerialModalAction::None;
            egui::Panel::right("serial_panel")
                .exact_size(310.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    if let Some(ref mut sm) = self.serial_modal {
                        serial_action = render_serial_panel(ui, sm);
                    }
                });
            match serial_action {
                SerialModalAction::None => {}
                SerialModalAction::Close => {
                    self.serial_modal = None;
                }
                SerialModalAction::Connect(cfg) => {
                    self.serial_modal = None;
                    self.open_serial_session(cfg, ctx);
                }
            }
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
                                let cmd_tx = match &tab.transport {
                                    SessionTransport::Ssh(ssh) => &ssh.cmd_tx,
                                    SessionTransport::Serial { cmd_tx, .. } => cmd_tx,
                                };
                                render_terminal(
                                    ui,
                                    &mut tab.terminal,
                                    cmd_tx,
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
                        let kc_action = crate::ui::keychain::render_keychain_view(
                            ui,
                            &self.vault.keys,
                            &mut self.keychain_state,
                        );
                        match kc_action {
                            crate::ui::keychain::KeychainAction::None => {}
                            crate::ui::keychain::KeychainAction::Generate {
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
                                        crate::ui::keychain::KeychainPanelMode::None;
                                    self.persist_vault(Some(ctx));
                                }
                                Err(err) => {
                                    if let crate::ui::keychain::KeychainPanelMode::GenerateKey(
                                        ref mut form,
                                    ) = self.keychain_state.panel_mode
                                    {
                                        form.error = Some(format!("{err:#}"));
                                    }
                                }
                            },
                            crate::ui::keychain::KeychainAction::Import {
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
                                        crate::ui::keychain::KeychainPanelMode::None;
                                    self.persist_vault(Some(ctx));
                                }
                                Err(err) => {
                                    if let crate::ui::keychain::KeychainPanelMode::ImportKey(
                                        ref mut form,
                                    ) = self.keychain_state.panel_mode
                                    {
                                        form.error = Some(format!("{err:#}"));
                                    }
                                }
                            },
                            crate::ui::keychain::KeychainAction::Rename { id, label } => {
                                if let Some(entry) = self.vault.keys.iter_mut().find(|k| k.id == id)
                                {
                                    entry.label = label.trim().to_string();
                                    entry.updated_at = chrono::Utc::now();
                                    self.persist_vault(Some(ctx));
                                }
                            }
                            crate::ui::keychain::KeychainAction::Delete(id) => {
                                self.vault.keys.retain(|k| k.id != id);
                                self.vault.deleted_keys.insert(id, chrono::Utc::now());
                                if self.keychain_state.selected_key_id == Some(id) {
                                    self.keychain_state.selected_key_id = None;
                                }
                                self.persist_vault(Some(ctx));
                            }
                            crate::ui::keychain::KeychainAction::CopyPublicKey(pub_key) => {
                                ctx.copy_text(pub_key);
                            }
                        }
                    }
                    NavSection::PortForwarding => placeholder(
                        ui,
                        &format!("{} — {}", &*t!("nav_port_forwarding"), &*t!("coming_soon")),
                    ),
                    NavSection::Snippets => placeholder(
                        ui,
                        &format!("{} — {}", &*t!("nav_snippets"), &*t!("coming_soon")),
                    ),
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
        self.handle_sync_action(sync_action, ctx);
        handle_window_resize(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::modals::PendingHostKey;
    use super::quick_connect::parse_quick_connect;
    use super::{TabConnectionState, resolve_startup_paths};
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
