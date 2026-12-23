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
    share_host: Option<crate::core::multiplayer::ShareHost>,
    share_starting: bool,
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
    pending_delete_host_id: Option<Uuid>,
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
        crate::ui::avatar::store_runtime_handle(&cc.egui_ctx, rt.handle().clone());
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

        let (join_req_tx, join_req_rx) = tokio::sync::mpsc::unbounded_channel();
        let (share_start_tx, share_start_rx) = tokio::sync::mpsc::unbounded_channel();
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
            pending_delete_host_id: None,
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
        if initial_pull {
            app.spawn_pull(cc.egui_ctx.clone());
        }
        if let Some(gh) = &app.app_settings.multiplayer_github {
            cc.egui_ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique("titlebar_share_github_input"), gh.clone());
            });
        }
        for arg in std::env::args().skip(1) {
            if let Some(ticket) = crate::core::multiplayer::parse_join_uri(&arg) {
                if app.sync_locked {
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
            share_host: None,
            share_starting: false,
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
        let nickname = front.nickname.clone();
        let github_username = front.github_username.clone();
        let session_title = front.session_title.clone();
        let mut decision: Option<bool> = None;

        // Dim backdrop
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("join_request_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_black_alpha(140),
                );
            });

        egui::Area::new(egui::Id::unique("join_request_modal"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(0x23, 0x26, 0x31))
                    .stroke(egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgb(0x36, 0x3A, 0x48),
                    ))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(18));
                frame.show(ui, |ui| {
                    ui.set_width(340.0);

                    // Header
                    ui.horizontal(|ui| {
                        let (icon_r, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        crate::ui::icons::paint(
                            ui.painter(),
                            icon_r.center(),
                            crate::ui::icons::regular::SHARE_FAT,
                            14.0,
                            theme::TOPBAR_MUTED,
                            crate::ui::icons::IconStyle::Regular,
                        );
                        ui.label(
                            egui::RichText::new(&*t!("mp_join_request"))
                                .font(theme::medium(14.0))
                                .color(theme::TOPBAR_TEXT),
                        );
                    });

                    ui.add_space(12.0);
                    let div_y = ui.cursor().top();
                    let div_rect = egui::Rect::from_min_max(
                        egui::pos2(ui.max_rect().left(), div_y),
                        egui::pos2(ui.max_rect().right(), div_y + 1.0),
                    );
                    ui.painter().rect_filled(
                        div_rect,
                        egui::CornerRadius::ZERO,
                        egui::Color32::from_rgb(0x32, 0x36, 0x43),
                    );
                    ui.add_space(14.0);

                    // Participant row: avatar + nickname + session title
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (av_r, _) =
                            ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::hover());
                        if let Some(gh) = &github_username {
                            crate::ui::avatar::paint_github_avatar(
                                ui,
                                av_r,
                                egui::CornerRadius::same(10),
                                gh,
                                &nickname,
                                theme::medium(18.0),
                            );
                        } else {
                            crate::ui::avatar::paint_avatar_fallback(
                                ui,
                                av_r,
                                egui::CornerRadius::same(10),
                                &nickname,
                                theme::medium(18.0),
                            );
                        }

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                egui::RichText::new(&nickname)
                                    .font(theme::medium(15.0))
                                    .color(theme::TOPBAR_TEXT),
                            );
                            ui.label(
                                egui::RichText::new(&session_title)
                                    .font(theme::medium(12.0))
                                    .color(theme::TOPBAR_MUTED),
                            );
                        });
                    });

                    ui.add_space(18.0);

                    // Action buttons
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let (ar, aresp) =
                            ui.allocate_exact_size(egui::vec2(88.0, 32.0), egui::Sense::click());
                        let aresp = aresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let abg = if aresp.hovered() {
                            egui::Color32::from_rgb(0x15, 0x80, 0x3D)
                        } else {
                            egui::Color32::from_rgb(0x16, 0xA3, 0x4A)
                        };
                        ui.painter()
                            .rect_filled(ar, egui::CornerRadius::same(7), abg);
                        ui.painter().text(
                            ar.center(),
                            egui::Align2::CENTER_CENTER,
                            &*t!("mp_accept"),
                            theme::medium(13.0),
                            egui::Color32::WHITE,
                        );
                        if aresp.clicked() {
                            decision = Some(true);
                        }

                        let (rr, rresp) =
                            ui.allocate_exact_size(egui::vec2(88.0, 32.0), egui::Sense::click());
                        let rresp = rresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let rbg = if rresp.hovered() {
                            egui::Color32::from_rgb(0x3A, 0x3F, 0x4E)
                        } else {
                            egui::Color32::from_rgb(0x2E, 0x32, 0x3F)
                        };
                        ui.painter()
                            .rect_filled(rr, egui::CornerRadius::same(7), rbg);
                        ui.painter().rect_stroke(
                            rr,
                            egui::CornerRadius::same(7),
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(0x45, 0x4A, 0x5C)),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            rr.center(),
                            egui::Align2::CENTER_CENTER,
                            &*t!("mp_reject"),
                            theme::medium(13.0),
                            theme::TOPBAR_TEXT,
                        );
                        if rresp.clicked() {
                            decision = Some(false);
                        }
                    });
                });
            });

        if let Some(accepted) = decision
            && let Some(req) = self.pending_join_requests.pop_front()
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

        egui::Area::new(egui::Id::unique("host_delete_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let screen = ctx.content_rect();
                ui.painter()
                    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(110));
            });

        let mut close_modal = false;
        let mut confirm_delete = false;
        egui::Window::new(&*t!("host_delete_title"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(320.0, 0.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                let msg = t!("host_delete_desc").replace("{name}", &host_name);
                ui.label(
                    egui::RichText::new(msg)
                        .size(13.0)
                        .color(theme::TEXT_SIDEBAR),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let delete_btn = egui::Button::new(
                            egui::RichText::new(&*t!("ctx_delete"))
                                .color(egui::Color32::WHITE)
                                .strong(),
                        )
                        .fill(egui::Color32::from_rgb(0xC6, 0x28, 0x28))
                        .corner_radius(egui::CornerRadius::same(6));
                        if ui.add(delete_btn).clicked() {
                            confirm_delete = true;
                            close_modal = true;
                        }
                        if ui.button(&*t!("host_delete_cancel")).clicked() {
                            close_modal = true;
                        }
                    });
                });
            });

        if confirm_delete {
            self.vault.hosts.retain(|h| h.id != delete_id);
            self.vault.deleted_hosts.insert(delete_id, Utc::now());
            self.persist_vault(Some(ctx));
            self.ghost_hosts = find_unimported_ssh_hosts(&self.vault);
        }
        if close_modal || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.pending_delete_host_id = None;
        }
    }

    fn render_nickname_modal(&mut self, ctx: &egui::Context) {
        if self.pending_multiplayer.is_empty() {
            return;
        }
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new(&*t!("mp_nickname_modal_title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(&*t!("mp_nickname_modal_desc"));
                ui.add_space(10.0);
                let resp = ui.add_sized(
                    egui::vec2(300.0, 32.0),
                    egui::TextEdit::singleline(&mut self.nickname_input)
                        .hint_text(&*t!("mp_nickname_hint")),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let can_submit = !self.nickname_input.trim().is_empty();
                    if ui
                        .add_enabled(can_submit, egui::Button::new(&*t!("mp_continue")))
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button(&*t!("mp_cancel")).clicked() {
                        cancel = true;
                    }
                });
            });

        if cancel {
            self.pending_multiplayer.clear();
            return;
        }
        if submit {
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
            raw_history: Vec::new(),
            is_guest: true,
            guest_room_state: Some(room_state),
        });
        self.active = ActiveTab::Session(id);
    }

    fn close_session(&mut self, id: Uuid) {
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
                self.active = self
                    .tabs
                    .last()
                    .map(|t| ActiveTab::Session(t.id))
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
                self.pending_delete_host_id = Some(id);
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
        self.drain_share_start_events(ctx);
        self.drain_sftp_events(ctx);
        self.drain_sync_events(ctx);
        while let Ok(uri) = self.ipc_rx.try_recv() {
            self.pending_ipc_uris.push_back(uri);
        }
        if !self.sync_locked {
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
        let sessions: Vec<(Uuid, OsKind, bool, String, bool, usize, bool)> = self
            .tabs
            .iter()
            .map(|t| {
                let is_sharing = t.share_host.is_some();
                let peer_count = t.share_host.as_ref().map(|h| h.peers().len()).unwrap_or(0);
                (
                    t.id,
                    t.os,
                    t.is_serial(),
                    t.title.clone(),
                    is_sharing,
                    peer_count,
                    t.state.is_connected(),
                )
            })
            .collect();
        let mut tb_action = TitlebarAction::None;
        egui::Panel::top("titlebar")
            .exact_size(theme::TITLEBAR_H)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let views: Vec<SessionTabView> = sessions
                    .iter()
                    .map(
                        |(id, os, is_serial, t, is_sharing, peer_count, is_connected)| {
                            SessionTabView {
                                id: *id,
                                os: *os,
                                is_serial: *is_serial,
                                title: t,
                                is_sharing: *is_sharing,
                                peer_count: *peer_count,
                                is_connected: *is_connected,
                            }
                        },
                    )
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
                                    self.app_settings.text_size,
                                    self.app_settings.copy_on_select,
                                    self.app_settings.bright_bold,
                                    self.app_settings.language,
                                    guest_read_only,
                                    tab.is_guest,
                                ) && let Some(host) = &tab.share_host
                                {
                                    host.broadcast_resize(cols as u32, rows as u32);
                                }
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
                                tab.is_guest,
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
        self.render_nickname_modal(ctx);
        self.render_delete_host_modal(ctx);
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
