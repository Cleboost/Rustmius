//! Single file-browser panel (header, breadcrumbs, sortable columns, scrollable file list).

use super::state::{
    FOLDER_BLUE, PaneSide, PanelState, SftpActionsMenu, SftpContextMenu, SftpDialog, SftpDragState,
    SftpUiState, breadcrumb_segments, join_path, parent_path,
};
use crate::core::sftp::{FileEntry, SortColumn, entry_kind, format_modified, format_size};
use crate::i18n::Language;
use crate::storage::{HostSource, OsKind};
use crate::ui::media::icons::{self, IconStyle, bold, fill, regular};
use crate::ui::media::os_icons::paint_os_tile;
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

#[derive(Clone, Copy)]
pub(super) enum PanelBadge<'a> {
    Local,
    Remote { os: OsKind, source: &'a HostSource },
}

pub(super) enum PanelAction {
    None,
    Navigate(String),
    Refresh,
    OpenTerminal,
    TransferSelected(Vec<FileEntry>),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_file_panel(
    ui: &mut Ui,
    panel_id: Id,
    header_label: &str,
    badge: PanelBadge<'_>,
    state: &mut PanelState,
    side: PaneSide,
    other_browsable: bool,
    ui_state: &mut SftpUiState,
    _lang: Language,
) -> PanelAction {
    let mut action = PanelAction::None;
    let rect = ui.max_rect();
    let painter = ui.painter();

    // 1. Top header bar (48px)
    let header_rect = Rect::from_min_size(rect.min, vec2(rect.width(), 48.0));
    painter.rect_filled(header_rect, 0.0, theme::sidebar_bg());
    painter.line_segment(
        [header_rect.left_bottom(), header_rect.right_bottom()],
        Stroke::new(1.0, theme::separator()),
    );

    let badge_rect = Rect::from_min_size(
        pos2(header_rect.left() + 14.0, header_rect.center().y - 15.0),
        vec2(30.0, 30.0),
    );
    match badge {
        PanelBadge::Local => {
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(7),
                Color32::from_rgb(0x16, 0x4E, 0x7A),
            );
            icons::paint(
                painter,
                badge_rect.center(),
                regular::TERMINAL_WINDOW,
                16.0,
                Color32::WHITE,
                IconStyle::Regular,
            );
        }
        PanelBadge::Remote { os, source } => {
            paint_os_tile(painter, badge_rect, os, source);
        }
    }

    painter.text(
        pos2(badge_rect.right() + 10.0, header_rect.center().y),
        Align2::LEFT_CENTER,
        header_label,
        theme::semibold(13.5),
        theme::text_primary(),
    );

    // Right-side header controls: [Terminal (remote only)] + Filter + Actions ▾
    let mut right_x = header_rect.right() - 14.0;
    let actions_open = ui_state
        .actions_menu
        .as_ref()
        .is_some_and(|m| m.side == side);

