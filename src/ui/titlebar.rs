//! Custom Termius title bar: hamburger, Vaults/SFTP/session tabs, window controls.

use crate::i18n::Language;
use crate::storage::OsKind;
use crate::ui::icons::{self, IconStyle, fill, regular};
use crate::ui::os_icons::paint_os_mini_badge;
use crate::ui::popover_menu::{MenuEntry, MenuIcon, render_popover_menu};
use crate::ui::theme;
use egui::epaint::{Mesh, Shape};
use egui::{
    Align2, Color32, CornerRadius, Painter, PointerButton, Rect, Sense, Ui, ViewportCommand, pos2,
    vec2,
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

pub enum TitlebarAction {
    None,
    Select(ActiveTab),
    CloseSession(Uuid),
    CopyShareLink(Uuid),
    SaveGithubUsername(String),
    SetSessionShareMode(Uuid, bool),
    SetPeerShareMode(Uuid, Uuid, bool),
}

pub struct SessionTabView<'a> {
    pub id: Uuid,
    pub title: &'a str,
    pub os: OsKind,
    pub is_serial: bool,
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

fn icon_button(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    id: &str,
    glyph: &str,
    size: f32,
    close: bool,
) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let mut color = theme::TOPBAR_ICON;
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let bg = if close {
            theme::WINDOW_CLOSE_HOVER
        } else {
            theme::TOPBAR_TAB_HOVER
        };
        painter.rect_filled(rect, CornerRadius::same(6), bg);
        color = Color32::WHITE;
    }
    icons::paint(
        painter,
        rect.center(),
        glyph,
        size,
        color,
        IconStyle::Regular,
    );
    resp.clicked()
}

