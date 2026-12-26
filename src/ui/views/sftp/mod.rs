//! Symmetrical two-panel SFTP file browser UI (each side can be Local or any SSH host).

mod dialogs;
mod menus;
mod panel;
mod picker;
mod state;

pub use state::{
    PaneSide, PaneStatus, PaneViewInfo, PanelState, ReuploadChoice, SftpDialog, SftpTransfer,
    SftpUiState, SftpViewAction, join_path, parent_path,
};

use crate::i18n::Language;
use crate::storage::Host;
use crate::ui::media::icons::{self, IconStyle, fill, regular};
use crate::ui::theme;
use crate::ui::views::connecting::{ConnectingAction, render_connecting_screen};
use dialogs::render_action_dialog;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use menus::{render_actions_menu, render_context_menu};
use panel::{PanelAction, PanelBadge, render_file_panel};
use picker::{ErrorAction, PickerChoice, render_host_picker, render_remote_error};
use rust_i18n::t;

#[allow(clippy::too_many_arguments)]
pub fn render_sftp_view(
    ui: &mut Ui,
    left_panel: &mut PanelState,
    left_info: &PaneViewInfo<'_>,
    right_panel: &mut PanelState,
    right_info: &PaneViewInfo<'_>,
    hosts: &[Host],
    ui_state: &mut SftpUiState,
    lang: Language,
) -> SftpViewAction {
    let mut out = SftpViewAction::None;
    let total = ui.available_rect_before_wrap();

    ui.painter().rect_filled(total, 0.0, theme::bg_base());

    let bar_h = if ui_state.transfers.is_empty() {
        0.0
    } else {
        36.0
    };
    let panes_h = (total.height() - bar_h).max(160.0);
    let half_w = ((total.width() - 1.0) * 0.5).max(160.0);
    let left_rect = Rect::from_min_size(total.min, vec2(half_w, panes_h));
    let divider_x = left_rect.right();
    let right_rect = Rect::from_min_size(
        pos2(divider_x + 1.0, total.top()),
        vec2((total.width() - half_w - 1.0).max(160.0), panes_h),
    );

    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
    left_ui.set_clip_rect(left_rect);
    let left_act = render_pane(
        &mut left_ui,
        PaneSide::Left,
        left_panel,
        left_info,
        right_info.status.is_browsable(),
        hosts,
        ui_state,
        lang,
    );
    if !matches!(left_act, SftpViewAction::None) {
        out = left_act;
    }

    ui.painter().line_segment(
        [
            pos2(divider_x, total.top()),
            pos2(divider_x, total.bottom()),
        ],
        Stroke::new(1.0, theme::separator()),
    );

    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
    right_ui.set_clip_rect(right_rect);
    let right_act = render_pane(
        &mut right_ui,
        PaneSide::Right,
        right_panel,
        right_info,
        left_info.status.is_browsable(),
        hosts,
        ui_state,
        lang,
    );
    if !matches!(right_act, SftpViewAction::None) {
        out = right_act;
    }

    if let Some(drag_act) = render_drag_and_drop(
        ui,
        ui_state,
        left_rect,
        left_info.status.is_browsable(),
        right_rect,
        right_info.status.is_browsable(),
        lang,
    ) {
        out = drag_act;
    }

    if let Some(act) = render_actions_menu(
        ui.ctx(),
        ui_state,
        left_panel,
        left_info.status.is_browsable(),
        right_panel,
        right_info.status.is_browsable(),
        lang,
    ) {
        out = act;
    }

    if let Some(ctx_action) = render_context_menu(
        ui.ctx(),
        ui_state,
        left_panel,
        left_info.status.is_browsable(),
        right_panel,
        right_info.status.is_browsable(),
        lang,
    ) {
        out = ctx_action;
    }

    if let Some(dlg_action) =
        render_action_dialog(ui.ctx(), ui_state, left_panel, right_panel, lang)
    {
        out = dlg_action;
    }

    if let Some(t) = ui_state.transfers.last().cloned() {
        let bar_rect = Rect::from_min_max(pos2(total.left(), total.bottom() - 36.0), total.max);
        let p = ui.painter();
        p.rect_filled(bar_rect, 0.0, theme::sidebar_bg());
        p.line_segment(
            [bar_rect.left_top(), bar_rect.right_top()],
            Stroke::new(1.0, theme::separator()),
        );
        let frac = if t.total > 0 {
            (t.transferred as f32 / t.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let arrow = if t.is_upload { "↑" } else { "↓" };
        let stats = format!(
            "({} / {} — {:.0}%)",
            crate::core::sftp::format_size(Some(t.transferred), false),
            crate::core::sftp::format_size(Some(t.total), false),
            frac * 100.0
        );
        let cancel_rect = Rect::from_center_size(
            pos2(bar_rect.right() - 22.0, bar_rect.center().y),
            vec2(24.0, 24.0),
        );
        let prog_w = 180.0_f32.min((bar_rect.width() * 0.25).max(60.0));
        let prog_rect = Rect::from_min_size(
            pos2(
                cancel_rect.left() - prog_w - 10.0,
                bar_rect.center().y - 4.0,
            ),
            vec2(prog_w, 8.0),
        );
        let stats_galley = p.layout_no_wrap(stats, theme::regular(12.0), theme::text_muted());
        let stats_x = prog_rect.left() - stats_galley.size().x - 12.0;
        p.galley(
            pos2(stats_x, bar_rect.center().y - stats_galley.size().y * 0.5),
            stats_galley,
            theme::text_muted(),
        );

        let name_clip = Rect::from_min_max(
            pos2(bar_rect.left() + 14.0, bar_rect.top()),
            pos2(
                (stats_x - 10.0).max(bar_rect.left() + 40.0),
                bar_rect.bottom(),
            ),
        );
        p.with_clip_rect(name_clip).text(
            pos2(bar_rect.left() + 14.0, bar_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{arrow} {}", t.file_name),
            theme::medium(12.5),
            theme::text_primary(),
        );

        let c_resp = ui
            .interact(
                cancel_rect,
                Id::unique("sftp_cancel_transfer"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if c_resp.hovered() {
            ui.painter()
                .rect_filled(cancel_rect, CornerRadius::same(6), theme::shade(18));
        }
        icons::paint(
            ui.painter(),
            cancel_rect.center(),
            regular::X,
            13.0,
            if c_resp.hovered() {
                theme::danger()
            } else {
                theme::text_muted()
            },
            IconStyle::Regular,
        );
        ui.painter()
            .rect_filled(prog_rect, CornerRadius::same(4), theme::shade(22));
        if frac > 0.0 {
            let fill_rect = Rect::from_min_size(
                prog_rect.min,
                vec2((prog_rect.width() * frac).max(6.0), prog_rect.height()),
            );
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(4), theme::ACCENT_BLUE);
        }
        if c_resp.clicked() {
            crate::core::sftp::remote::cancel_transfer(t.id);
            ui_state.transfers.retain(|x| x.id != t.id);
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_pane(
    ui: &mut Ui,
    side: PaneSide,
    panel: &mut PanelState,
    info: &PaneViewInfo<'_>,
    other_browsable: bool,
    hosts: &[Host],
    ui_state: &mut SftpUiState,
    lang: Language,
) -> SftpViewAction {
    let panel_id = match side {
        PaneSide::Left => Id::unique("sftp_left_panel"),
        PaneSide::Right => Id::unique("sftp_right_panel"),
    };
    match info.status {
        PaneStatus::NoHost => match render_host_picker(ui, panel_id, hosts, lang) {
            PickerChoice::Local => SftpViewAction::SelectLocal(side),
            PickerChoice::Host(host) => SftpViewAction::SelectHost { side, host },
            PickerChoice::None => SftpViewAction::None,
        },
        PaneStatus::Connecting => match render_connecting_screen(
            ui,
            info.title,
            info.hostname,
            info.port,
            info.os,
            info.source,
            info.show_logs,
            info.logs,
            lang,
            false,
        ) {
            ConnectingAction::Close => SftpViewAction::ClosePane(side),
            ConnectingAction::ToggleLogs => SftpViewAction::ToggleLogs(side),
            ConnectingAction::None => SftpViewAction::None,
        },
        PaneStatus::Error(err) => match render_remote_error(ui, info.title, err, lang) {
            ErrorAction::Retry => SftpViewAction::RetryHost(side),
            ErrorAction::Close => SftpViewAction::ClosePane(side),
            ErrorAction::None => SftpViewAction::None,
        },
        PaneStatus::Local => {
            match render_file_panel(
                ui,
                panel_id,
                &t!("sftp_local"),
                PanelBadge::Local,
                panel,
                side,
                other_browsable,
                ui_state,
                lang,
            ) {
                PanelAction::Navigate(path) => SftpViewAction::Navigate { side, path },
                PanelAction::Refresh => SftpViewAction::Refresh(side),
                PanelAction::OpenTerminal => SftpViewAction::OpenTerminal(side),
                PanelAction::TransferSelected(entries) => {
                    SftpViewAction::CopyToTarget { from: side, entries }
                }
                PanelAction::None => SftpViewAction::None,
            }
        }
        PaneStatus::Connected => {
            let label = if info.title.is_empty() {
                info.hostname
            } else {
                info.title
            };
            match render_file_panel(
                ui,
                panel_id,
                label,
                PanelBadge::Remote {
                    os: info.os,
                    source: info.source,
                },
                panel,
                side,
                other_browsable,
                ui_state,
                lang,
            ) {
                PanelAction::Navigate(path) => SftpViewAction::Navigate { side, path },
                PanelAction::Refresh => SftpViewAction::Refresh(side),
                PanelAction::OpenTerminal => SftpViewAction::OpenTerminal(side),
                PanelAction::TransferSelected(entries) => {
                    SftpViewAction::CopyToTarget { from: side, entries }
                }
                PanelAction::None => SftpViewAction::None,
            }
        }
    }
}

fn render_drag_and_drop(
    ui: &mut Ui,
    ui_state: &mut SftpUiState,
    left_rect: Rect,
    left_browsable: bool,
    right_rect: Rect,
    right_browsable: bool,
    _lang: Language,
) -> Option<SftpViewAction> {
    let drag = ui_state.dragging.clone()?;
    let mut out = None;

    let target_side = drag.from.opposite();
    let target_browsable = match target_side {
        PaneSide::Left => left_browsable,
        PaneSide::Right => right_browsable,
    };
    let target_rect = match target_side {
        PaneSide::Left => left_rect,
        PaneSide::Right => right_rect,
    };

    if target_browsable {
        let drop_area = Rect::from_min_max(
            pos2(target_rect.left() + 10.0, target_rect.top() + 124.0),
            pos2(target_rect.right() - 10.0, target_rect.bottom() - 10.0),
        );
        let hovered_target = ui
            .ctx()
            .pointer_latest_pos()
            .is_some_and(|p| target_rect.contains(p));
        let p = ui.painter();
        p.rect_filled(
            drop_area,
            CornerRadius::same(12),
            theme::bg_base().gamma_multiply(if hovered_target { 0.85 } else { 0.7 }),
        );
        p.rect_stroke(
            drop_area,
            CornerRadius::same(12),
            Stroke::new(2.0, theme::text_primary()),
            egui::StrokeKind::Inside,
        );
        let center = drop_area.center();
        let icon_c = pos2(center.x, center.y - 18.0);
        let s_icon = Stroke::new(2.0, theme::text_primary());
        p.line_segment(
            [
                pos2(icon_c.x, icon_c.y - 14.0),
                pos2(icon_c.x, icon_c.y + 4.0),
            ],
            s_icon,
        );
        p.line_segment(
            [
                pos2(icon_c.x - 6.0, icon_c.y - 2.0),
                pos2(icon_c.x, icon_c.y + 4.0),
            ],
            s_icon,
        );
        p.line_segment(
            [
                pos2(icon_c.x + 6.0, icon_c.y - 2.0),
                pos2(icon_c.x, icon_c.y + 4.0),
            ],
            s_icon,
        );
        p.line_segment(
            [
                pos2(icon_c.x - 12.0, icon_c.y + 4.0),
                pos2(icon_c.x - 12.0, icon_c.y + 11.0),
            ],
            s_icon,
        );
        p.line_segment(
            [
                pos2(icon_c.x + 12.0, icon_c.y + 4.0),
                pos2(icon_c.x + 12.0, icon_c.y + 11.0),
            ],
            s_icon,
        );
        p.line_segment(
            [
                pos2(icon_c.x - 12.0, icon_c.y + 11.0),
                pos2(icon_c.x + 12.0, icon_c.y + 11.0),
            ],
            s_icon,
        );
        p.text(
            pos2(center.x, center.y + 16.0),
            Align2::CENTER_CENTER,
            &*t!("sftp_drop_here"),
            theme::semibold(15.0),
            theme::text_primary(),
        );
    }

    if let Some(pos) = ui.ctx().pointer_latest_pos() {
        egui::Area::new(Id::unique("sftp_drag_preview"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .fixed_pos(pos + vec2(12.0, 12.0))
            .show(ui.ctx(), |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(220.0, 38.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(6), theme::ACCENT_BLUE);
                let is_dir = drag.entries.len() == 1 && drag.entries[0].is_dir;
                let preview_label = if drag.entries.len() > 1 {
                    format!("{} ({})", drag.entries[0].name, drag.entries.len())
                } else {
                    drag.entries
                        .first()
                        .map(|e| e.name.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                icons::paint(
                    p,
                    pos2(r.left() + 18.0, r.center().y),
                    if is_dir {
                        fill::FOLDER_SIMPLE
                    } else {
                        regular::FILE
                    },
                    16.0,
                    Color32::WHITE,
                    if is_dir {
                        IconStyle::Fill
                    } else {
                        IconStyle::Regular
                    },
                );
                let text_clip = Rect::from_min_max(
                    pos2(r.left() + 34.0, r.top()),
                    pos2(r.right() - 10.0, r.bottom()),
                );
                p.with_clip_rect(text_clip).text(
                    pos2(r.left() + 34.0, r.center().y),
                    Align2::LEFT_CENTER,
                    preview_label,
                    theme::medium(13.0),
                    Color32::WHITE,
                );
            });
    }

    if ui.input(|i| i.pointer.any_released()) {
        if target_browsable
            && ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|p| target_rect.contains(p))
        {
            out = Some(SftpViewAction::CopyToTarget {
                from: drag.from,
                entries: drag.entries,
            });
        }
        ui_state.dragging = None;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sftp::FileEntry;
    use crate::storage::{HostSource, OsKind};

    fn test_entry(name: &str) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            is_dir: false,
            size: Some(42),
            modified: None,
            perms: "-rw-r--r--".to_string(),
            owner: None,
            group: None,
        }
    }

    fn run_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        left_panel: &mut PanelState,
        right_panel: &mut PanelState,
        ui_state: &mut SftpUiState,
    ) -> SftpViewAction {
        let mut action = SftpViewAction::None;
        let raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0))),
            events,
            ..Default::default()
        };
        let left_info = PaneViewInfo {
            status: &PaneStatus::Local,
            title: "Local",
            hostname: "",
            port: 22,
            os: OsKind::Linux,
            source: &HostSource::Manual,
            show_logs: false,
            logs: &[],
        };
        let right_info = PaneViewInfo {
            status: &PaneStatus::NoHost,
            title: "",
            hostname: "",
            port: 22,
            os: OsKind::Linux,
            source: &HostSource::Manual,
            show_logs: false,
            logs: &[],
        };
        let mut full_output = ctx.run_ui(raw_input, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    action = render_sftp_view(
                        ui,
                        left_panel,
                        &left_info,
                        right_panel,
                        &right_info,
                        &[],
                        ui_state,
                        Language::Fr,
                    );
                });
        });
        full_output.textures_delta.clear();
        action
    }

    #[test]
    fn right_click_preserves_multi_selection_and_triggers_bulk_delete() {
        let ctx = egui::Context::default();
        let mut left_panel = PanelState::new("/".to_string());
        left_panel.set_entries(vec![
            test_entry("a.txt"),
            test_entry("b.txt"),
            test_entry("c.txt"),
        ]);
        left_panel.selected = Some("b.txt".to_string());
        left_panel.selected_items.insert("a.txt".to_string());
        left_panel.selected_items.insert("b.txt".to_string());

        let mut right_panel = PanelState::new("/".to_string());
        let mut ui_state = SftpUiState::default();

        // Frame 1: initial layout so row widgets register their rects.
        run_frame(
            &ctx,
            vec![],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );

        // Header(48) + Nav(38) + Cols(30) = 116 -> row 0 ("a.txt") is [116..158], center = 137.
        let row_a_pos = pos2(120.0, 137.0);
        // Frame 2: right-click on already-selected "a.txt".
        run_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(row_a_pos),
                egui::Event::PointerButton {
                    pos: row_a_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: row_a_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );

        assert!(left_panel.selected_items.contains("a.txt"));
        assert!(left_panel.selected_items.contains("b.txt"));
        assert_eq!(left_panel.selected_items.len(), 2);
        assert!(ui_state.context_menu.is_some());

        // Frame 3: render context menu so its Area registers in foreground layer.
        run_frame(
            &ctx,
            vec![],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );
        assert!(ui_state.context_menu.is_some());

        // In context menu for multi-selection (6 items, ITEM_H = 34):
        // item 0 = copy, item 1 = rename, item 2 = delete -> center at menu_pos.y + 6 + 2.5 * 34 = +91.
        let delete_item_pos = pos2(row_a_pos.x + 40.0, row_a_pos.y + 91.0);
        run_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(delete_item_pos),
                egui::Event::PointerButton {
                    pos: delete_item_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: delete_item_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );

        assert_eq!(left_panel.selected_items.len(), 2);
        match &ui_state.dialog {
            Some(SftpDialog::DeleteConfirm { side, items }) => {
                assert_eq!(*side, PaneSide::Left);
                let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
                assert_eq!(names, vec!["a.txt", "b.txt"]);
            }
            other => panic!("expected DeleteConfirm dialog, got {other:?}"),
        }

        // Right-clicking an unselected row ("c.txt", row 2 -> y = 137 + 2*42 = 221) when no modal blocks
        // should switch selection to just "c.txt".
        ui_state.dialog = None;
        run_frame(
            &ctx,
            vec![],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );
        let row_c_pos = pos2(120.0, 221.0);
        run_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(row_c_pos),
                egui::Event::PointerButton {
                    pos: row_c_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: row_c_pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut left_panel,
            &mut right_panel,
            &mut ui_state,
        );
        assert_eq!(left_panel.selected_items.len(), 1);
        assert!(left_panel.selected_items.contains("c.txt"));
    }
}
