//! Custom Termius title bar: hamburger, Vaults/SFTP/session tabs, window controls.

mod share_popover;
mod tabs;

use crate::i18n::Language;
use crate::storage::OsKind;
use crate::ui::components::button::icon_button_at;
use crate::ui::components::popover::{MenuEntry, MenuIcon, render_popover_menu};
use crate::ui::media::icons::{self, IconStyle, fill, regular};
use crate::ui::theme;
use egui::epaint::{Mesh, Shape};
use egui::{
    Align2, CornerRadius, CursorIcon, Painter, PointerButton, Rect, Sense, Ui, ViewportCommand,
    pos2, vec2,
};
use rust_i18n::t;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GistSyncState {
    Disabled,
    Syncing,
    Synced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Vaults,
    Sftp,
    Settings,
    Session(Uuid),
}

/// Second session shown beside the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitWith {
    /// A new one, to the same host.
    New,
    Session(Uuid),
    Nothing,
}

pub enum TitlebarAction {
    None,
    FindText,
    Split(SplitWith),
    Select(ActiveTab),
    CloseSession(Uuid),
    CopyShareLink(Uuid),
    SaveGithubUsername(String),
    SetSessionShareMode(Uuid, bool),
    SetPeerShareMode(Uuid, Uuid, bool),
    KickPeer(Uuid, Uuid),
    StopSharing(Uuid),
}

pub struct SessionTabView<'a> {
    pub id: Uuid,
    pub title: &'a str,
    pub os: OsKind,
    pub is_serial: bool,
    pub is_sharing: bool,
    pub peer_count: usize,
    pub is_connected: bool,
    /// Whether another session to the same host can be opened.
    pub can_repeat: bool,
}