pub fn render_titlebar(
    ui: &mut Ui,
    active: ActiveTab,
    sessions: &[SessionTabView<'_>],
    menu_open: &mut bool,
    lang: Language,
    gist_sync: GistSyncState,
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

    let left = rect.left();
    let right = rect.right();
    let cy = rect.center().y;
    let tab_top = rect.top() + 9.0;
    let tab_bot = rect.top() + 39.0;

    // Hamburger (7px left, 9px top/bottom, 4px gap to Vaults)
    let ham = Rect::from_center_size(pos2(left + 22.0, cy), vec2(30.0, 30.0));
    if icon_button(ui, &painter, ham, "tb_menu", regular::LIST, 16.0, false) {
        *menu_open = !*menu_open;
    }
    let settings_label = t!("menu_settings");
    if let Some(0) = render_popover_menu(
        ui.ctx(),
        "titlebar_menu_popover",
        ham,
        170.0,
        menu_open,
        &[MenuEntry::Item {
            id: 0,
            icon: MenuIcon::Phosphor(regular::GEAR, IconStyle::Regular),
            label: &settings_label,
            selected: active == ActiveTab::Settings,
        }],
    ) {
        action = TitlebarAction::Select(ActiveTab::Settings);
    }

    // Vaults tab
    let vaults = Rect::from_min_max(pos2(left + 41.0, tab_top), pos2(left + 183.0, tab_bot));
    let vresp = ui
        .interact(vaults, ui.scope_id().with("tab_vaults"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let vactive = active == ActiveTab::Vaults;
    let vfill = if vactive {
        theme::TOPBAR_TAB_ACTIVE
    } else if vresp.hovered() {
        theme::TOPBAR_TAB_HOVER
    } else {
        theme::TOPBAR_TAB_INACTIVE
    };
    painter.rect_filled(vaults, CornerRadius::same(6), vfill);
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
        (GistSyncState::Disabled, Language::En) => "Gist sync disabled",
        (GistSyncState::Syncing, Language::Fr) => "Synchronisation Gist en cours…",
        (GistSyncState::Syncing, Language::En) => "Syncing with Gist…",
        (GistSyncState::Synced, Language::Fr) => "Synchronisé avec Gist",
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

    // Generic tab painter (SFTP + sessions) with clipping & horizontal scroll
    let tabs_left = left + 187.0;
    // tb_bell is centered at right - 127.0 with width 32.0 (left edge = right - 143.0).
    let tabs_right_limit = (right - 151.0).max(tabs_left);
    let plus_reserve = 36.0;
    let max_tabs_right = (tabs_right_limit - plus_reserve).max(tabs_left);
    let tabs_clip_rect = Rect::from_min_max(
        pos2(tabs_left, rect.top()),
        pos2(max_tabs_right, rect.bottom()),
    );
    let scroll_id = ui.scope_id().with("titlebar_tabs_scroll_x");
    let mut scroll_x = ctx.data_mut(|d| d.get_temp::<f32>(scroll_id).unwrap_or(0.0));
    if ui.rect_contains_pointer(tabs_clip_rect) {
        let delta = ctx.input(|i| i.smooth_scroll_delta);
        let wheel = if delta.x.abs() > delta.y.abs() {
            delta.x
        } else {
            delta.y
        };
        if wheel != 0.0 {
            scroll_x = (scroll_x - wheel).max(0.0);
        }
    }

    let tab_painter = painter.with_clip_rect(tabs_clip_rect);
    let mut x = tabs_left - scroll_x;
    let mut total_tabs_width = 0.0_f32;
    let share_popover_key = egui::Id::unique("titlebar_share_popover_session");
    let mut open_share_session: Option<Uuid> = ctx.data(|d| d.get_temp::<Uuid>(share_popover_key));
    let mut share_anchor: Option<(Uuid, egui::Pos2, String)> = None;
    let mut share_toggled_this_frame = false;

    let mut tab = |ui: &mut Ui,
                   id: egui::Id,
                   session_id: Option<Uuid>,
                   glyph: &str,
                   os: Option<OsKind>,
                   title: &str,
                   is_active: bool,
                   closable: bool|
     -> (bool, bool, f32) {
        let font = theme::medium(13.0);
        let tw = tab_painter
            .layout_no_wrap(title.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x;
        let width = if closable {
            32.0 + tw + 34.0
        } else {
            32.0 + tw + 15.0
        };
        let r = Rect::from_min_max(pos2(x, tab_top), pos2(x + width, tab_bot));
        let hit_r = r.intersect(tabs_clip_rect);
        let (resp_hovered, resp_clicked) = if hit_r.width() > 0.0 {
            let resp = ui
                .interact(hit_r, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            (resp.hovered(), resp.clicked())
        } else {
            (false, false)
        };
        let bg = if is_active {
            theme::TOPBAR_TAB_ACTIVE
        } else if resp_hovered {
            theme::TOPBAR_TAB_HOVER
        } else {
            theme::TOPBAR_TAB_INACTIVE
        };

        let mut close_clicked = false;
        let mut cresp_hovered = false;
        let cr = Rect::from_center_size(pos2(x + 16.0, cy), vec2(20.0, 20.0));
        if closable && hit_r.width() > 0.0 {
            let hit_cr = cr.intersect(tabs_clip_rect);
            let (hovered, clicked) = if hit_cr.width() > 0.0 {
                let cresp = ui
                    .interact(hit_cr, id.with("close"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                (cresp.hovered(), cresp.clicked())
            } else {
                (false, false)
            };
            cresp_hovered = hovered;
            close_clicked = clicked;
        }

        let show_close = closable && (is_active || resp_hovered || cresp_hovered);

        if hit_r.width() > 0.0 {
            tab_painter.rect_filled(r, CornerRadius::same(6), bg);
            let fg = if is_active {
                theme::TOPBAR_TEXT
            } else {
                theme::TOPBAR_MUTED
            };
            if show_close {
                if cresp_hovered {
                    tab_painter.rect_filled(cr, CornerRadius::same(4), theme::TOPBAR_TAB_HOVER);
                }
                icons::paint(
                    &tab_painter,
                    cr.center(),
                    regular::X,
                    12.0,
                    theme::TOPBAR_TEXT,
                    IconStyle::Regular,
                );
            } else {
                match os {
                    Some(kind) if kind != OsKind::Unknown => {
                        paint_os_mini_badge(&tab_painter, pos2(x + 16.0, cy), kind);
                    }
                    _ => {
                        icons::paint(
                            &tab_painter,
                            pos2(x + 16.0, cy),
                            glyph,
                            14.0,
                            if is_active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0xDD, 0xE0, 0xE7)
                            },
                            IconStyle::Fill,
                        );
                    }
                }
            }
            tab_painter.text(pos2(x + 32.0, cy), Align2::LEFT_CENTER, title, font, fg);
        }

        let mut share_clicked = false;
        let _can_share = session_id
            .map(|sid| {
                ctx.data(|d| {
                    d.get_temp::<bool>(egui::Id::unique(("titlebar_can_share_tab", sid)))
                        .unwrap_or(true)
                })
            })
            .unwrap_or(false);
        let is_share_open = session_id.is_some() && session_id == open_share_session;
        if closable && hit_r.width() > 0.0 {
            let sr = Rect::from_center_size(pos2(r.right() - 16.0, cy), vec2(20.0, 20.0));
            let hit_sr = sr.intersect(tabs_clip_rect);
            let (sresp_hovered, sresp_clicked) = if hit_sr.width() > 0.0 {
                let sresp = ui
                    .interact(hit_sr, id.with("share"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                (sresp.hovered(), sresp.clicked())
            } else {
                (false, false)
            };
            if sresp_hovered || is_share_open {
                tab_painter.rect_filled(sr, CornerRadius::same(4), theme::TOPBAR_TAB_HOVER);
            }
            if resp_hovered || sresp_hovered || is_share_open {
                icons::paint(
                    &tab_painter,
                    sr.center(),
                    regular::SHARE_FAT,
                    13.0,
                    theme::TOPBAR_TEXT,
                    IconStyle::Regular,
                );
            }
            share_clicked = sresp_clicked;
            if share_clicked && let Some(sid) = session_id {
                open_share_session = if is_share_open { None } else { Some(sid) };
                share_toggled_this_frame = true;
            }
            if let Some(sid) = session_id
                && open_share_session == Some(sid)
            {
                share_anchor = Some((sid, pos2(r.right(), r.bottom() + 6.0), title.to_owned()));
            }
        }
        let clicked = resp_clicked && !close_clicked && !share_clicked;
        x += width + 4.0;
        total_tabs_width += width + 4.0;
        (clicked, close_clicked, x)
    };

    let (sftp_clicked, _, mut end_x) = tab(
        ui,
        ui.scope_id().with("tab_sftp"),
        None,
        fill::FOLDER_SIMPLE,
        None,
        &t!("tab_sftp"),
        active == ActiveTab::Sftp,
        false,
    );
    if sftp_clicked {
        action = TitlebarAction::Select(ActiveTab::Sftp);
    }

    for s in sessions {
        let (glyph, os) = if s.is_serial {
            (regular::PLUG, None)
        } else {
            (fill::TERMINAL_WINDOW, Some(s.os))
        };
        let (clicked, closed, nx) = tab(
            ui,
            ui.scope_id().with(("tab_session", s.id)),
            Some(s.id),
            glyph,
            os,
            s.title,
            active == ActiveTab::Session(s.id),
            true,
        );
        if clicked {
            action = TitlebarAction::Select(ActiveTab::Session(s.id));
        }
        if closed {
            action = TitlebarAction::CloseSession(s.id);
        }
        end_x = nx;
    }

    let max_scroll = (total_tabs_width - 4.0 - tabs_clip_rect.width()).max(0.0);
    let clamped_scroll = scroll_x.clamp(0.0, max_scroll);
    ctx.data_mut(|d| d.insert_temp(scroll_id, clamped_scroll));

    // "+" new tab (pinned at tabs_right_limit when tabs overflow)
    let plus_cx = (end_x - 4.0 + 23.0).min(tabs_right_limit - 13.0);
    let plus = Rect::from_center_size(pos2(plus_cx, cy), vec2(26.0, 26.0));
    let presp = ui
        .interact(plus, ui.scope_id().with("tb_plus"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let pcol = if presp.hovered() {
        theme::TOPBAR_TEXT
    } else {
        Color32::from_rgb(0x67, 0x6A, 0x79)
    };
    if presp.hovered() {
        painter.rect_filled(plus, CornerRadius::same(6), theme::TOPBAR_TAB_HOVER);
    }
    icons::paint(
        &painter,
        plus.center(),
        regular::PLUS,
        15.0,
        pcol,
        IconStyle::Regular,
    );
    if presp.clicked() {
        action = TitlebarAction::Select(ActiveTab::Vaults);
    }

    // Right side: notifications + window controls
    let btn = |dx: f32| Rect::from_center_size(pos2(right - dx, cy), vec2(32.0, 32.0));
    icon_button(
        ui,
        &painter,
        btn(127.0),
        "tb_bell",
        regular::BELL,
        15.0,
        false,
    );
    if icon_button(
        ui,
        &painter,
        btn(91.0),
        "tb_min",
        regular::MINUS,
        14.0,
        false,
    ) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let max_glyph = if maximized {
        regular::COPY
    } else {
        regular::SQUARE
    };
    if icon_button(ui, &painter, btn(55.0), "tb_max", max_glyph, 13.0, false) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if icon_button(ui, &painter, btn(19.0), "tb_close", regular::X, 14.0, true) {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    if let Some((sid, anchor_right, _session_title)) = share_anchor {
        let popup_w = 340.0;
        let screen_w = ctx.content_rect().width();
        let popup_x =
            (anchor_right.x - popup_w + 18.0).clamp(8.0, (screen_w - popup_w - 8.0).max(8.0));
        let popup_pos = pos2(popup_x, anchor_right.y);
        let copied_key = egui::Id::unique("titlebar_share_copied_until");
        let now = ctx.input(|i| i.time);
        let copied_until = ctx.data(|d| d.get_temp::<f64>(copied_key)).unwrap_or(0.0);
        let just_copied = now < copied_until;

        let gh_input_key = egui::Id::unique("titlebar_share_github_input");
        let gh_input_current = ctx
            .data(|d| d.get_temp::<String>(gh_input_key))
            .unwrap_or_default();
        let has_gh_input = !gh_input_current.trim().is_empty();

        let popup_can_share = ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::unique(("titlebar_can_share_tab", sid)))
                .unwrap_or(true)
        });
        let area_resp = egui::Area::new(egui::Id::unique("multiplayer_share_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(&ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgb(0x23, 0x26, 0x31))
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x36, 0x3A, 0x48)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14));
                frame.show(ui, |ui| {
                    ui.set_width(popup_w - 28.0);
                    // Header row: icon + "Multiplayer" on left, "Copy link" button on right
                    ui.allocate_ui_with_layout(
                        vec2(popup_w - 28.0, 26.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                        let (icon_r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        icons::paint(
                            ui.painter(),
                            icon_r.center(),
                            regular::SHARE_FAT,
                            14.0,
                            theme::TOPBAR_MUTED,
                            IconStyle::Regular,
                        );
                        ui.label(
                            egui::RichText::new("Multiplayer")
                                .font(theme::medium(13.5))
                                .color(theme::TOPBAR_MUTED),
                        );
                        let (badge_r, badge_resp) =
                            ui.allocate_exact_size(vec2(18.0, 16.0), Sense::hover());
                        icons::paint_beta_badge(ui.painter(), badge_r.center());
                        badge_resp.on_hover_text("Beta feature: may have bugs or change.");

                        if popup_can_share {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if just_copied { "Copied!" } else { "Copy link" };
                            let btn_size = vec2(96.0, 26.0);
                            let (br, bresp) = ui.allocate_exact_size(btn_size, Sense::click());
                            let bresp = if has_gh_input {
                                bresp.on_hover_cursor(egui::CursorIcon::PointingHand)
                            } else {
                                bresp.on_hover_cursor(egui::CursorIcon::NotAllowed)
                            };
                            let bg = if !has_gh_input {
                                Color32::from_rgb(0x25, 0x28, 0x33)
                            } else if bresp.hovered() {
                                Color32::from_rgb(0x3A, 0x3F, 0x4E)
                            } else {
                                Color32::from_rgb(0x2E, 0x32, 0x3F)
                            };
                            let fg = if has_gh_input {
                                theme::TOPBAR_TEXT
                            } else {
                                Color32::from_rgb(0x5A, 0x5E, 0x6E)
                            };
                            ui.painter().rect_filled(br, CornerRadius::same(6), bg);
                            icons::paint(
                                ui.painter(),
                                pos2(br.left() + 14.0, br.center().y),
                                if just_copied {
                                    regular::CHECK
                                } else {
                                    regular::COPY
                                },
                                12.5,
                                fg,
                                IconStyle::Regular,
                            );
                            ui.painter().text(
                                pos2(br.left() + 26.0, br.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                theme::medium(12.5),
                                fg,
                            );
                            if has_gh_input && bresp.clicked() {
                                action = TitlebarAction::CopyShareLink(sid);
                                ctx.data_mut(|d| d.insert_temp(copied_key, now + 1.5));
                            }

                            ui.add_space(6.0);
                            let mode_key = egui::Id::unique(("titlebar_share_mode_rw", sid));
                            let is_rw = ctx.data(|d| d.get_temp::<bool>(mode_key)).unwrap_or(true);
                            let (mr, mresp) = ui.allocate_exact_size(vec2(52.0, 26.0), Sense::click());
                            let mresp = mresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let mbg = if is_rw {
                                Color32::from_rgb(0x78, 0x35, 0x0F)
                            } else {
                                Color32::from_rgb(0x14, 0x53, 0x2D)
                            };
                            let mfg = if is_rw {
                                Color32::from_rgb(0xFC, 0xD3, 0x4D)
                            } else {
                                Color32::from_rgb(0x86, 0xEF, 0xAC)
                            };
                            ui.painter().rect_filled(mr, CornerRadius::same(6), mbg);
                            icons::paint(
                                ui.painter(),
                                pos2(mr.left() + 13.0, mr.center().y),
                                if is_rw {
                                    regular::PENCIL_SIMPLE
                                } else {
                                    regular::EYE
                                },
                                12.0,
                                mfg,
                                IconStyle::Regular,
                            );
                            ui.painter().text(
                                pos2(mr.left() + 24.0, mr.center().y),
                                Align2::LEFT_CENTER,
                                if is_rw { "RW" } else { "RO" },
                                theme::medium(11.5),
                                mfg,
                            );
                                if mresp.clicked() {
                                    let next = !is_rw;
                                    ctx.data_mut(|d| {
                                        d.insert_temp(mode_key, next);
                                    });
                                    action = TitlebarAction::SetSessionShareMode(sid, next);
                                }
                            });
                        }
                    });

                    ui.add_space(10.0);
                    let div_y = ui.cursor().top();
                    let div_rect = Rect::from_min_max(
                        pos2(ui.max_rect().left(), div_y),
                        pos2(ui.max_rect().right(), div_y + 1.0),
                    );
                    ui.painter()
                        .rect_filled(div_rect, CornerRadius::ZERO, Color32::from_rgb(0x32, 0x36, 0x43));
                    ui.add_space(16.0);

                    ui.add_space(12.0);
                    let gh_saved_name_key = egui::Id::unique("titlebar_share_github_saved_name");
                    let saved_name = ctx
                        .data(|d| d.get_temp::<String>(gh_saved_name_key))
                        .unwrap_or_default();
                    let guest_host_key = egui::Id::unique(("titlebar_guest_host", sid));
                    let guest_host: Option<(String, Option<String>)> = if !popup_can_share {
                        ctx.data(|d| d.get_temp(guest_host_key)).flatten()
                    } else {
                        None
                    };

                    if let Some((host_nick, host_gh)) = guest_host {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (av_r, _) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            let draw_initial = |ui: &egui::Ui| {
                                ui.painter().rect_filled(
                                    av_r,
                                    CornerRadius::same(7),
                                    Color32::from_rgb(0x2E, 0x3A, 0x52),
                                );
                                let initial = host_nick
                                    .chars()
                                    .next()
                                    .map(|c| c.to_ascii_uppercase().to_string())
                                    .unwrap_or_else(|| "?".to_string());
                                ui.painter().text(
                                    av_r.center(),
                                    Align2::CENTER_CENTER,
                                    initial,
                                    theme::medium(12.5),
                                    Color32::WHITE,
                                );
                            };
                            if let Some(gh) = host_gh {
                                let avatar_key = egui::Id::unique(("gh_avatar_tex", gh.clone()));
                                let avatar_state: Option<Result<egui::TextureHandle, ()>> =
                                    ctx.data(|d| d.get_temp(avatar_key));
                                match avatar_state {
                                    Some(Ok(tex)) => {
                                        egui::Image::new(&tex)
                                            .fit_to_exact_size(vec2(26.0, 26.0))
                                            .corner_radius(CornerRadius::same(7))
                                            .paint_at(ui, av_r);
                                    }
                                    None => {
                                        ctx.data_mut(|d| {
                                            d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                                avatar_key,
                                                Err(()),
                                            );
                                        });
                                        let ctx_bg = ctx.clone();
                                        let gh_bg = gh.clone();
                                        std::thread::spawn(move || {
                                            let url =
                                                format!("https://github.com/{gh_bg}.png?size=64");
                                            let Ok(rt) =
                                                tokio::runtime::Builder::new_current_thread()
                                                    .enable_all()
                                                    .build()
                                            else {
                                                return;
                                            };
                                            let bytes = rt.block_on(async {
                                                reqwest::get(&url)
                                                    .await
                                                    .ok()?
                                                    .bytes()
                                                    .await
                                                    .ok()
                                            });
                                            let Some(bytes) = bytes else { return };
                                            let Ok(img) = image::load_from_memory(&bytes) else {
                                                return;
                                            };
                                            let rgba = img.to_rgba8();
                                            let size =
                                                [rgba.width() as usize, rgba.height() as usize];
                                            let color_img =
                                                egui::ColorImage::from_rgba_unmultiplied(
                                                    size,
                                                    rgba.as_raw(),
                                                );
                                            let tex = ctx_bg.load_texture(
                                                format!("gh_avatar_{gh_bg}"),
                                                color_img,
                                                egui::TextureOptions::LINEAR,
                                            );
                                            ctx_bg.data_mut(|d| {
                                                d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                                    avatar_key,
                                                    Ok(tex),
                                                );
                                            });
                                            ctx_bg.request_repaint();
                                        });
                                        draw_initial(ui);
                                    }
                                    Some(Err(())) => draw_initial(ui),
                                }
                            } else {
                                draw_initial(ui);
                            }
                            ui.label(
                                egui::RichText::new(&host_nick)
                                    .font(theme::medium(13.0))
                                    .color(theme::TOPBAR_TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("Host")
                                            .font(theme::medium(11.0))
                                            .color(Color32::from_rgb(0x6B, 0x72, 0x80)),
                                    );
                                },
                            );
                        });
                    } else if !saved_name.is_empty() {
                        // Participant row: rounded avatar badge + username
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (av_r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            let avatar_key = egui::Id::unique(("gh_avatar_tex", saved_name.clone()));
                            let avatar_state: Option<Result<egui::TextureHandle, ()>> =
                                ctx.data(|d| d.get_temp(avatar_key));
                            match avatar_state {
                                Some(Ok(tex)) => {
                                    let img = egui::Image::new(&tex)
                                        .fit_to_exact_size(vec2(26.0, 26.0))
                                        .corner_radius(CornerRadius::same(7));
                                    img.paint_at(ui, av_r);
                                }
                                None => {
                                    // Mark as loading with Err(()) so we only spawn one fetch.
                                    ctx.data_mut(|d| {
                                        d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                            avatar_key,
                                            Err(()),
                                        );
                                    });
                                    let ctx_bg = ctx.clone();
                                    let name_bg = saved_name.clone();
                                    std::thread::spawn(move || {
                                        let url = format!("https://github.com/{name_bg}.png?size=64");
                                        let rt = tokio::runtime::Builder::new_current_thread()
                                            .enable_all()
                                            .build();
                                        let Ok(rt) = rt else { return };
                                        let bytes = rt.block_on(async {
                                            reqwest::get(&url).await.ok()?.bytes().await.ok()
                                        });
                                        let Some(bytes) = bytes else { return };
                                        let Ok(img) = image::load_from_memory(&bytes) else {
                                            return;
                                        };
                                        let rgba = img.to_rgba8();
                                        let size = [rgba.width() as usize, rgba.height() as usize];
                                        let color_img = egui::ColorImage::from_rgba_unmultiplied(
                                            size,
                                            rgba.as_raw(),
                                        );
                                        let tex = ctx_bg.load_texture(
                                            format!("gh_avatar_{name_bg}"),
                                            color_img,
                                            egui::TextureOptions::LINEAR,
                                        );
                                        ctx_bg.data_mut(|d| {
                                            d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                                avatar_key,
                                                Ok(tex),
                                            );
                                        });
                                        ctx_bg.request_repaint();
                                    });
                                    ui.painter().rect_filled(
                                        av_r,
                                        CornerRadius::same(7),
                                        Color32::from_rgb(0x2E, 0x3A, 0x52),
                                    );
                                    let initial = saved_name
                                        .chars()
                                        .next()
                                        .map(|c| c.to_ascii_uppercase().to_string())
                                        .unwrap_or_else(|| "?".to_string());
                                    ui.painter().text(
                                        av_r.center(),
                                        Align2::CENTER_CENTER,
                                        initial,
                                        theme::medium(12.5),
                                        Color32::WHITE,
                                    );
                                }
                                Some(Err(())) => {
                                    ui.painter().rect_filled(
                                        av_r,
                                        CornerRadius::same(7),
                                        Color32::from_rgb(0x2E, 0x3A, 0x52),
                                    );
                                    let initial = saved_name
                                        .chars()
                                        .next()
                                        .map(|c| c.to_ascii_uppercase().to_string())
                                        .unwrap_or_else(|| "?".to_string());
                                    ui.painter().text(
                                        av_r.center(),
                                        Align2::CENTER_CENTER,
                                        initial,
                                        theme::medium(12.5),
                                        Color32::WHITE,
                                    );
                                }
                            }
                            ui.label(
                                egui::RichText::new(&saved_name)
                                    .font(theme::medium(13.0))
                                    .color(theme::TOPBAR_TEXT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(if popup_can_share { "Host" } else { "Guest" })
                                        .font(theme::medium(11.0))
                                        .color(Color32::from_rgb(0x6B, 0x72, 0x80)),
                                );
                            });
                        });
                    } else {
                        let mut gh_input = gh_input_current;
                        ui.horizontal(|ui| {
                            let input_frame = egui::Frame::NONE
                                .fill(Color32::from_rgb(0x16, 0x19, 0x22))
                                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3E, 0x43, 0x52)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 5));
                            input_frame.show(ui, |ui| {
                                ui.visuals_mut().weak_text_alpha = 1.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (icon_r, _) =
                                        ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                    icons::paint(
                                        ui.painter(),
                                        icon_r.center(),
                                        regular::BRAND_GITHUB,
                                        14.0,
                                        Color32::from_rgb(0x9A, 0xA0, 0xB2),
                                        IconStyle::Regular,
                                    );
                                    let resp = ui.add_sized(
                                        vec2(popup_w - 28.0 - 78.0 - 36.0, 18.0),
                                        egui::TextEdit::singleline(&mut gh_input)
                                            .frame(egui::Frame::NONE)
                                            .text_color(theme::TOPBAR_TEXT),
                                    );
                                    if gh_input.is_empty() && !resp.has_focus() {
                                        ui.painter().text(
                                            pos2(resp.rect.left() + 2.0, resp.rect.center().y),
                                            Align2::LEFT_CENTER,
                                            "GitHub username",
                                            theme::medium(13.0),
                                            Color32::from_rgb(0x8E, 0x94, 0xA6),
                                        );
                                    }
                                    if resp.changed() {
                                        ctx.data_mut(|d| {
                                            d.insert_temp(gh_input_key, gh_input.clone());
                                        });
                                    }
                                });
                            });

                            let (sr, sresp) = ui.allocate_exact_size(vec2(66.0, 28.0), Sense::click());
                            let sresp = sresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let sbg = if sresp.hovered() {
                                Color32::from_rgb(0x3A, 0x3F, 0x4E)
                            } else {
                                Color32::from_rgb(0x2E, 0x32, 0x3F)
                            };
                            ui.painter().rect_filled(sr, CornerRadius::same(6), sbg);
                            ui.painter().rect_stroke(
                                sr,
                                CornerRadius::same(6),
                                egui::Stroke::new(1.0, Color32::from_rgb(0x45, 0x4A, 0x5C)),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                sr.center(),
                                Align2::CENTER_CENTER,
                                "Save",
                                theme::medium(12.5),
                                theme::TOPBAR_TEXT,
                            );
                            if sresp.clicked() {
                                let cleaned = gh_input.trim().trim_start_matches('@').to_owned();
                                if !cleaned.is_empty() {
                                    action = TitlebarAction::SaveGithubUsername(cleaned.clone());
                                    ctx.data_mut(|d| {
                                        d.insert_temp(gh_saved_name_key, cleaned);
                                    });
                                }
                            }
                        });
                    }

                    let peers_key = egui::Id::unique(("titlebar_share_peers", sid));
                    let connected_peers: Vec<(Uuid, String, Option<String>, bool)> = ctx
                        .data(|d| d.get_temp(peers_key))
                        .unwrap_or_default();

                    if connected_peers.is_empty() && popup_can_share {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Copy link to share this terminal session.")
                                    .font(theme::medium(12.5))
                                    .color(Color32::from_rgb(0x7B, 0x80, 0x92)),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new("People who join will be visible here")
                                    .font(theme::medium(12.5))
                                    .color(Color32::from_rgb(0x7B, 0x80, 0x92)),
                            );
                        });
                    } else if !connected_peers.is_empty() {
                        for (peer_id, peer_nick, peer_gh, peer_rw) in connected_peers {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (av_r, _) =
                                    ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                let draw_initial = |ui: &egui::Ui| {
                                    ui.painter().rect_filled(
                                        av_r,
                                        CornerRadius::same(7),
                                        Color32::from_rgb(0x2E, 0x3A, 0x52),
                                    );
                                    let initial = peer_nick
                                        .chars()
                                        .next()
                                        .map(|c| c.to_ascii_uppercase().to_string())
                                        .unwrap_or_else(|| "?".to_string());
                                    ui.painter().text(
                                        av_r.center(),
                                        Align2::CENTER_CENTER,
                                        initial,
                                        theme::medium(12.5),
                                        Color32::WHITE,
                                    );
                                };
                                if let Some(gh) = peer_gh {
                                    let avatar_key =
                                        egui::Id::unique(("gh_avatar_tex", gh.clone()));
                                    let avatar_state: Option<Result<egui::TextureHandle, ()>> =
                                        ctx.data(|d| d.get_temp(avatar_key));
                                    match avatar_state {
                                        Some(Ok(tex)) => {
                                            egui::Image::new(&tex)
                                                .fit_to_exact_size(vec2(26.0, 26.0))
                                                .corner_radius(CornerRadius::same(7))
                                                .paint_at(ui, av_r);
                                        }
                                        None => {
                                            ctx.data_mut(|d| {
                                                d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                                    avatar_key,
                                                    Err(()),
                                                );
                                            });
                                            let ctx_bg = ctx.clone();
                                            let gh_bg = gh.clone();
                                            std::thread::spawn(move || {
                                                let url = format!(
                                                    "https://github.com/{gh_bg}.png?size=64"
                                                );
                                                let Ok(rt) =
                                                    tokio::runtime::Builder::new_current_thread()
                                                        .enable_all()
                                                        .build()
                                                else {
                                                    return;
                                                };
                                                let bytes = rt.block_on(async {
                                                    reqwest::get(&url)
                                                        .await
                                                        .ok()?
                                                        .bytes()
                                                        .await
                                                        .ok()
                                                });
                                                let Some(bytes) = bytes else { return };
                                                let Ok(img) = image::load_from_memory(&bytes)
                                                else {
                                                    return;
                                                };
                                                let rgba = img.to_rgba8();
                                                let size = [
                                                    rgba.width() as usize,
                                                    rgba.height() as usize,
                                                ];
                                                let color_img =
                                                    egui::ColorImage::from_rgba_unmultiplied(
                                                        size,
                                                        rgba.as_raw(),
                                                    );
                                                let tex = ctx_bg.load_texture(
                                                    format!("gh_avatar_{gh_bg}"),
                                                    color_img,
                                                    egui::TextureOptions::LINEAR,
                                                );
                                                ctx_bg.data_mut(|d| {
                                                    d.insert_temp::<Result<egui::TextureHandle, ()>>(
                                                        avatar_key,
                                                        Ok(tex),
                                                    );
                                                });
                                                ctx_bg.request_repaint();
                                            });
                                            draw_initial(ui);
                                        }
                                        Some(Err(())) => draw_initial(ui),
                                    }
                                } else {
                                    draw_initial(ui);
                                }
                                ui.label(
                                    egui::RichText::new(&peer_nick)
                                        .font(theme::medium(13.0))
                                        .color(theme::TOPBAR_TEXT),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if popup_can_share {
                                            let (pr, presp) = ui.allocate_exact_size(
                                                vec2(48.0, 22.0),
                                                Sense::click(),
                                            );
                                            let presp = presp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            let pbg = if peer_rw {
                                                Color32::from_rgb(0x78, 0x35, 0x0F)
                                            } else {
                                                Color32::from_rgb(0x14, 0x53, 0x2D)
                                            };
                                            let pfg = if peer_rw {
                                                Color32::from_rgb(0xFC, 0xD3, 0x4D)
                                            } else {
                                                Color32::from_rgb(0x86, 0xEF, 0xAC)
                                            };
                                            ui.painter().rect_filled(
                                                pr,
                                                CornerRadius::same(5),
                                                pbg,
                                            );
                                            icons::paint(
                                                ui.painter(),
                                                pos2(pr.left() + 12.0, pr.center().y),
                                                if peer_rw {
                                                    regular::PENCIL_SIMPLE
                                                } else {
                                                    regular::EYE
                                                },
                                                11.0,
                                                pfg,
                                                IconStyle::Regular,
                                            );
                                            ui.painter().text(
                                                pos2(pr.left() + 22.0, pr.center().y),
                                                Align2::LEFT_CENTER,
                                                if peer_rw { "RW" } else { "RO" },
                                                theme::medium(11.0),
                                                pfg,
                                            );
                                            if presp.clicked() {
                                                action = TitlebarAction::SetPeerShareMode(
                                                    sid, peer_id, !peer_rw,
                                                );
                                            }
                                        } else {
                                            ui.label(
                                                egui::RichText::new("Guest")
                                                    .font(theme::medium(11.0))
                                                    .color(Color32::from_rgb(0x6B, 0x72, 0x80)),
                                            );
                                        }
                                    },
                                );
                            });
                        }
                    }
                    ui.add_space(6.0);
                });
            });

        let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let clicked_outside = !share_toggled_this_frame
            && ctx.input(|i| i.pointer.any_click())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| !area_resp.response.rect.contains(p));
        if esc_pressed || clicked_outside {
            open_share_session = None;
        }
    }

    match open_share_session {
        Some(sid) => {
            ctx.data_mut(|d| {
                d.insert_temp(share_popover_key, sid);
            });
        }
        None => ctx.data_mut(|d| d.remove::<Uuid>(share_popover_key)),
    }

    action
}
