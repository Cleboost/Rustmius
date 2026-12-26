//! Termius "Hosts" view: quick-connect bar, toolbar, empty state and host cards.

pub mod host_drawer;
pub mod serial_drawer;

pub use host_drawer::{HostModalAction, HostModalState, render_host_panel};
pub use serial_drawer::{SerialModalAction, SerialModalState, render_serial_panel};

use crate::i18n::Language;
use crate::storage::{Host, Vault};
use crate::ui::components::popover::{
    MenuEntry, MenuIcon, render_context_menu, render_popover_menu,
};
use crate::ui::media::icons::{self, IconStyle, fill, regular};
use crate::ui::media::os_icons::paint_os_tile;
use rust_i18n::t;

#[derive(Clone, Copy, Default)]
struct HostContextMenuState {
    open: bool,
    host_id: Option<Uuid>,
    pos: egui::Pos2,
}
use crate::ui::theme;
use egui::epaint::{Mesh, Shape};
use egui::{
    Align2, Color32, CornerRadius, Margin, Painter, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostViewMode {
    Grid,
    List,
}

pub use crate::storage::store::HostSortMode;

pub enum HostGridAction {
    None,
    Connect(Host),
    OpenSftp(Host),
    NewHost,
    NewHostWithAddress(String),
    EditHost(Host),
    DeleteHost(Uuid),
    /// Moves a host to the place, and the group, of another one.
    ReorderHost {
        host_id: Uuid,
        target: Uuid,
    },
    ImportSshConfig,
    ImportCsv,
    ImportGhost(Host),
    QuickConnect(String),
    OpenSerial,
}

#[derive(Clone, Copy, Default)]
struct HostDragState {
    dragging_id: Option<Uuid>,
    target_idx: Option<usize>,
}

fn vertical_gradient(painter: &Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let h = rect.height().max(1.0);
    let color_at = |y: f32| top.lerp_to_gamma(bottom, ((y - rect.top()) / h).clamp(0.0, 1.0));

    let mut mesh = Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, color_at(center.y));

    const SEGMENTS: usize = 8;
    let corners = [
        (
            pos2(rect.right() - r, rect.bottom() - r),
            0.0_f32,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            3.0 * std::f32::consts::FRAC_PI_2,
        ),
        (
            pos2(rect.right() - r, rect.top() + r),
            3.0 * std::f32::consts::FRAC_PI_2,
            std::f32::consts::TAU,
        ),
    ];

    for (cc, a0, a1) in corners {
        for i in 0..=SEGMENTS {
            let a = a0 + (a1 - a0) * (i as f32 / SEGMENTS as f32);
            let p = pos2(cc.x + r * a.cos(), cc.y + r * a.sin());
            mesh.colored_vertex(p, color_at(p.y));
        }
    }

    let n = (mesh.vertices.len() - 1) as u32;
    for i in 1..=n {
        let next = if i == n { 1 } else { i + 1 };
        mesh.add_triangle(0, i, next);
    }
    painter.add(Shape::mesh(mesh));
}

const FOCUS_SEARCH: &str = "focus_host_search";

/// Puts the cursor in the search bar the next time the hosts are shown.
pub fn focus_host_search(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(FOCUS_SEARCH), true));
}

/// Whether the bar holds an address to connect to (`ssh ...`, `user@host`, `host -p 22`)
/// rather than words to look for.
fn is_ssh_command(input: &str) -> bool {
    input.starts_with("ssh ") || input.contains('@') || input.contains(" -")
}

