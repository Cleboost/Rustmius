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
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostViewMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HostSortMode {
    #[default]
    Custom,
    Az,
    Za,
    NewestFirst,
    OldestFirst,
}

pub enum HostGridAction {
    None,
    Connect(Host),
    NewHost,
    NewHostWithAddress(String),
    EditHost(Host),
    DeleteHost(Uuid),
    ReorderHost { host_id: Uuid, new_index: usize },
    ImportSshConfig,
    ImportGhost(Host),
    HideGhost(String),
    HideAllGhosts,
    RestoreHiddenGhosts,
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
            .text_color(theme::TEXT_PRIMARY)
            .desired_width(rect.width())
            .hint_text(
                RichText::new(hint)
                    .color(theme::TEXT_PLACEHOLDER)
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
    painter.rect_filled(header, 0.0, theme::light(46));
    painter.hline(
        header.x_range(),
        header.bottom() - 0.5,
        Stroke::new(1.0_f32, theme::SEPARATOR),
    );

    let (l, r, t) = (area.left(), area.right(), area.top());

    // --- Quick connect bar
    let qc = Rect::from_min_max(pos2(l + 9.0, t + 8.0), pos2(r - 8.0, t + 46.0));
    painter.rect_filled(qc, CornerRadius::same(6), theme::shade(14));
    let connect = Rect::from_min_max(pos2(r - 86.0, t + 14.0), pos2(r - 11.0, t + 40.0));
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
    painter.rect_filled(connect, CornerRadius::same(5), cfill);
    painter.text(
        connect.center(),
        Align2::CENTER_CENTER,
        &*t!("connect"),
        theme::medium(12.5),
        if enabled {
            Color32::WHITE
        } else {
            theme::TEXT_DISABLED
        },
    );
    let input_rect = Rect::from_min_max(
        pos2(qc.left() + 13.0, qc.top()),
        pos2(connect.left() - 8.0, qc.bottom()),
    );
    let qresp = single_line_input(
        ui,
        input_rect,
        quick_connect,
        &t!("quick_connect_hint"),
        "quick_connect",
    );
    let submitted = qresp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enabled && (cresp.clicked() || submitted) {
        *action = HostGridAction::QuickConnect(quick_connect.trim().to_string());
    }

    // --- Toolbar
    let cy = t + 79.5;
    let btn_h = 30.0;

    let split = crate::ui::components::split_button::render_split_button(
        ui,
        "tb_new_host",
        pos2(l + 13.0, cy - btn_h / 2.0),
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
            theme::TEXT_PRIMARY,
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
        theme::ICON_DARK,
        IconStyle::Regular,
    );
    painter.text(
        pos2(serial_rect.left() + 31.0, serial_rect.center().y),
        Align2::LEFT_CENTER,
        serial_label,
        serial_font,
        theme::TEXT_PRIMARY,
    );
    if serial_resp.clicked() {
        *action = HostGridAction::OpenSerial;
        *new_host_menu_open = false;
        *view_menu_open = false;
        *sort_menu_open = false;
    }

    // Right-aligned view toggles
    let view_btn_rect = Rect::from_center_size(pos2(r - 103.0, cy), vec2(30.0, 30.0));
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
        theme::ICON_DARK,
        vstyle,
    );
    if vresp.clicked() {
        *view_menu_open = !*view_menu_open;
        if *view_menu_open {
            *sort_menu_open = false;
        }
    }

