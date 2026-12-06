//! Symmetrical two-panel SFTP file browser UI (each side can be Local or any SSH host).

mod dialogs;
mod menus;
mod panel;
mod picker;
mod state;

pub use state::{
    PaneSide, PaneStatus, PaneViewInfo, PanelState, ReuploadChoice, SftpDialog, SftpUiState,
    SftpViewAction, join_path, parent_path,
};

use crate::i18n::{Language, tr};
use crate::storage::Host;
use crate::ui::connecting::{ConnectingAction, render_connecting_screen};
use crate::ui::icons::{self, IconStyle, fill, regular};
use crate::ui::theme;
use dialogs::render_action_dialog;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use menus::{render_actions_menu, render_context_menu};
use panel::{PanelAction, PanelBadge, render_file_panel};
use picker::{ErrorAction, PickerChoice, render_host_picker, render_remote_error};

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

    ui.painter().rect_filled(total, 0.0, theme::light(48));

    let half_w = ((total.width() - 1.0) * 0.5).max(160.0);
    let left_rect = Rect::from_min_size(total.min, vec2(half_w, total.height()));
    let divider_x = left_rect.right();
    let right_rect = Rect::from_min_size(
        pos2(divider_x + 1.0, total.top()),
        vec2((total.width() - half_w - 1.0).max(160.0), total.height()),
    );

    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
    left_ui.set_clip_rect(left_rect);
    let left_act = render_pane(
        &mut left_ui,
        PaneSide::Left,
        left_panel,
        left_info,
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
        Stroke::new(1.0, theme::SEPARATOR),
    );

    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
    right_ui.set_clip_rect(right_rect);
    let right_act = render_pane(
        &mut right_ui,
        PaneSide::Right,
        right_panel,
        right_info,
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

    out
}

fn render_pane(
    ui: &mut Ui,
    side: PaneSide,
    panel: &mut PanelState,
    info: &PaneViewInfo<'_>,
    hosts: &[Host],
    ui_state: &mut SftpUiState,
    lang: Language,
) -> SftpViewAction {
    let s = tr(lang);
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
                s.sftp_local,
                PanelBadge::Local,
                panel,
                side,
                ui_state,
                lang,
            ) {
                PanelAction::Navigate(path) => SftpViewAction::Navigate { side, path },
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
                ui_state,
                lang,
            ) {
                PanelAction::Navigate(path) => SftpViewAction::Navigate { side, path },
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
    lang: Language,
) -> Option<SftpViewAction> {
    let drag = ui_state.dragging.clone()?;
    let s = tr(lang);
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
            Color32::from_rgba_unmultiplied(232, 238, 241, if hovered_target { 215 } else { 175 }),
        );
        p.rect_stroke(
            drop_area,
            CornerRadius::same(12),
            Stroke::new(2.0, theme::TEXT_PRIMARY),
            egui::StrokeKind::Inside,
        );
        let center = drop_area.center();
        let icon_c = pos2(center.x, center.y - 18.0);
        let s_icon = Stroke::new(2.0, theme::TEXT_PRIMARY);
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
            s.sftp_drop_here,
            theme::semibold(15.0),
            theme::TEXT_PRIMARY,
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
                icons::paint(
                    p,
                    pos2(r.left() + 18.0, r.center().y),
                    if drag.entry.is_dir {
                        fill::FOLDER_SIMPLE
                    } else {
                        regular::FILE
                    },
                    16.0,
                    Color32::WHITE,
                    if drag.entry.is_dir {
                        IconStyle::Fill
                    } else {
                        IconStyle::Regular
                    },
                );
                p.text(
                    pos2(r.left() + 34.0, r.center().y),
                    Align2::LEFT_CENTER,
                    &drag.entry.name,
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
                entry: drag.entry,
            });
        }
        ui_state.dragging = None;
    }

    out
}