/// Every word must appear in the name, the address or the group.
fn matches_search(host: &Host, group: &str, search: &str) -> bool {
    let text = format!("{} {} {group}", host.label, host_address(host)).to_lowercase();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// `user@host`, with the port only when it is not the default.
fn host_address(host: &Host) -> String {
    let address = format!("{}@{}", host.username, host.hostname);
    if host.port == 22 {
        address
    } else {
        format!("{address}:{}", host.port)
    }
}

fn single_line_input(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    hint: &str,
    id: &str,
) -> egui::Response {
    let font = theme::regular(13.0);
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let centered_rect = egui::Rect::from_min_size(
        egui::pos2(rect.min.x, (rect.center().y - row_h * 0.5).max(rect.min.y)),
        egui::vec2(rect.width(), row_h.min(rect.height())),
    );
    ui.put(
        centered_rect,
        egui::TextEdit::singleline(text)
            .id_salt(id)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(font.clone())
            .text_color(theme::text_primary())
            .desired_width(rect.width())
            .hint_text(
                RichText::new(hint)
                    .color(theme::text_placeholder())
                    .font(font),
            ),
    )
}

/// Header strip (quick connect + toolbar). Returns `(remaining_content_rect, new_host_btn_rect, view_btn_rect, sort_btn_rect)`.
#[allow(clippy::too_many_arguments)]
fn render_header(
    ui: &mut Ui,
    area: Rect,
    quick_connect: &mut String,
    view_mode: HostViewMode,
    view_menu_open: &mut bool,
    sort_menu_open: &mut bool,
    new_host_menu_open: &mut bool,
    _lang: Language,
    action: &mut HostGridAction,
) -> (Rect, Rect, Rect, Rect) {
    let painter = ui.painter_at(area);
    let header = Rect::from_min_size(area.min, vec2(area.width(), theme::HEADER_H));

    let (l, r, t) = (area.left(), area.right(), area.top());

    // --- Quick connect bar
    let qc = Rect::from_min_max(pos2(l + 20.0, t + 14.0), pos2(r - 20.0, t + 54.0));
    painter.rect(
        qc,
        CornerRadius::same(theme::RADIUS_LG),
        theme::input_bg(),
        Stroke::new(1.0_f32, theme::shade(24)),
        StrokeKind::Inside,
    );
    let connect = Rect::from_min_max(pos2(r - 107.0, t + 19.0), pos2(r - 25.0, t + 49.0));
    let enabled = !quick_connect.trim().is_empty();
    let mut cresp = ui.interact(
        connect,
        ui.scope_id().with("qc_connect"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled {
        cresp = cresp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let cfill = if enabled && cresp.hovered() {
        theme::ACCENT_BLUE_BOTTOM
    } else if enabled {
        theme::ACCENT_BLUE
    } else {
        theme::shade(22)
    };
    painter.rect_filled(connect, CornerRadius::same(6), cfill);
    painter.text(
        connect.center(),
        Align2::CENTER_CENTER,
        &*t!("connect"),
        theme::medium(12.5),
        if enabled {
            Color32::WHITE
        } else {
            theme::text_disabled()
        },
    );
    icons::paint(
        &painter,
        pos2(qc.left() + 21.0, qc.center().y),
        regular::SEARCH,
        16.0,
        theme::text_placeholder(),
        IconStyle::Regular,
    );
    let input_rect = Rect::from_min_max(
        pos2(qc.left() + 38.0, qc.top()),
        pos2(connect.left() - 8.0, qc.bottom()),
    );
    let qresp = single_line_input(
        ui,
        input_rect,
        quick_connect,
        &t!("quick_connect_hint"),
        "quick_connect",
    );
    if qresp.has_focus() {
        painter.rect_stroke(
            qc,
            CornerRadius::same(theme::RADIUS_LG),
            Stroke::new(1.5_f32, theme::focus_ring()),
            StrokeKind::Inside,
        );
    }
    let focus_id = egui::Id::unique(FOCUS_SEARCH);
    if ui.data_mut(|d| d.remove_temp::<bool>(focus_id)).is_some() {
        qresp.request_focus();
    }
    if qresp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        quick_connect.clear();
    }
    let submitted = qresp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enabled && (cresp.clicked() || submitted) {
        *action = HostGridAction::QuickConnect(quick_connect.trim().to_string());
    }

    // --- Toolbar
    let cy = t + 82.0;
    let btn_h = 32.0;

    let split = crate::ui::components::split_button::render_split_button(
        ui,
        "tb_new_host",
        pos2(l + 20.0, cy - btn_h / 2.0),
        btn_h,
        &t!("new_host"),
        new_host_menu_open,
    );
    let new_host = split.rect;
    if split.primary_clicked {
        *action = HostGridAction::NewHost;
    }
    if split.menu_toggled && *new_host_menu_open {
        *view_menu_open = false;
        *sort_menu_open = false;
    }

    // Serial port button right next to `+ New host`
    let serial_label = t!("serial");
    let serial_font = theme::semibold(13.0);
    let serial_text_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            serial_label.to_string(),
            serial_font.clone(),
            theme::text_primary(),
        )
        .size()
        .x
    });
    let serial_w = 10.0 + 15.0 + 6.0 + serial_text_w + 10.0;
    let serial_rect = Rect::from_min_size(
        pos2(new_host.right() + 10.0, cy - btn_h / 2.0),
        vec2(serial_w, btn_h),
    );
    let serial_resp = ui
        .interact(serial_rect, ui.scope_id().with("tb_serial"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if serial_resp.hovered() {
        painter.rect_filled(serial_rect, CornerRadius::same(6), theme::shade(12));
    }
    icons::paint(
        &painter,
        pos2(serial_rect.left() + 17.5, serial_rect.center().y),
        regular::PLUG,
        15.0,
        theme::icon(),
        IconStyle::Regular,
    );
    painter.text(
        pos2(serial_rect.left() + 31.0, serial_rect.center().y),
        Align2::LEFT_CENTER,
        serial_label,
        serial_font,
        theme::text_primary(),
    );
    if serial_resp.clicked() {
        *action = HostGridAction::OpenSerial;
        *new_host_menu_open = false;
        *view_menu_open = false;
        *sort_menu_open = false;
    }

    // Right-aligned view toggles
    let view_btn_rect = Rect::from_center_size(pos2(r - 72.0, cy), vec2(32.0, 32.0));
    let vresp = ui
        .interact(view_btn_rect, ui.scope_id().with("tb_grid"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if vresp.hovered() || *view_menu_open {
        painter.rect_filled(
            view_btn_rect,
            CornerRadius::same(6),
            theme::shade(if *view_menu_open { 18 } else { 12 }),
        );
    }
    let (vglyph, vstyle) = match view_mode {
        HostViewMode::Grid => (fill::SQUARES_FOUR, IconStyle::Fill),
        HostViewMode::List => (regular::LIST_BULLETS, IconStyle::Regular),
    };
    icons::paint(
        &painter,
        view_btn_rect.center(),
        vglyph,
        15.0,
        theme::icon(),
        vstyle,
    );
    if vresp.clicked() {
        *view_menu_open = !*view_menu_open;
        if *view_menu_open {
            *sort_menu_open = false;
        }
    }

    let sort_btn_rect = Rect::from_center_size(pos2(r - 36.0, cy), vec2(32.0, 32.0));
    let sresp = ui
        .interact(sort_btn_rect, ui.scope_id().with("tb_sort"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if sresp.hovered() || *sort_menu_open {
        painter.rect_filled(
            sort_btn_rect,
            CornerRadius::same(6),
            theme::shade(if *sort_menu_open { 18 } else { 12 }),
        );
    }
    icons::paint(
        &painter,
        sort_btn_rect.center(),
        regular::SORT,
        16.0,
        theme::icon(),
        IconStyle::Regular,
    );
    if sresp.clicked() {
        *sort_menu_open = !*sort_menu_open;
        if *sort_menu_open {
            *view_menu_open = false;
        }
    }

    (
        Rect::from_min_max(pos2(l, header.bottom()), area.max),
        new_host,
        view_btn_rect,
        sort_btn_rect,
    )
}

fn render_empty_state(
    ui: &mut Ui,
    area: Rect,
    input: &mut String,
    _lang: Language,
    action: &mut HostGridAction,
) {
    let painter = ui.painter_at(area);
    let cx = area.center().x;
    let top = area.center().y - 125.0;

    // Icon tile
    let tile = Rect::from_center_size(pos2(cx, top + 28.0), vec2(56.0, 56.0));
    painter.rect_filled(tile, CornerRadius::same(10), theme::shade(14));
    icons::paint(
        &painter,
        tile.center(),
        fill::HARD_DRIVES,
        24.0,
        theme::icon(),
        IconStyle::Fill,
    );

    painter.text(
        pos2(cx, top + 100.0),
        Align2::CENTER_CENTER,
        &*t!("empty_title"),
        theme::semibold(16.0),
        theme::text_primary(),
    );
    painter.text(
        pos2(cx, top + 133.0),
        Align2::CENTER_CENTER,
        &*t!("empty_subtitle"),
        theme::regular(13.0),
        theme::text_muted(),
    );

    // Address input
    let field = Rect::from_min_size(pos2(cx - 196.0, top + 166.0), vec2(392.0, 34.0));
    painter.rect_filled(field, CornerRadius::same(6), theme::light(40));
    let resp = single_line_input(
        ui,
        field.shrink2(vec2(11.0, 0.0)),
        input,
        &t!("empty_hint"),
        "empty_host_input",
    );
    let init_id = resp.id.with("initial_focus");
    let did_focus = ui.data_mut(|d| {
        let already = d.get_temp::<bool>(init_id).unwrap_or(false);
        if !already {
            d.insert_temp(init_id, true);
        }
        already
    });
    if !did_focus {
        resp.request_focus();
    }
    let ring = if resp.has_focus() {
        Stroke::new(1.0_f32, theme::focus_ring())
    } else {
        Stroke::new(1.0_f32, theme::shade(36))
    };
    painter.rect_stroke(field, CornerRadius::same(6), ring, StrokeKind::Inside);

    // Continue
    let button = Rect::from_min_size(pos2(cx - 196.0, top + 222.0), vec2(392.0, 36.0));
    let bresp = ui
        .interact(button, ui.scope_id().with("empty_continue"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let (t, b) = if bresp.hovered() {
        (
            theme::ACCENT_BLUE_TOP.gamma_multiply(1.08),
            theme::ACCENT_BLUE,
        )
    } else {
        (theme::ACCENT_BLUE_TOP, theme::ACCENT_BLUE_BOTTOM)
    };
    vertical_gradient(&painter, button, 6.0, t, b);
    painter.text(
        button.center(),
        Align2::CENTER_CENTER,
        &*t!("continue_btn"),
        theme::semibold(13.0),
        Color32::WHITE,
    );

    let submitted =
        bresp.clicked() || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
    if submitted && !input.trim().is_empty() {
        *action = HostGridAction::NewHostWithAddress(input.trim().to_string());
        input.clear();
    }
}

pub fn cmp_hosts(a: &Host, b: &Host, mode: HostSortMode) -> std::cmp::Ordering {
    match mode {
        HostSortMode::Custom => std::cmp::Ordering::Equal,
        HostSortMode::Az => a
            .label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase()),
        HostSortMode::Za => b
            .label
            .to_ascii_lowercase()
            .cmp(&a.label.to_ascii_lowercase()),
        HostSortMode::NewestFirst => b.updated_at.cmp(&a.updated_at),
        HostSortMode::OldestFirst => a.updated_at.cmp(&b.updated_at),
    }
}

pub fn sort_hosts(hosts: &mut [Host], mode: HostSortMode) {
    if mode != HostSortMode::Custom {
        hosts.sort_by(|a, b| cmp_hosts(a, b, mode));
    }
}

const LIST_ROW_HEIGHT: f32 = 46.0;

struct HostCardResponse {
    double_clicked: bool,
    secondary_clicked: bool,
    connect_clicked: bool,
    sftp_clicked: bool,
    edit_clicked: bool,
    drag_started: bool,
    drag_stopped: bool,
}

fn elided_line(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(16.0));
    painter.layout_job(job)
}

#[allow(clippy::too_many_arguments)]
fn render_host_card(
    ui: &mut Ui,
    host: &Host,
    rect: Rect,
    selected: bool,
    compact: bool,
) -> HostCardResponse {
    let id_salt = ("host_card", host.id);
    let card_resp = ui
        .interact(
            rect,
            ui.scope_id().with((id_salt, "card")),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    let btn_sz = vec2(26.0, 26.0);
    let edit_rect = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), btn_sz);
    let sftp_rect = Rect::from_center_size(pos2(rect.right() - 50.0, rect.center().y), btn_sz);
    let conn_rect = Rect::from_center_size(pos2(rect.right() - 80.0, rect.center().y), btn_sz);

    let edit_resp = ui
        .interact(edit_rect, ui.scope_id().with((id_salt, "edit")), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&*t!("ctx_edit"));
    let sftp_resp = ui
        .interact(sftp_rect, ui.scope_id().with((id_salt, "sftp")), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&*t!("ctx_sftp"));
    let conn_resp = ui
        .interact(conn_rect, ui.scope_id().with((id_salt, "conn")), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&*t!("ctx_connect"));

    let hovered = card_resp.hovered()
        || edit_resp.hovered()
        || sftp_resp.hovered()
        || conn_resp.hovered();
    let show_actions = hovered || selected;

    crate::ui::components::card::paint_card_frame(ui.painter(), rect, hovered, selected);

    let painter = ui.painter();
    let badge_size = if compact { 28.0 } else { 40.0 };
    let badge = Rect::from_min_size(
        pos2(rect.left() + 12.0, rect.center().y - badge_size * 0.5),
        vec2(badge_size, badge_size),
    );
    paint_os_tile(painter, badge, host.os, &host.source);

    let actions_w = if show_actions { 102.0 } else { 14.0 };
    let tx = badge.right() + 12.0;
    let right_limit = rect.right() - actions_w;
    let address = host_address(host);

    if compact {
        // Horizontal compact row: [badge] [label] [jump pill?]   [user@host]   [actions]
        let avail_w = (right_limit - tx).max(60.0);
        let label_max = (avail_w * 0.44).max(70.0);
        let label = elided_line(
            painter,
            &host.label,
            theme::semibold(13.0),
            theme::text_primary(),
            label_max,
        );
        let label_end = tx + label.size().x;
        painter.galley(
            pos2(tx, rect.center().y - label.size().y * 0.5),
            label,
            theme::text_primary(),
        );

        let mut addr_x = (tx + avail_w * 0.48).max(label_end + 14.0);
        if host.jump.is_some() && label_end + 54.0 < addr_x {
            let pill = Rect::from_min_size(
                pos2(label_end + 8.0, rect.center().y - 9.0),
                vec2(42.0, 18.0),
            );
            painter.rect_filled(
                pill,
                CornerRadius::same(9),
                theme::accent().gamma_multiply(0.18),
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                &*t!("host_jump_badge"),
                theme::medium(10.0),
                theme::accent(),
            );
        }
        if addr_x < right_limit - 24.0 {
            let addr_g = elided_line(
                painter,
                &address,
                theme::regular(12.0),
                theme::text_muted(),
                right_limit - addr_x - 8.0,
            );
            painter.galley(
                pos2(addr_x, rect.center().y - addr_g.size().y * 0.5),
                addr_g,
                theme::text_muted(),
            );
            let _ = &mut addr_x;
        }
    } else {
        let max_w = (right_limit - tx).max(40.0);
        let jump_w = if host.jump.is_some() { 50.0 } else { 0.0 };
        let label = elided_line(
            painter,
            &host.label,
            theme::semibold(13.5),
            theme::text_primary(),
            (max_w - jump_w).max(32.0),
        );
        let detail = elided_line(
            painter,
            &address,
            theme::regular(11.5),
            theme::text_muted(),
            max_w,
        );
        let top = rect.center().y - (label.size().y + 4.0 + detail.size().y) * 0.5;
        let detail_y = top + label.size().y + 4.0;
        let label_end = tx + label.size().x;
        let label_cy = top + label.size().y * 0.5;
        painter.galley(pos2(tx, top), label, theme::text_primary());

        if host.jump.is_some() && label_end + 48.0 <= right_limit {
            let pill = Rect::from_min_size(pos2(label_end + 6.0, label_cy - 8.5), vec2(42.0, 17.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(8),
                theme::accent().gamma_multiply(0.18),
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                &*t!("host_jump_badge"),
                theme::medium(10.0),
                theme::accent(),
            );
        }

        painter.galley(pos2(tx, detail_y), detail, theme::text_muted());
    }

    if show_actions {
        // Connect button (accent emerald)
        let conn_bg = if conn_resp.hovered() {
            theme::ACCENT_GREEN
        } else {
            theme::ACCENT_GREEN.gamma_multiply(0.18)
        };
        painter.rect_filled(conn_rect, CornerRadius::same(theme::RADIUS_SM), conn_bg);
        icons::paint(
            painter,
            conn_rect.center(),
            regular::TERMINAL_WINDOW,
            14.0,
            if conn_resp.hovered() {
                Color32::WHITE
            } else {
                theme::ACCENT_GREEN
            },
            IconStyle::Regular,
        );

        // SFTP button
        let sftp_bg = if sftp_resp.hovered() {
            theme::ACCENT_BLUE
        } else {
            theme::shade(16)
        };
        painter.rect_filled(sftp_rect, CornerRadius::same(theme::RADIUS_SM), sftp_bg);
        icons::paint(
            painter,
            sftp_rect.center(),
            regular::FOLDER_SIMPLE,
            14.0,
            if sftp_resp.hovered() {
                Color32::WHITE
            } else {
                theme::icon()
            },
            IconStyle::Regular,
        );

        // Edit button
        if edit_resp.hovered() {
            painter.rect_filled(edit_rect, CornerRadius::same(theme::RADIUS_SM), theme::shade(20));
        }
        icons::paint(
            painter,
            edit_rect.center(),
            fill::PENCIL_SIMPLE,
            14.0,
            theme::icon(),
            IconStyle::Fill,
        );
    }

    let any_action = conn_resp.clicked() || sftp_resp.clicked() || edit_resp.clicked();
    HostCardResponse {
        double_clicked: card_resp.double_clicked() && !any_action,
        secondary_clicked: card_resp.secondary_clicked(),
        connect_clicked: conn_resp.clicked(),
        sftp_clicked: sftp_resp.clicked(),
        edit_clicked: edit_resp.clicked(),
        drag_started: card_resp.drag_started(),
        drag_stopped: card_resp.drag_stopped(),
    }
}

/// Name of a group and how many hosts it has. Clicking it hides or shows them.
fn group_heading(ui: &mut Ui, name: &str, count: usize, hidden: bool) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let painter = ui.painter();
    let caret = if hidden {
        regular::CARET_RIGHT
    } else {
        regular::CARET_DOWN
    };
    icons::paint(
        painter,
        pos2(rect.left() + 7.0, rect.center().y),
        caret,
        12.0,
        theme::text_muted(),
        IconStyle::Regular,
    );
    icons::paint(
        painter,
        pos2(rect.left() + 23.0, rect.center().y),
        fill::FOLDER_SIMPLE,
        14.0,
        theme::accent().gamma_multiply(0.85),
        IconStyle::Fill,
    );
    let max_w = (rect.width() - 96.0).max(40.0);
    let label = elided_line(
        painter,
        name,
        theme::semibold(13.5),
        theme::text_primary(),
        max_w,
    );
    let left = pos2(rect.left() + 36.0, rect.center().y - label.size().y * 0.5);
    let pill_x = left.x + label.size().x + 8.0;
    painter.galley(left, label, theme::text_primary());

    let count_str = count.to_string();
    let count_g = painter.layout_no_wrap(count_str, theme::medium(11.0), theme::text_muted());
    let pill_w = (count_g.size().x + 12.0).max(22.0);
    let pill_rect = Rect::from_min_size(pos2(pill_x, rect.center().y - 9.0), vec2(pill_w, 18.0));
    painter.rect_filled(pill_rect, CornerRadius::same(9), theme::shade(16));
    painter.galley(
        pos2(
            pill_rect.center().x - count_g.size().x * 0.5,
            pill_rect.center().y - count_g.size().y * 0.5,
        ),
        count_g,
        theme::text_muted(),
    );

    let line_x = pill_rect.right() + 10.0;
    if line_x < rect.right() - 4.0 {
        painter.hline(line_x..=rect.right(), rect.center().y, Stroke::new(1.0, theme::separator()));
    }

    ui.interact(
        Rect::from_min_max(rect.min, pos2(pill_rect.right() + 6.0, rect.bottom())),
        ui.scope_id().with(("host_group", name)),
        Sense::click(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn render_cards(
    ui: &mut Ui,
    area: Rect,
    vault: &Vault,
    hosts: &[&Host],
    ghost_hosts: &[&Host],
    searching: bool,
    selected_host_id: Option<Uuid>,
    view_mode: HostViewMode,
    _lang: Language,
    action: &mut HostGridAction,
) {
    let inner = area.shrink2(vec2(20.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.add_space(14.0);
            let gap = if view_mode == HostViewMode::List {
                6.0
            } else {
                12.0
            };
            let card_h = if view_mode == HostViewMode::List {
                LIST_ROW_HEIGHT
            } else {
                crate::ui::components::card::CARD_HEIGHT
            };
            let width = ui.available_width();
            let cols = match view_mode {
                HostViewMode::List => 1,
                HostViewMode::Grid => (((width + gap) / (280.0 + gap)).floor() as usize).max(1),
            };
            let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;

            // One block of cards per group, each under its name. Hosts come sorted by group.
            let collapsed_id = egui::Id::unique("collapsed_host_groups");
            let mut collapsed: HashSet<String> =
                ui.data(|d| d.get_temp(collapsed_id)).unwrap_or_default();
            let mut cards: Vec<Rect> = Vec::with_capacity(hosts.len());
            let group_of = |h: &&Host| vault.group_name(h.group_id).unwrap_or_default();
            for block in
                hosts.chunk_by(|a, b| group_of(a).to_lowercase() == group_of(b).to_lowercase())
            {
                let name = group_of(&block[0]);
                let key = name.to_lowercase();
                let hidden = !searching && !name.is_empty() && collapsed.contains(&key);
                if !cards.is_empty() {
                    ui.add_space(8.0);
                }
                if name.is_empty() {
                    ui.label(
                        RichText::new(&*t!("hosts_heading"))
                            .font(theme::semibold(14.0))
                            .color(theme::text_primary()),
                    );
                } else if group_heading(ui, name, block.len(), hidden).clicked() && !searching {
                    if hidden {
                        collapsed.remove(&key);
                    } else {
                        collapsed.insert(key);
                    }
                }
                ui.add_space(6.0);
                let rows = if hidden {
                    0
                } else {
                    block.len().div_ceil(cols)
                };
                let size = vec2(width, rows as f32 * (card_h + gap));
                let (grid, _) = ui.allocate_exact_size(size, Sense::hover());
                cards.extend((0..block.len()).map(|i| {
                    if hidden {
                        return Rect::NOTHING;
                    }
                    let (row, col) = (i / cols, i % cols);
                    Rect::from_min_size(
                        pos2(
                            grid.left() + col as f32 * (card_w + gap),
                            grid.top() + row as f32 * (card_h + gap),
                        ),
                        vec2(card_w, card_h),
                    )
                }));
            }
            ui.data_mut(|d| d.insert_temp(collapsed_id, collapsed));

            let drag_state_id = egui::Id::unique("host_drag_state");
            let mut drag_state = ui
                .ctx()
                .data_mut(|d| d.get_temp::<HostDragState>(drag_state_id))
                .unwrap_or_default();
            if drag_state
                .dragging_id
                .is_some_and(|id| !hosts.iter().any(|h| h.id == id))
            {
                drag_state = HostDragState::default();
            }

            let pointer_pos = ui.input(|i| i.pointer.interact_pos());
            if drag_state.dragging_id.is_some()
                && let Some(pos) = pointer_pos
            {
                let nearest = (0..cards.len())
                    .filter(|i| cards[*i].is_finite())
                    .min_by(|a, b| {
                        let distance = |i: usize| cards[i].distance_sq_to_pos(pos);
                        distance(*a).total_cmp(&distance(*b))
                    });
                drag_state.target_idx = nearest;
            }
            let mut drag_released = false;
            let mut dragged_card_label: Option<String> = None;

            for (idx, host) in hosts.iter().enumerate() {
                let rect = cards[idx];
                if !rect.is_finite() {
                    continue;
                }
                let is_dragged = drag_state.dragging_id == Some(host.id);
                let is_drop_target = drag_state.dragging_id.is_some()
                    && !is_dragged
                    && drag_state.target_idx == Some(idx);
                let selected = selected_host_id == Some(host.id);

                let resp = render_host_card(
                    ui,
                    host,
                    rect,
                    selected,
                    view_mode == HostViewMode::List,
                );

                // Positions in a filtered list say nothing about the full order.
                if resp.drag_started && !searching {
                    drag_state.dragging_id = Some(host.id);
                    drag_state.target_idx = Some(idx);
                }
                if drag_state.dragging_id == Some(host.id) {
                    dragged_card_label = Some(host.label.clone());
                    if resp.drag_stopped {
                        drag_released = true;
                    }
                }

                if is_dragged {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(crate::ui::components::card::CARD_CORNER_RADIUS),
                        theme::bg_base().gamma_multiply(0.5),
                    );
                } else if is_drop_target {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(crate::ui::components::card::CARD_CORNER_RADIUS),
                        Stroke::new(2.0_f32, theme::accent()),
                        StrokeKind::Inside,
                    );
                }

                if resp.connect_clicked {
                    *action = HostGridAction::Connect((*host).clone());
                } else if resp.sftp_clicked {
                    *action = HostGridAction::OpenSftp((*host).clone());
                } else if resp.edit_clicked {
                    *action = HostGridAction::EditHost((*host).clone());
                } else if drag_state.dragging_id.is_none() && resp.double_clicked {
                    *action = HostGridAction::Connect((*host).clone());
                }
                if resp.secondary_clicked {
                    let pos = ui
                        .ctx()
                        .pointer_interact_pos()
                        .unwrap_or_else(|| rect.center());
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            egui::Id::unique("host_ctx_menu_state"),
                            HostContextMenuState {
                                open: true,
                                host_id: Some(host.id),
                                pos,
                            },
                        );
                    });
                }
            }

            if let Some(dragging_id) = drag_state.dragging_id {
                if let Some(pos) = pointer_pos {
                    if let Some(label) = dragged_card_label {
                        let ghost_rect = Rect::from_center_size(pos, vec2(180.0, 36.0));
                        let fg = ui.ctx().layer_painter(egui::LayerId::new(
                            egui::Order::Tooltip,
                            egui::Id::unique("host_drag_ghost"),
                        ));
                        fg.rect_filled(ghost_rect, CornerRadius::same(8), theme::popover_bg());
                        fg.rect_stroke(
                            ghost_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.5_f32, theme::accent()),
                            StrokeKind::Inside,
                        );
                        fg.text(
                            ghost_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            theme::semibold(13.0),
                            theme::text_primary(),
                        );
                    }
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }

                if drag_released || !ui.input(|i| i.pointer.any_down()) {
                    let target = drag_state.target_idx.and_then(|i| hosts.get(i));
                    if let Some(target) = target
                        && target.id != dragging_id
                    {
                        *action = HostGridAction::ReorderHost {
                            host_id: dragging_id,
                            target: target.id,
                        };
                    }
                    drag_state = HostDragState::default();
                }
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(drag_state_id, drag_state));

            if !ghost_hosts.is_empty() {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&*t!("detected_ssh_heading"))
                            .font(theme::semibold(13.0))
                            .color(theme::text_muted()),
                    );
                    if ui.small_button(&*t!("import_all")).clicked() {
                        *action = HostGridAction::ImportSshConfig;
                    }
                });
                ui.add_space(6.0);

                let ghost_rows = ghost_hosts.len().div_ceil(cols);
                let (ghost_grid, _) = ui.allocate_exact_size(
                    vec2(width, ghost_rows as f32 * (card_h + gap)),
                    Sense::hover(),
                );
                let painter = ui.painter();

                for (idx, host) in ghost_hosts.iter().enumerate() {
                    let (row, col) = (idx / cols, idx % cols);
                    let rect = Rect::from_min_size(
                        pos2(
                            ghost_grid.left() + col as f32 * (card_w + gap),
                            ghost_grid.top() + row as f32 * (card_h + gap),
                        ),
                        vec2(card_w, card_h),
                    );
                    let resp = ui.interact(
                        rect,
                        ui.scope_id().with(("ghost_card", &host.label, idx)),
                        Sense::hover(),
                    );
                    crate::ui::components::card::paint_card_frame(
                        painter,
                        rect,
                        resp.hovered(),
                        false,
                    );

                    let tile = Rect::from_min_size(
                        pos2(rect.left() + 12.0, rect.center().y - 20.0),
                        vec2(40.0, 40.0),
                    );
                    painter.rect_filled(tile, CornerRadius::same(8), theme::shade(28));
                    icons::paint(
                        painter,
                        tile.center(),
                        fill::HARD_DRIVES,
                        18.0,
                        theme::text_muted(),
                        IconStyle::Fill,
                    );

                    let import_rect = Rect::from_center_size(
                        pos2(rect.right() - 40.0, rect.center().y),
                        vec2(60.0, 26.0),
                    );
                    let imp_resp = ui
                        .interact(
                            import_rect,
                            ui.scope_id().with(("ghost_import", &host.label, idx)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    painter.rect_filled(
                        import_rect,
                        CornerRadius::same(6),
                        if imp_resp.hovered() {
                            theme::ACCENT_BLUE
                        } else {
                            theme::shade(22)
                        },
                    );
                    painter.text(
                        import_rect.center(),
                        Align2::CENTER_CENTER,
                        &*t!("import_btn"),
                        theme::medium(12.0),
                        if imp_resp.hovered() {
                            Color32::WHITE
                        } else {
                            theme::text_primary()
                        },
                    );
                    if imp_resp.clicked() {
                        *action = HostGridAction::ImportGhost((*host).clone());
                    }

                    let tx = tile.right() + 12.0;
                    let max_w = (import_rect.left() - tx - 8.0).max(40.0);
                    let label = painter.layout(
                        host.label.clone(),
                        theme::semibold(13.5),
                        theme::text_muted(),
                        max_w,
                    );
                    painter.galley(pos2(tx, rect.center().y - 18.0), label, theme::text_muted());
                    painter.text(
                        pos2(tx, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        host_address(host),
                        theme::regular(11.5),
                        theme::text_placeholder(),
                    );
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_host_grid(
    ui: &mut Ui,
    vault: &Vault,
    ghost_hosts: &[Host],
    selected_host_id: Option<Uuid>,
    quick_connect: &mut String,
    empty_host_input: &mut String,
    view_mode: &mut HostViewMode,
    view_menu_open: &mut bool,
    sort_mode: &mut HostSortMode,
    sort_menu_open: &mut bool,
    new_host_menu_open: &mut bool,
    lang: Language,
) -> HostGridAction {
    let mut action = HostGridAction::None;
    let area = ui.max_rect();
    let (content, new_host_btn_rect, view_btn_rect, sort_btn_rect) = render_header(
        ui,
        area,
        quick_connect,
        *view_mode,
        view_menu_open,
        sort_menu_open,
        new_host_menu_open,
        lang,
        &mut action,
    );

    let search = quick_connect.trim().to_string();
    let searching = !search.is_empty() && !is_ssh_command(&search);
    let group_of = |h: &Host| vault.group_name(h.group_id).unwrap_or_default();
    let shown = |h: &&Host| !searching || matches_search(h, group_of(h), &search);
    let mut hosts: Vec<&Host> = vault.hosts.iter().filter(shown).collect();
    if *sort_mode != HostSortMode::Custom {
        hosts.sort_by(|a, b| cmp_hosts(a, b, *sort_mode));
    }
    // Those without a group go first.
    hosts.sort_by_cached_key(|h| group_of(h).to_lowercase());
    let ghosts: Vec<&Host> = ghost_hosts.iter().filter(shown).collect();
    let first_match = hosts.first().or(ghosts.first()).copied();
    let is_address = !search.contains(char::is_whitespace);
    if searching && matches!(action, HostGridAction::QuickConnect(_)) {
        if let Some(host) = first_match {
            action = HostGridAction::Connect(host.clone());
            quick_connect.clear();
        } else if !is_address {
            action = HostGridAction::None;
        }
    }

    if vault.hosts.is_empty() && ghost_hosts.is_empty() {
        render_empty_state(ui, content, empty_host_input, lang, &mut action);
    } else if first_match.is_none() {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content));
        crate::ui::components::empty_state::empty_state(
            &mut child,
            regular::SEARCH,
            IconStyle::Regular,
            &t!("hosts_no_match"),
            &if is_address {
                t!("hosts_no_match_desc", address = search)
            } else {
                "".into()
            },
        );
    } else {
        render_cards(
            ui,
            content,
            vault,
            &hosts,
            &ghosts,
            searching,
            // While searching, the outline marks the host that Enter opens.
            if searching {
                hosts.first().map(|h| h.id)
            } else {
                selected_host_id
            },
            *view_mode,
            lang,
            &mut action,
        );
    }

    let l_new_host = t!("new_host");
    let l_import_ssh = t!("import_ssh_config");
    let l_import_csv = t!("import_csv");
    if let Some(id) = render_popover_menu(
        ui.ctx(),
        "new_host_popover",
        new_host_btn_rect,
        228.0,
        new_host_menu_open,
        &[
            MenuEntry::item(
                0,
                MenuIcon::Phosphor(regular::PLUS, IconStyle::Regular),
                &l_new_host,
                false,
            ),
            MenuEntry::item(
                1,
                MenuIcon::Phosphor(regular::TERMINAL_WINDOW, IconStyle::Regular),
                &l_import_ssh,
                false,
            ),
            MenuEntry::item(
                2,
                MenuIcon::Phosphor(regular::FILE, IconStyle::Regular),
                &l_import_csv,
                false,
            ),
        ],
    ) {
        action = match id {
            0 => HostGridAction::NewHost,
            1 => HostGridAction::ImportSshConfig,
            _ => HostGridAction::ImportCsv,
        };
    }

    let l_view_grid = t!("view_grid");
    let l_view_list = t!("view_list");
    if let Some(id) = render_popover_menu(
        ui.ctx(),
        "view_mode_popover",
        view_btn_rect,
        152.0,
        view_menu_open,
        &[
            MenuEntry::item(
                0,
                MenuIcon::Phosphor(fill::SQUARES_FOUR, IconStyle::Fill),
                &l_view_grid,
                *view_mode == HostViewMode::Grid,
            ),
            MenuEntry::item(
                1,
                MenuIcon::Phosphor(regular::LIST_BULLETS, IconStyle::Regular),
                &l_view_list,
                *view_mode == HostViewMode::List,
            ),
        ],
    ) {
        *view_mode = if id == 0 {
            HostViewMode::Grid
        } else {
            HostViewMode::List
        };
    }

    let l_sort_custom = t!("sort_custom");
    let l_sort_az = t!("sort_az");
    let l_sort_za = t!("sort_za");
    let l_sort_newest = t!("sort_newest");
    let l_sort_oldest = t!("sort_oldest");
    if let Some(id) = render_popover_menu(
        ui.ctx(),
        "sort_mode_popover",
        sort_btn_rect,
        232.0,
        sort_menu_open,
        &[
            MenuEntry::item(
                4,
                MenuIcon::Phosphor(regular::LIST_BULLETS, IconStyle::Regular),
                &l_sort_custom,
                *sort_mode == HostSortMode::Custom,
            ),
            MenuEntry::Separator,
            MenuEntry::item(
                0,
                MenuIcon::Badge("Az"),
                &l_sort_az,
                *sort_mode == HostSortMode::Az,
            ),
            MenuEntry::item(
                1,
                MenuIcon::Badge("Za"),
                &l_sort_za,
                *sort_mode == HostSortMode::Za,
            ),
            MenuEntry::Separator,
            MenuEntry::item(
                2,
                MenuIcon::Phosphor(regular::CALENDAR, IconStyle::Regular),
                &l_sort_newest,
                *sort_mode == HostSortMode::NewestFirst,
            ),
            MenuEntry::item(
                3,
                MenuIcon::Phosphor(regular::CALENDAR, IconStyle::Regular),
                &l_sort_oldest,
                *sort_mode == HostSortMode::OldestFirst,
            ),
        ],
    ) {
        *sort_mode = match id {
            4 => HostSortMode::Custom,
            0 => HostSortMode::Az,
            1 => HostSortMode::Za,
            2 => HostSortMode::NewestFirst,
            _ => HostSortMode::OldestFirst,
        };
    }

    let ctx_menu_id = egui::Id::unique("host_ctx_menu_state");
    let mut ctx_state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<HostContextMenuState>(ctx_menu_id))
        .unwrap_or_default();
    let target_host = ctx_state
        .host_id
        .and_then(|id| vault.hosts.iter().find(|h| h.id == id));
    if target_host.is_none() {
        ctx_state.open = false;
    }
    let l_ctx_connect = t!("ctx_connect");
    let l_ctx_sftp = t!("ctx_sftp");
    let l_ctx_edit = t!("ctx_edit");
    let l_ctx_delete = t!("ctx_delete");
    if let Some(id) = render_context_menu(
        ui.ctx(),
        "host_context_menu",
        ctx_state.pos,
        186.0,
        &mut ctx_state.open,
        &[
            MenuEntry::item(
                0,
                MenuIcon::Phosphor(regular::TERMINAL_WINDOW, IconStyle::Regular),
                &l_ctx_connect,
                false,
            ),
            MenuEntry::item(
                3,
                MenuIcon::Phosphor(regular::FOLDER_SIMPLE, IconStyle::Regular),
                &l_ctx_sftp,
                false,
            ),
            MenuEntry::item(
                1,
                MenuIcon::Phosphor(regular::PENCIL_SIMPLE, IconStyle::Regular),
                &l_ctx_edit,
                false,
            ),
            MenuEntry::Separator,
            MenuEntry::danger(
                2,
                MenuIcon::Phosphor(regular::TRASH, IconStyle::Regular),
                &l_ctx_delete,
            ),
        ],
    ) && let Some(host) = target_host
    {
        action = match id {
            0 => HostGridAction::Connect(host.clone()),
            3 => HostGridAction::OpenSftp(host.clone()),
            1 => HostGridAction::EditHost(host.clone()),
            _ => HostGridAction::DeleteHost(host.id),
        };
    }
    ui.ctx().data_mut(|d| d.insert_temp(ctx_menu_id, ctx_state));

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_words_in_any_order_and_skips_commands() {
        let host = Host::new("Producción web", "web-01.example.com", "deploy");
        for search in ["web", "WEB prod", "deploy", "01.example", "clientes web"] {
            assert!(matches_search(&host, "Clientes", search), "{search}");
        }
        assert!(!matches_search(&host, "", "web staging"));
        for command in ["ssh web", "deploy@web", "web -p 2222"] {
            assert!(is_ssh_command(command), "{command}");
        }
        assert!(!is_ssh_command("web-01"));
    }
}