    let actions_galley = painter.layout_no_wrap(
        t!("sftp_actions").to_string(),
        theme::medium(12.5),
        theme::text_primary(),
    );
    let actions_w = actions_galley.size().x + 26.0;
    right_x -= actions_w;
    let actions_rect = Rect::from_min_size(
        pos2(right_x, header_rect.center().y - 14.0),
        vec2(actions_w, 28.0),
    );
    let a_resp = ui
        .interact(actions_rect, panel_id.with("actions"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if actions_open || a_resp.hovered() {
        painter.rect_filled(actions_rect, CornerRadius::same(6), theme::shade(16));
    }
    painter.text(
        pos2(actions_rect.left() + 8.0, actions_rect.center().y),
        Align2::LEFT_CENTER,
        &*t!("sftp_actions"),
        theme::medium(12.5),
        theme::text_primary(),
    );
    icons::paint_rotated(
        painter,
        pos2(actions_rect.right() - 10.0, actions_rect.center().y),
        bold::CARET_DOWN,
        11.0,
        theme::text_muted(),
        IconStyle::Bold,
        if actions_open {
            std::f32::consts::PI
        } else {
            0.0
        },
    );
    if a_resp.clicked() {
        if actions_open {
            ui_state.actions_menu = None;
        } else {
            ui_state.context_menu = None;
            ui_state.actions_menu = Some(SftpActionsMenu {
                side,
                anchor: actions_rect,
                just_opened: true,
            });
        }
    }

    right_x -= 8.0;
    let filter_galley = painter.layout_no_wrap(
        t!("sftp_filter").to_string(),
        theme::medium(12.5),
        theme::text_primary(),
    );
    let collapsed_w = filter_galley.size().x + 28.0;
    let expanded_w = 165.0_f32;
    let filter_t =
        ui.ctx()
            .animate_bool_with_time(panel_id.with("filter_anim"), state.filter_open, 0.14);
    let filter_w = collapsed_w + (expanded_w - collapsed_w) * filter_t;
    right_x -= filter_w;
    let filter_rect = Rect::from_min_size(
        pos2(right_x, header_rect.center().y - 14.0),
        vec2(filter_w, 28.0),
    );

    if state.filter_open {
        painter.rect_filled(filter_rect, CornerRadius::same(6), theme::shade(12));
        icons::paint(
            painter,
            pos2(filter_rect.left() + 12.0, filter_rect.center().y),
            regular::SEARCH,
            13.0,
            theme::text_primary(),
            IconStyle::Regular,
        );
        let input_rect = Rect::from_min_max(
            pos2(filter_rect.left() + 24.0, filter_rect.top() + 3.0),
            pos2(filter_rect.right() - 6.0, filter_rect.bottom() - 3.0),
        );
        let mut input_ui = ui.new_child(egui::UiBuilder::new().max_rect(input_rect));
        let resp = input_ui.add(
            egui::TextEdit::singleline(&mut state.filter_query)
                .frame(egui::Frame::NONE)
                .font(theme::regular(12.5))
                .hint_text(&*t!("sftp_filter"))
                .desired_width(input_rect.width()),
        );
        if filter_t < 0.2 {
            resp.request_focus();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || (resp.lost_focus() && state.filter_query.trim().is_empty())
        {
            state.filter_query.clear();
            state.filter_open = false;
        }
    } else {
        let f_resp = ui
            .interact(filter_rect, panel_id.with("filter"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if f_resp.hovered() {
            painter.rect_filled(filter_rect, CornerRadius::same(6), theme::shade(16));
        }
        icons::paint(
            painter,
            pos2(filter_rect.left() + 12.0, filter_rect.center().y),
            regular::SEARCH,
            13.0,
            theme::text_primary(),
            IconStyle::Regular,
        );
        painter.text(
            pos2(filter_rect.left() + 23.0, filter_rect.center().y),
            Align2::LEFT_CENTER,
            &*t!("sftp_filter"),
            theme::medium(12.5),
            theme::text_primary(),
        );
        if f_resp.clicked() {
            state.filter_open = true;
        }
    }

    if matches!(badge, PanelBadge::Remote { .. }) {
        right_x -= 34.0;
        let term_rect = Rect::from_min_size(
            pos2(right_x, header_rect.center().y - 14.0),
            vec2(28.0, 28.0),
        );
        let t_resp = ui
            .interact(term_rect, panel_id.with("open_terminal"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(&*t!("sftp_open_terminal"));
        let bg = if t_resp.hovered() {
            theme::ACCENT_GREEN
        } else {
            theme::ACCENT_GREEN.gamma_multiply(0.18)
        };
        ui.painter()
            .rect_filled(term_rect, CornerRadius::same(6), bg);
        icons::paint(
            ui.painter(),
            term_rect.center(),
            regular::TERMINAL_WINDOW,
            14.0,
            if t_resp.hovered() {
                Color32::WHITE
            } else {
                theme::ACCENT_GREEN
            },
            IconStyle::Regular,
        );
        if t_resp.clicked() {
            action = PanelAction::OpenTerminal;
        }
    }
    let painter = ui.painter();

    // 2. Back / Forward + Breadcrumb bar + quick tools (38px)
    let nav_rect = Rect::from_min_size(
        pos2(rect.left(), header_rect.bottom()),
        vec2(rect.width(), 38.0),
    );
    painter.rect_filled(nav_rect, 0.0, theme::bg_base());
    let can_back = !state.history_back.is_empty();
    let can_fwd = !state.history_fwd.is_empty();

    // Quick-action icon buttons pinned to the right of the nav bar
    let mut tool_right = nav_rect.right() - 10.0;
    let tool_cy = nav_rect.center().y;
    let mut quick_tool = |id_tag: &str, glyph: &str, tip: &str, active: bool, enabled: bool| -> bool {
        tool_right -= 26.0;
        let btn = Rect::from_center_size(pos2(tool_right + 13.0, tool_cy), vec2(24.0, 24.0));
        let resp = ui.interact(
            btn,
            panel_id.with(id_tag),
            if enabled { Sense::click() } else { Sense::hover() },
        );
        let resp = if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        };
        let resp = resp.on_hover_text(tip);
        if enabled && (resp.hovered() || active) {
            let bg = if active {
                theme::accent().gamma_multiply(0.2)
            } else {
                theme::shade(16)
            };
            painter.rect_filled(btn, CornerRadius::same(5), bg);
        }
        let color = if !enabled {
            theme::text_disabled()
        } else if active || resp.hovered() {
            theme::accent()
        } else {
            theme::text_muted()
        };
        icons::paint(painter, btn.center(), glyph, 14.0, color, IconStyle::Regular);
        tool_right -= 2.0;
        enabled && resp.clicked()
    };

    if quick_tool("q_refresh", regular::REFRESH, &t!("sftp_btn_refresh"), false, true) {
        action = PanelAction::Refresh;
    }
    if quick_tool(
        "q_hidden",
        if state.show_hidden { regular::EYE } else { regular::EYE_SLASH },
        &t!("sftp_btn_hidden"),
        state.show_hidden,
        true,
    ) {
        state.show_hidden = !state.show_hidden;
    }
    if quick_tool("q_mkdir", regular::PLUS, &t!("sftp_btn_new_folder"), false, true) {
        ui_state.dialog = Some(SftpDialog::NewFolder {
            side,
            parent_path: state.path.clone(),
            name: String::new(),
        });
    }
    let selected_for_xfer = state.selected_entries();
    let can_transfer = other_browsable && !selected_for_xfer.is_empty();
    if quick_tool(
        "q_xfer",
        regular::ARROW_LINE_RIGHT,
        &t!("sftp_btn_transfer"),
        can_transfer,
        can_transfer,
    ) {
        action = PanelAction::TransferSelected(selected_for_xfer);
    }

    let back_rect = Rect::from_min_size(
        pos2(nav_rect.left() + 12.0, nav_rect.center().y - 12.0),
        vec2(24.0, 24.0),
    );
    let b_resp = ui.interact(
        back_rect,
        panel_id.with("back"),
        if can_back {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if can_back && b_resp.hovered() {
        painter.rect_filled(back_rect, CornerRadius::same(5), theme::shade(16));
    }
    icons::paint_rotated(
        painter,
        back_rect.center(),
        bold::CARET_DOWN,
        13.0,
        if can_back {
            theme::text_primary()
        } else {
            theme::text_disabled()
        },
        IconStyle::Bold,
        std::f32::consts::FRAC_PI_2,
    );
    if can_back
        && b_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        && let Some(target) = state.back()
    {
        action = PanelAction::Navigate(target);
    }

    let fwd_rect = Rect::from_min_size(
        pos2(back_rect.right() + 4.0, nav_rect.center().y - 12.0),
        vec2(24.0, 24.0),
    );
    let fw_resp = ui.interact(
        fwd_rect,
        panel_id.with("fwd"),
        if can_fwd {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if can_fwd && fw_resp.hovered() {
        painter.rect_filled(fwd_rect, CornerRadius::same(5), theme::shade(16));
    }
    icons::paint_rotated(
        painter,
        fwd_rect.center(),
        bold::CARET_DOWN,
        13.0,
        if can_fwd {
            theme::text_primary()
        } else {
            theme::text_disabled()
        },
        IconStyle::Bold,
        -std::f32::consts::FRAC_PI_2,
    );
    if can_fwd
        && fw_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        && let Some(target) = state.forward()
    {
        action = PanelAction::Navigate(target);
    }

    let segments = breadcrumb_segments(&state.path);
    let mut bx = fwd_rect.right() + 10.0;
    let by = nav_rect.center().y;
    let max_bx = (tool_right - 8.0).max(bx);
    for (idx, (label, seg_path)) in segments.iter().enumerate() {
        if bx >= max_bx {
            break;
        }
        if idx > 0 {
            icons::paint_rotated(
                painter,
                pos2(bx + 4.0, by),
                bold::CARET_DOWN,
                10.0,
                theme::text_muted(),
                IconStyle::Bold,
                -std::f32::consts::FRAC_PI_2,
            );
            bx += 12.0;
        }
        let text_galley =
            painter.layout_no_wrap(label.clone(), theme::regular(12.5), theme::text_primary());
        let seg_w = (18.0 + text_galley.size().x + 8.0).min((max_bx - bx).max(0.0));
        if seg_w < 20.0 {
            break;
        }
        let seg_rect = Rect::from_min_size(pos2(bx, by - 12.0), vec2(seg_w, 24.0));
        let seg_resp = ui
            .interact(seg_rect, panel_id.with(("crumb", idx)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if seg_resp.hovered() {
            painter.rect_filled(seg_rect, CornerRadius::same(5), theme::shade(14));
        }
        icons::paint(
            painter,
            pos2(seg_rect.left() + 10.0, by),
            fill::FOLDER_SIMPLE,
            14.0,
            FOLDER_BLUE,
            IconStyle::Fill,
        );
        painter.text(
            pos2(seg_rect.left() + 20.0, by),
            Align2::LEFT_CENTER,
            label,
            theme::regular(12.5),
            theme::text_primary(),
        );
        if seg_resp.clicked() && *seg_path != state.path {
            state.navigate(seg_path.clone());
            action = PanelAction::Navigate(seg_path.clone());
        }
        bx += seg_w + 2.0;
    }

    // 3. Sortable table column headers (30px)
    let cols_rect = Rect::from_min_size(
        pos2(rect.left(), nav_rect.bottom()),
        vec2(rect.width(), 30.0),
    );
    painter.rect_filled(cols_rect, 0.0, theme::shade(10));
    painter.line_segment(
        [cols_rect.left_bottom(), cols_rect.right_bottom()],
        Stroke::new(1.0, theme::separator()),
    );

    let w = cols_rect.width();
    let c0 = cols_rect.left();
    let c1 = c0 + w * 0.45;
    let c2 = c0 + w * 0.70;
    let c3 = c0 + w * 0.85;
    let c4 = cols_rect.right();

    let col_defs = [
        (SortColumn::Name, &*t!("sftp_col_name"), c0, c1, true),
        (
            SortColumn::DateModified,
            &*t!("sftp_col_date"),
            c1,
            c2,
            true,
        ),
        (SortColumn::Size, &*t!("sftp_col_size"), c2, c3, true),
        (SortColumn::Kind, &*t!("sftp_col_kind"), c3, c4, false),
    ];

    for (idx, (col, title, x0, x1, has_sep)) in col_defs.into_iter().enumerate() {
        let cell = Rect::from_min_max(pos2(x0, cols_rect.top()), pos2(x1, cols_rect.bottom()));
        let resp = ui
            .interact(cell, panel_id.with(("col", idx)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            painter.rect_filled(cell, 0.0, theme::shade(12));
        }
        let text_x = cell.left() + 14.0;
        let galley = painter.layout_no_wrap(
            title.to_string(),
            theme::medium(12.0),
            theme::text_primary(),
        );
        painter.galley(
            pos2(text_x, cell.center().y - galley.size().y * 0.5),
            galley.clone(),
            theme::text_primary(),
        );
        if state.sort.0 == col {
            let angle = if state.sort.1 {
                0.0
            } else {
                std::f32::consts::PI
            };
            icons::paint_rotated(
                painter,
                pos2(text_x + galley.size().x + 10.0, cell.center().y),
                bold::CARET_DOWN,
                10.0,
                theme::text_muted(),
                IconStyle::Bold,
                angle,
            );
        }
        if has_sep {
            painter.line_segment(
                [
                    pos2(x1, cols_rect.top() + 5.0),
                    pos2(x1, cols_rect.bottom() - 5.0),
                ],
                Stroke::new(1.0, theme::shade(20)),
            );
        }
        if resp.clicked() {
            state.toggle_sort(col);
        }
    }

    // 4. Error banner (optional) + Scrollable rows
    let mut body_top = cols_rect.bottom();
    if let Some(err) = &state.error {
        let err_rect = Rect::from_min_size(pos2(rect.left(), body_top), vec2(rect.width(), 28.0));
        painter.rect_filled(
            err_rect,
            0.0,
            Color32::from_rgba_unmultiplied(220, 60, 60, 32),
        );
        painter.text(
            pos2(err_rect.left() + 14.0, err_rect.center().y),
            Align2::LEFT_CENTER,
            err,
            theme::regular(12.0),
            theme::danger(),
        );
        body_top = err_rect.bottom();
    }

    let body_rect = Rect::from_min_max(pos2(rect.left(), body_top), rect.max);
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
    list_ui.set_clip_rect(body_rect);

    let has_parent = parent_path(&state.path).is_some();
    let row_h = 42.0;

    egui::ScrollArea::vertical()
        .id_salt(panel_id.with("scroll"))
        .auto_shrink([false, false])
        .show(&mut list_ui, |ui| {
            ui.set_min_width(body_rect.width());
            let mut parent_clicked = false;
            if has_parent {
                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(body_rect.width(), row_h), Sense::click());
                let resp = resp.on_hover_text(&*t!("sftp_parent_dir"));
                let p = ui.painter();
                if state.selected.as_deref() == Some("..") {
                    p.rect_filled(row_rect, 0.0, theme::ACCENT_BLUE.linear_multiply(0.14));
                } else if resp.hovered() {
                    p.rect_filled(row_rect, 0.0, theme::shade(10));
                }
                icons::paint(
                    p,
                    pos2(row_rect.left() + 24.0, row_rect.center().y),
                    fill::FOLDER_SIMPLE,
                    19.0,
                    FOLDER_BLUE,
                    IconStyle::Fill,
                );
                p.text(
                    pos2(row_rect.left() + 44.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    "..",
                    theme::regular(13.0),
                    theme::text_primary(),
                );
                if resp.clicked() {
                    parent_clicked = true;
                    state.selected = Some("..".to_string());
                    state.selected_items.clear();
                }
                if resp.double_clicked()
                    && let Some(target) = state.up()
                {
                    action = PanelAction::Navigate(target);
                }
            }

            if state.loading && state.entries.is_empty() {
                ui.add_space(24.0);
                ui.centered_and_justified(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&*t!("sftp_loading"))
                                .font(theme::regular(13.0))
                                .color(theme::text_muted()),
                        )
                        .selectable(false),
                    );
                });
                return;
            }

            let visible: Vec<FileEntry> = state.visible_entries().into_iter().cloned().collect();
            if !state.loading && visible.is_empty() {
                ui.add_space(24.0);
                ui.centered_and_justified(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&*t!("sftp_empty_dir"))
                                .font(theme::regular(13.0))
                                .color(theme::text_muted()),
                        )
                        .selectable(false),
                    );
                });
            }

            let mut double_clicked_dir: Option<String> = None;
            let mut clicked_name: Option<String> = None;
            let mut right_clicked_unselected: Option<String> = None;
            let mut row_right_clicked = false;

            for entry in &visible {
                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(body_rect.width(), row_h), Sense::click_and_drag());
                if !ui.is_rect_visible(row_rect) {
                    continue;
                }
                let p = ui.painter();
                let is_selected = state.selected.as_deref() == Some(entry.name.as_str())
                    || state.selected_items.contains(&entry.name);
                if is_selected {
                    p.rect_filled(row_rect, 0.0, theme::ACCENT_BLUE);
                } else if resp.hovered() {
                    p.rect_filled(row_rect, 0.0, theme::shade(10));
                }

                let primary_col = if is_selected {
                    Color32::WHITE
                } else {
                    theme::text_primary()
                };
                let muted_col = if is_selected {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                } else {
                    theme::text_muted()
                };

                let icon_pos = pos2(row_rect.left() + 24.0, row_rect.center().y);
                if entry.is_dir {
                    icons::paint(
                        p,
                        icon_pos,
                        fill::FOLDER_SIMPLE,
                        19.0,
                        if is_selected {
                            Color32::from_rgb(0x88, 0xCC, 0xFF)
                        } else {
                            FOLDER_BLUE
                        },
                        IconStyle::Fill,
                    );
                } else {
                    icons::paint(
                        p,
                        icon_pos,
                        regular::FILE,
                        18.0,
                        muted_col,
                        IconStyle::Regular,
                    );
                }

                let name_x = row_rect.left() + 44.0;
                let max_name_w = (c1 - name_x - 8.0).max(40.0);
                let name_rect = Rect::from_min_max(
                    pos2(name_x, row_rect.top()),
                    pos2(name_x + max_name_w, row_rect.bottom()),
                );
                let name_painter = p.with_clip_rect(name_rect);
                name_painter.text(
                    pos2(name_x, row_rect.top() + 14.0),
                    Align2::LEFT_CENTER,
                    &entry.name,
                    theme::regular(13.0),
                    primary_col,
                );
                name_painter.text(
                    pos2(name_x, row_rect.top() + 29.0),
                    Align2::LEFT_CENTER,
                    &entry.perms,
                    theme::regular(10.5),
                    muted_col,
                );

                p.text(
                    pos2(c1 + 14.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    format_modified(entry.modified),
                    theme::regular(12.0),
                    muted_col,
                );
                p.text(
                    pos2(c2 + 14.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    format_size(entry.size, entry.is_dir),
                    theme::regular(12.0),
                    muted_col,
                );
                p.text(
                    pos2(c3 + 14.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    entry_kind(&entry.name, entry.is_dir, &t!("sftp_kind_folder")),
                    theme::regular(12.0),
                    muted_col,
                );

                if resp.clicked() {
                    clicked_name = Some(entry.name.clone());
                }
                if resp.drag_started() {
                    let entries = if state.selected_items.contains(&entry.name)
                        && state.selected_items.len() > 1
                    {
                        state.selected_entries()
                    } else {
                        clicked_name = Some(entry.name.clone());
                        vec![entry.clone()]
                    };
                    ui_state.dragging = Some(SftpDragState {
                        from: side,
                        entries,
                    });
                }
                if resp.secondary_clicked() {
                    if is_selected {
                        if !state.selected_items.contains(&entry.name) {
                            state.selected_items.insert(entry.name.clone());
                        }
                    } else {
                        right_clicked_unselected = Some(entry.name.clone());
                    }
                    row_right_clicked = true;
                    ui_state.actions_menu = None;
                    if let Some(pos) = ui.ctx().pointer_latest_pos() {
                        ui_state.context_menu = Some(SftpContextMenu {
                            side,
                            pos,
                            target: Some(entry.clone()),
                            just_opened: true,
                        });
                    }
                }
                if entry.is_dir && resp.double_clicked() {
                    double_clicked_dir = Some(entry.name.clone());
                }
            }

            let no_overlay = ui_state.dialog.is_none()
                && ui_state.context_menu.is_none()
                && ui_state.actions_menu.is_none();

            if no_overlay
                && !row_right_clicked
                && !parent_clicked
                && clicked_name.is_none()
                && ui.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked())
                && ui.rect_contains_pointer(body_rect)
            {
                state.selected = None;
                state.selected_items.clear();
            }

            if ui_state.dialog.is_none()
                && !row_right_clicked
                && ui.input(|i| i.pointer.secondary_clicked())
                && ui.rect_contains_pointer(body_rect)
                && let Some(pos) = ui.ctx().pointer_latest_pos()
            {
                state.selected = None;
                state.selected_items.clear();
                ui_state.actions_menu = None;
                ui_state.context_menu = Some(SftpContextMenu {
                    side,
                    pos,
                    target: None,
                    just_opened: true,
                });
            }

            let shift_held = ui.input(|i| i.modifiers.shift);
            let cmd_held = ui.input(|i| i.modifiers.command);
            if let Some(name) = right_clicked_unselected {
                state.selected = Some(name.clone());
                state.selected_items.clear();
                state.selected_items.insert(name);
            } else if let Some(name) = clicked_name {
                if shift_held && let Some(anchor) = &state.selected {
                    let a_idx = visible.iter().position(|e| &e.name == anchor);
                    let b_idx = visible.iter().position(|e| e.name == name);
                    if let (Some(a), Some(b)) = (a_idx, b_idx) {
                        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                        state.selected_items.clear();
                        for e in &visible[lo..=hi] {
                            state.selected_items.insert(e.name.clone());
                        }
                    } else {
                        state.selected = Some(name.clone());
                        state.selected_items.clear();
                        state.selected_items.insert(name);
                    }
                } else if cmd_held {
                    if state.selected_items.remove(&name) {
                        if state.selected.as_deref() == Some(name.as_str()) {
                            state.selected = state.selected_items.iter().next().cloned();
                        }
                    } else {
                        state.selected_items.insert(name.clone());
                        state.selected = Some(name);
                    }
                } else {
                    state.selected = Some(name.clone());
                    state.selected_items.clear();
                    state.selected_items.insert(name);
                }
            }
            if let Some(dir_name) = double_clicked_dir {
                let next = join_path(&state.path, &dir_name);
                state.navigate(next.clone());
                action = PanelAction::Navigate(next);
            }
        });

    action
}