    let tags_rect = Rect::from_center_size(pos2(r - 65.0, cy), vec2(30.0, 30.0));
    let tresp = ui
        .interact(tags_rect, ui.scope_id().with("tb_tags"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if tresp.hovered() {
        painter.rect_filled(tags_rect, CornerRadius::same(6), theme::shade(12));
    }
    icons::paint(
        &painter,
        tags_rect.center(),
        fill::TAG,
        15.0,
        theme::ICON_DARK,
        IconStyle::Fill,
    );

    let sort_btn_rect = Rect::from_center_size(pos2(r - 27.0, cy), vec2(30.0, 30.0));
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
        fill::CALENDAR,
        15.0,
        theme::ICON_DARK,
        IconStyle::Fill,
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
        theme::ICON_DARK,
        IconStyle::Fill,
    );

    painter.text(
        pos2(cx, top + 100.0),
        Align2::CENTER_CENTER,
        &*t!("empty_title"),
        theme::semibold(16.0),
        theme::TEXT_PRIMARY,
    );
    painter.text(
        pos2(cx, top + 133.0),
        Align2::CENTER_CENTER,
        &*t!("empty_subtitle"),
        theme::regular(13.0),
        theme::TEXT_MUTED,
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
        Stroke::new(1.0_f32, theme::FOCUS_RING)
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
            .bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(b.label.bytes().map(|c| c.to_ascii_lowercase())),
        HostSortMode::Za => b
            .label
            .bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(a.label.bytes().map(|c| c.to_ascii_lowercase())),
        HostSortMode::NewestFirst => b.updated_at.cmp(&a.updated_at),
        HostSortMode::OldestFirst => a.updated_at.cmp(&b.updated_at),
    }
}

pub fn sort_hosts(hosts: &mut [Host], mode: HostSortMode) {
    if mode != HostSortMode::Custom {
        hosts.sort_by(|a, b| cmp_hosts(a, b, mode));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_cards(
    ui: &mut Ui,
    area: Rect,
    vault: &Vault,
    ghost_hosts: &[Host],
    hidden_ssh_count: usize,
    selected_host_id: Option<Uuid>,
    view_mode: HostViewMode,
    sort_mode: HostSortMode,
    _lang: Language,
    action: &mut HostGridAction,
) {
    let mut hosts: Vec<&Host> = vault.hosts.iter().collect();
    if sort_mode != HostSortMode::Custom {
        hosts.sort_by(|a, b| cmp_hosts(a, b, sort_mode));
    }

    let inner = area.shrink2(vec2(13.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.add_space(18.0);
            ui.label(
                RichText::new(&*t!("hosts_heading"))
                    .font(theme::semibold(14.0))
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(6.0);

            let gap = if view_mode == HostViewMode::List {
                8.0
            } else {
                12.0
            };
            let card_h = crate::ui::components::card::CARD_HEIGHT;
            let width = ui.available_width();
            let cols = match view_mode {
                HostViewMode::List => 1,
                HostViewMode::Grid => (((width + gap) / (260.0 + gap)).floor() as usize).max(1),
            };
            let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
            let rows = hosts.len().div_ceil(cols);
            let (grid, _) =
                ui.allocate_exact_size(vec2(width, rows as f32 * (card_h + gap)), Sense::hover());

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
                let rel_x = (pos.x - grid.left()).max(0.0);
                let rel_y = (pos.y - grid.top()).max(0.0);
                let col = ((rel_x / (card_w + gap)).floor() as usize).min(cols - 1);
                let row = (rel_y / (card_h + gap)).floor() as usize;
                let candidate = (row * cols + col).min(hosts.len().saturating_sub(1));
                drag_state.target_idx = Some(candidate);
            }
            let mut drag_released = false;
            let mut dragged_card_label: Option<String> = None;

            let clip = ui.clip_rect();
            let stride = card_h + gap;
            let first_row = ((clip.top() - grid.top()) / stride).floor().max(0.0) as usize;
            let last_row =
                (((clip.bottom() - grid.top()) / stride).ceil().max(0.0) as usize).min(rows);
            let vis_start = (first_row * cols).min(hosts.len());
            let vis_end = (last_row * cols).min(hosts.len());
            if let Some(dragging_id) = drag_state.dragging_id
                && let Some(h) = hosts.iter().find(|h| h.id == dragging_id)
            {
                dragged_card_label = Some(h.label.clone());
            }

            for (idx, host) in hosts.iter().enumerate().take(vis_end).skip(vis_start) {
                let (row, col) = (idx / cols, idx % cols);
                let rect = Rect::from_min_size(
                    pos2(
                        grid.left() + col as f32 * (card_w + gap),
                        grid.top() + row as f32 * (card_h + gap),
                    ),
                    vec2(card_w, card_h),
                );
                let is_dragged = drag_state.dragging_id == Some(host.id);
                let is_drop_target = drag_state.dragging_id.is_some()
                    && !is_dragged
                    && drag_state.target_idx == Some(idx);
                let selected = selected_host_id == Some(host.id);

                let resp = crate::ui::components::card::render_item_card(
                    ui,
                    ("host_card", host.id),
                    rect,
                    &host.label,
                    &format!("ssh, {}", host.username),
                    selected,
                    true,
                    false,
                    |painter, badge| paint_os_tile(painter, badge, host.os, &host.source),
                );

                if resp.drag_started {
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
                        Color32::from_rgba_unmultiplied(0xE0, 0xE6, 0xEB, 120),
                    );
                } else if is_drop_target {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(crate::ui::components::card::CARD_CORNER_RADIUS),
                        Stroke::new(2.0_f32, theme::ACCENT_BLUE),
                        StrokeKind::Inside,
                    );
                }

                if resp.edit_clicked {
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
                        fg.rect_filled(
                            ghost_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(0xF6, 0xF8, 0xF9, 235),
                        );
                        fg.rect_stroke(
                            ghost_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.5_f32, theme::ACCENT_BLUE),
                            StrokeKind::Inside,
                        );
                        fg.text(
                            ghost_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            theme::semibold(13.0),
                            theme::TEXT_PRIMARY,
                        );
                    }
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }

                if drag_released || !ui.input(|i| i.pointer.any_down()) {
                    if let Some(new_index) = drag_state.target_idx {
                        let old_index = hosts.iter().position(|h| h.id == dragging_id);
                        if old_index.is_some() && old_index != Some(new_index) {
                            *action = HostGridAction::ReorderHost {
                                host_id: dragging_id,
                                new_index,
                            };
                        }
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
                            .color(theme::TEXT_MUTED),
                    );
                    if ui.small_button(&*t!("import_all")).clicked() {
                        *action = HostGridAction::ImportSshConfig;
                    }
                    if ui.small_button(&*t!("hide_all")).clicked() {
                        *action = HostGridAction::HideAllGhosts;
                    }
                    if hidden_ssh_count > 0
                        && ui
                            .small_button(&*t!("show_hidden", count = hidden_ssh_count))
                            .clicked()
                    {
                        *action = HostGridAction::RestoreHiddenGhosts;
                    }
                });
                ui.add_space(6.0);

                let ghost_rows = ghost_hosts.len().div_ceil(cols);
                let (ghost_grid, _) = ui.allocate_exact_size(
                    vec2(width, ghost_rows as f32 * (card_h + gap)),
                    Sense::hover(),
                );
                let painter = ui.painter();
                let ghost_clip = ui.clip_rect();
                let g_first_row = ((ghost_clip.top() - ghost_grid.top()) / stride)
                    .floor()
                    .max(0.0) as usize;
                let g_last_row = (((ghost_clip.bottom() - ghost_grid.top()) / stride)
                    .ceil()
                    .max(0.0) as usize)
                    .min(ghost_rows);
                let g_start = (g_first_row * cols).min(ghost_hosts.len());
                let g_end = (g_last_row * cols).min(ghost_hosts.len());
                let import_label = t!("import_btn");
                let hide_tooltip = t!("hide_btn");

                for (idx, host) in ghost_hosts.iter().enumerate().take(g_end).skip(g_start) {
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
                        theme::TEXT_MUTED,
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
                        &*import_label,
                        theme::medium(12.0),
                        if imp_resp.hovered() {
                            Color32::WHITE
                        } else {
                            theme::TEXT_PRIMARY
                        },
                    );
                    if imp_resp.clicked() {
                        *action = HostGridAction::ImportGhost(host.clone());
                    }

                    let hide_rect = Rect::from_center_size(
                        pos2(import_rect.left() - 6.0 - 13.0, rect.center().y),
                        vec2(26.0, 26.0),
                    );
                    let hide_resp = ui
                        .interact(
                            hide_rect,
                            ui.scope_id().with(("ghost_hide", &host.label, idx)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(&*hide_tooltip);
                    painter.rect_filled(
                        hide_rect,
                        CornerRadius::same(6),
                        if hide_resp.hovered() {
                            theme::shade(28)
                        } else {
                            theme::shade(18)
                        },
                    );
                    icons::paint(
                        painter,
                        hide_rect.center(),
                        regular::EYE_SLASH,
                        14.0,
                        if hide_resp.hovered() {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_MUTED
                        },
                        IconStyle::Regular,
                    );
                    if hide_resp.clicked() {
                        *action = HostGridAction::HideGhost(host.label.clone());
                    }

                    let tx = tile.right() + 12.0;
                    let max_w = (hide_rect.left() - tx - 8.0).max(40.0);
                    let label = painter.layout(
                        host.label.clone(),
                        theme::semibold(14.0),
                        theme::TEXT_MUTED,
                        max_w,
                    );
                    painter.galley(pos2(tx, rect.center().y - 18.0), label, theme::TEXT_MUTED);
                    painter.text(
                        pos2(tx, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        format!("ssh, {}@{}", host.username, host.hostname),
                        theme::regular(11.5),
                        theme::TEXT_PLACEHOLDER,
                    );
                }
            } else if hidden_ssh_count > 0 {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&*t!("hidden_ssh_summary", count = hidden_ssh_count))
                            .font(theme::regular(12.0))
                            .color(theme::TEXT_MUTED),
                    );
                    if ui
                        .small_button(&*t!("show_hidden", count = hidden_ssh_count))
                        .clicked()
                    {
                        *action = HostGridAction::RestoreHiddenGhosts;
                    }
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_host_grid(
    ui: &mut Ui,
    vault: &Vault,
    ghost_hosts: &[Host],
    hidden_ssh_count: usize,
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
    if vault.hosts.is_empty() && ghost_hosts.is_empty() {
        render_empty_state(ui, content, empty_host_input, lang, &mut action);
    } else {
        render_cards(
            ui,
            content,
            vault,
            ghost_hosts,
            hidden_ssh_count,
            selected_host_id,
            *view_mode,
            *sort_mode,
            lang,
            &mut action,
        );
    }

    let l_new_host = t!("new_host");
    let l_import_ssh = t!("import_ssh_config");
    let l_show_hidden = t!("show_hidden_ssh_config", count = hidden_ssh_count);
    let mut new_host_entries = vec![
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
    ];
    if hidden_ssh_count > 0 {
        new_host_entries.push(MenuEntry::Separator);
        new_host_entries.push(MenuEntry::item(
            2,
            MenuIcon::Phosphor(regular::EYE, IconStyle::Regular),
            &l_show_hidden,
            false,
        ));
    }
    if let Some(id) = render_popover_menu(
        ui.ctx(),
        "new_host_popover",
        new_host_btn_rect,
        260.0,
        new_host_menu_open,
        &new_host_entries,
    ) {
        action = match id {
            0 => HostGridAction::NewHost,
            1 => HostGridAction::ImportSshConfig,
            _ => HostGridAction::RestoreHiddenGhosts,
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
        204.0,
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
    let l_ctx_edit = t!("ctx_edit");
    let l_ctx_delete = t!("ctx_delete");
    if let Some(id) = render_context_menu(
        ui.ctx(),
        "host_context_menu",
        ctx_state.pos,
        176.0,
        &mut ctx_state.open,
        &[
            MenuEntry::item(
                0,
                MenuIcon::Phosphor(regular::TERMINAL_WINDOW, IconStyle::Regular),
                &l_ctx_connect,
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
            1 => HostGridAction::EditHost(host.clone()),
            _ => HostGridAction::DeleteHost(host.id),
        };
    }
    ui.ctx().data_mut(|d| d.insert_temp(ctx_menu_id, ctx_state));

    action
}