fn paint_gradient(painter: &Painter, rect: Rect) {
    let stops = [
        (0.0, theme::TOPBAR_LEFT),
        (0.5, theme::TOPBAR_MID),
        (1.0, theme::TOPBAR_RIGHT),
    ];
    let mut mesh = Mesh::default();
    for (t, c) in stops {
        let x = rect.left() + rect.width() * t;
        mesh.colored_vertex(pos2(x, rect.top()), c);
        mesh.colored_vertex(pos2(x, rect.bottom()), c);
    }
    for i in 0..(stops.len() as u32 - 1) {
        let b = i * 2;
        mesh.add_triangle(b, b + 1, b + 2);
        mesh.add_triangle(b + 1, b + 3, b + 2);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn render_titlebar(
    ui: &mut Ui,
    active: ActiveTab,
    sessions: &[SessionTabView<'_>],
    menu_open: &mut bool,
    lang: Language,
    gist_sync: GistSyncState,
    split: bool,
) -> TitlebarAction {
    let mut action = TitlebarAction::None;
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    let ctx = ui.ctx().clone();
    paint_gradient(&painter, rect);

    // Window drag / double-click maximize (registered first => lowest priority).
    let drag = ui.interact(
        rect,
        ui.scope_id().with("titlebar_drag"),
        Sense::click_and_drag(),
    );
    if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    // Full screen hides the traffic lights, so their room is given back.
    let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    let left = rect.left()
        + if fullscreen {
            0.0
        } else {
            theme::TITLEBAR_LEFT_INSET
        };
    let cy = rect.center().y;
    let tab_top = cy - 15.0;
    let tab_bot = cy + 15.0;

    // Hamburger menu button
    let ham = Rect::from_center_size(pos2(left + 22.0, cy), vec2(30.0, 30.0));
    if icon_button_at(
        ui,
        &painter,
        ham,
        "tb_menu",
        regular::LIST,
        IconStyle::Regular,
        16.0,
        *menu_open,
        true,
        false,
    )
    .clicked()
    {
        *menu_open = !*menu_open;
    }
    let settings_label = t!("menu_settings");
    // What the menu offers for the session on screen, in the order of its entries.
    let mut offers: Vec<(String, &str, SplitWith)> = Vec::new();
    let current = sessions.iter().find(|s| active == ActiveTab::Session(s.id));
    if let Some(current) = current {
        if split {
            let label = t!("split_close").into_owned();
            offers.push((label, regular::X, SplitWith::Nothing));
        } else {
            if current.can_repeat {
                let label = t!("split_new").into_owned();
                offers.push((label, regular::COLUMNS, SplitWith::New));
            }
            for other in sessions.iter().filter(|s| s.id != current.id).take(8) {
                let title: String = other.title.chars().take(20).collect();
                let label = t!("split_with", title = title).into_owned();
                offers.push((label, regular::COLUMNS, SplitWith::Session(other.id)));
            }
        }
    }
    let find_label = t!("term_find");
    let mut entries = Vec::new();
    if current.is_some() {
        let icon = MenuIcon::Phosphor(regular::SEARCH, IconStyle::Regular);
        entries.push(MenuEntry::item(1, icon, &find_label, false));
        for (i, (label, glyph, _)) in offers.iter().enumerate() {
            let icon = MenuIcon::Phosphor(glyph, IconStyle::Regular);
            entries.push(MenuEntry::item(2 + i, icon, label, false));
        }
        entries.push(MenuEntry::Separator);
    }
    entries.push(MenuEntry::item(
        0,
        MenuIcon::Phosphor(regular::GEAR, IconStyle::Regular),
        &settings_label,
        active == ActiveTab::Settings,
    ));
    let width = if current.is_some() { 280.0 } else { 170.0 };
    if let Some(id) = render_popover_menu(
        ui.ctx(),
        "titlebar_menu_popover",
        ham,
        width,
        menu_open,
        &entries,
    ) {
        action = match id {
            0 => TitlebarAction::Select(ActiveTab::Settings),
            1 => TitlebarAction::FindText,
            n => TitlebarAction::Split(offers[n - 2].2),
        };
    }

    // Vaults tab
    let vaults = Rect::from_min_max(pos2(left + 41.0, tab_top), pos2(left + 183.0, tab_bot));
    let vresp = ui
        .interact(vaults, ui.scope_id().with("tab_vaults"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let vactive = active == ActiveTab::Vaults;
    let vfill = if vactive {
        theme::TOPBAR_TAB_ACTIVE
    } else if vresp.hovered() {
        theme::TOPBAR_TAB_HOVER
    } else {
        theme::TOPBAR_TAB_INACTIVE
    };
    painter.rect_filled(vaults, CornerRadius::same(theme::RADIUS_SM), vfill);
    let vtext = if vactive {
        theme::TOPBAR_TEXT
    } else {
        theme::TOPBAR_MUTED
    };
    icons::paint(
        &painter,
        pos2(left + 55.5, cy),
        fill::VAULT,
        15.0,
        vtext,
        IconStyle::Fill,
    );
    painter.text(
        pos2(left + 72.0, cy),
        Align2::LEFT_CENTER,
        &*t!("tab_vaults"),
        theme::medium(13.0),
        vtext,
    );
    let cloud_center = pos2(vaults.right() - 14.5, cy);
    let cloud_rect = Rect::from_center_size(cloud_center, vec2(18.0, 18.0));
    let cloud_icon = match gist_sync {
        GistSyncState::Disabled => regular::CLOUD_OFF,
        GistSyncState::Syncing => regular::REFRESH,
        GistSyncState::Synced => regular::CLOUD,
    };
    icons::paint(
        &painter,
        cloud_center,
        cloud_icon,
        14.0,
        theme::TOPBAR_MUTED,
        IconStyle::Regular,
    );
    let cloud_tooltip = match (gist_sync, lang) {
        (GistSyncState::Disabled, Language::Fr) => "Synchronisation Gist désactivée",
        (GistSyncState::Disabled, Language::Es) => "Sincronización con Gist desactivada",
        (GistSyncState::Disabled, Language::En) => "Gist sync disabled",
        (GistSyncState::Syncing, Language::Fr) => "Synchronisation Gist en cours…",
        (GistSyncState::Syncing, Language::Es) => "Sincronizando con Gist…",
        (GistSyncState::Syncing, Language::En) => "Syncing with Gist…",
        (GistSyncState::Synced, Language::Fr) => "Synchronisé avec Gist",
        (GistSyncState::Synced, Language::Es) => "Sincronizado con Gist",
        (GistSyncState::Synced, Language::En) => "Synced with Gist",
    };
    ui.interact(
        cloud_rect,
        ui.scope_id().with("vaults_cloud_status"),
        Sense::hover(),
    )
    .on_hover_text(cloud_tooltip);
    if vresp.clicked() {
        action = TitlebarAction::Select(ActiveTab::Vaults);
    }

    // Tabs strip (SFTP + Sessions + "+")
    let share_popover_key = egui::Id::unique("titlebar_share_popover_session");
    let mut open_share_session: Option<Uuid> = ctx.data(|d| d.get_temp::<Uuid>(share_popover_key));
    let (share_anchor, share_toggled_this_frame) = tabs::render_tab_strip(
        ui,
        &painter,
        Rect::from_min_max(pos2(left, rect.top()), rect.max),
        active,
        sessions,
        &mut open_share_session,
        &mut action,
    );

    if !theme::NATIVE_CONTROLS {
        render_window_controls(ui, &painter, rect);
    }

    if let Some((sid, anchor_right, _session_title)) = share_anchor {
        share_popover::render_share_popover(
            &ctx,
            sid,
            anchor_right,
            sessions,
            share_toggled_this_frame,
            &mut open_share_session,
            &mut action,
        );
    }

    match open_share_session {
        Some(sid) => {
            ctx.data_mut(|d| d.insert_temp(share_popover_key, sid));
        }
        None => ctx.data_mut(|d| d.remove::<Uuid>(share_popover_key)),
    }

    action
}

/// Minimize, maximize and close, for platforms where the window has no native frame.
fn render_window_controls(ui: &mut Ui, painter: &Painter, rect: Rect) {
    let ctx = ui.ctx().clone();
    let mut button = |dx: f32, id: &str, glyph: &str, size: f32, close: bool| {
        let r = Rect::from_center_size(pos2(rect.right() - dx, rect.center().y), vec2(32.0, 32.0));
        let style = IconStyle::Regular;
        icon_button_at(ui, painter, r, id, glyph, style, size, false, true, close).clicked()
    };
    if button(91.0, "tb_min", regular::MINUS, 14.0, false) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let glyph = if maximized {
        regular::COPY
    } else {
        regular::SQUARE
    };
    if button(55.0, "tb_max", glyph, 13.0, false) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if button(19.0, "tb_close", regular::X, 14.0, true) {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}
