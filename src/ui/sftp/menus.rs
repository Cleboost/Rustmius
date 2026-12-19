//! Context menu and Actions dropdown popovers for SFTP panels.

use super::state::{
    DeleteItem, PaneSide, PanelState, SftpDialog, SftpUiState, SftpViewAction, join_path,
    parse_perms_mode,
};
use crate::i18n::Language;
use crate::ui::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

const ITEM_H: f32 = 34.0;
const MENU_W: f32 = 236.0;

fn paint_menu_card(p: &egui::Painter, rect: Rect) {
    p.rect_filled(
        rect.translate(vec2(0.0, 4.0)),
        CornerRadius::same(10),
        Color32::from_black_alpha(35),
    );
    p.rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgb(0xE8, 0xED, 0xEF),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, theme::SEPARATOR),
        egui::StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_menu_item(
    ui: &mut Ui,
    rect: Rect,
    cur_y: &mut f32,
    id_ns: &str,
    id_suffix: &str,
    label: &str,
    enabled: bool,
    danger: bool,
) -> bool {
    let item_rect =
        Rect::from_min_size(pos2(rect.left() + 6.0, *cur_y), vec2(MENU_W - 12.0, ITEM_H));
    *cur_y += ITEM_H;
    let resp = ui.interact(
        item_rect,
        Id::unique((id_ns, id_suffix)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(item_rect, CornerRadius::same(6), theme::shade(16));
    }
    let color = if !enabled {
        theme::TEXT_DISABLED
    } else if danger {
        theme::DANGER
    } else {
        theme::TEXT_PRIMARY
    };
    let icon = match id_suffix {
        "open" => regular::FOLDER_SIMPLE,
        "open_with" => regular::ARROW_SQUARE_OUT,
        "copy" => regular::COPY,
        "rename" => regular::PENCIL_SIMPLE,
        "delete" => regular::TRASH,
        "refresh" => regular::REFRESH,
        "new_folder" => regular::PLUS,
        "hidden" => regular::EYE,
        "perms" => regular::LOCK,
        "select_all" => regular::CHECK,
        "close" => regular::X,
        _ => regular::FILE,
    };
    icons::paint(
        p,
        pos2(item_rect.left() + 18.0, item_rect.center().y),
        icon,
        14.0,
        color,
        IconStyle::Regular,
    );
    p.text(
        pos2(item_rect.left() + 34.0, item_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::regular(13.0),
        color,
    );
    enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
}

pub(super) fn render_actions_menu(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &mut PanelState,
    left_browsable: bool,
    right_panel: &mut PanelState,
    right_browsable: bool,
    _lang: Language,
) -> Option<SftpViewAction> {
    let menu = ui_state.actions_menu.clone()?;
    let mut out = None;
    let mut close_menu = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui_state.actions_menu = None;
        return None;
    }

    let other_browsable = match menu.side {
        PaneSide::Left => right_browsable,
        PaneSide::Right => left_browsable,
    };
    let panel = match menu.side {
        PaneSide::Left => left_panel,
        PaneSide::Right => right_panel,
    };
    let selected = panel.selected_entries();
    let single_entry = (selected.len() == 1).then(|| selected[0].clone());
    let has_sel = !selected.is_empty();
    let has_single = single_entry.is_some();
    let can_open = single_entry.as_ref().is_some_and(|e| e.is_dir);

    let menu_h = 11.0 * ITEM_H + 12.0;
    let screen = ctx.content_rect();
    let x = (menu.anchor.right() - MENU_W)
        .min(screen.right() - MENU_W - 8.0)
        .max(8.0);
    let y = (menu.anchor.bottom() + 4.0)
        .min(screen.bottom() - menu_h - 8.0)
        .max(8.0);
    let menu_rect = Rect::from_min_size(pos2(x, y), vec2(MENU_W, menu_h));

    let area_resp = egui::Area::new(Id::unique("sftp_actions_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
            paint_menu_card(ui.painter(), rect);
            let mut y = rect.top() + 6.0;

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "open",
                &*t!("sftp_ctx_open"),
                can_open,
                false,
            ) && let Some(entry) = &single_entry
            {
                let next = join_path(&panel.path, &entry.name);
                panel.navigate(next.clone());
                out = Some(SftpViewAction::Navigate {
                    side: menu.side,
                    path: next,
                });
                close_menu = true;
            }

            let can_open_with = single_entry.as_ref().is_some_and(|e| !e.is_dir);
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "open_with",
                &*t!("sftp_ctx_open_with"),
                can_open_with,
                false,
            ) && let Some(entry) = single_entry.clone()
            {
                out = Some(SftpViewAction::OpenWith {
                    side: menu.side,
                    entry,
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "copy",
                &*t!("sftp_ctx_copy_to_target"),
                has_sel && other_browsable,
                false,
            ) {
                out = Some(SftpViewAction::CopyToTarget {
                    from: menu.side,
                    entries: selected.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "rename",
                &*t!("sftp_ctx_rename"),
                has_single,
                false,
            ) && let Some(entry) = &single_entry
            {
                ui_state.dialog = Some(SftpDialog::Rename {
                    side: menu.side,
                    old_path: join_path(&panel.path, &entry.name),
                    new_name: entry.name.clone(),
                });
                close_menu = true;
            }

            let act_delete_label = if selected.len() > 1 {
                format!("{} ({})", &*t!("sftp_ctx_delete"), selected.len())
            } else {
                t!("sftp_ctx_delete").to_string()
            };
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "delete",
                &act_delete_label,
                has_sel,
                true,
            ) {
                ui_state.dialog = Some(SftpDialog::DeleteConfirm {
                    side: menu.side,
                    items: selected
                        .iter()
                        .map(|entry| DeleteItem {
                            path: join_path(&panel.path, &entry.name),
                            name: entry.name.clone(),
                            is_dir: entry.is_dir,
                        })
                        .collect(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "refresh",
                &*t!("sftp_ctx_refresh"),
                true,
                false,
            ) {
                out = Some(SftpViewAction::Refresh(menu.side));
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "new_folder",
                &*t!("sftp_ctx_new_folder"),
                true,
                false,
            ) {
                ui_state.dialog = Some(SftpDialog::NewFolder {
                    side: menu.side,
                    parent_path: panel.path.clone(),
                    name: String::new(),
                });
                close_menu = true;
            }

            let hidden_lbl = if panel.show_hidden {
                &*t!("sftp_hide_hidden")
            } else {
                &*t!("sftp_show_hidden")
            };
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "hidden",
                &hidden_lbl,
                true,
                false,
            ) {
                panel.show_hidden = !panel.show_hidden;
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "perms",
                &*t!("sftp_ctx_edit_perms"),
                has_single,
                false,
            ) && let Some(entry) = &single_entry
            {
                ui_state.dialog = Some(SftpDialog::EditPermissions {
                    side: menu.side,
                    path: join_path(&panel.path, &entry.name),
                    parent_path: panel.path.clone(),
                    mode_bits: parse_perms_mode(&entry.perms, entry.is_dir),
                    owner: entry.owner.clone().unwrap_or_else(|| "--".to_string()),
                    group: entry.group.clone().unwrap_or_else(|| "--".to_string()),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "select_all",
                &*t!("sftp_select_all"),
                true,
                false,
            ) {
                let names: Vec<String> = panel
                    .visible_entries()
                    .into_iter()
                    .map(|e| e.name.clone())
                    .collect();
                panel.selected_items.clear();
                panel.selected = names.first().cloned();
                for n in names {
                    panel.selected_items.insert(n);
                }
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "close",
                &*t!("close"),
                true,
                true,
            ) {
                out = Some(SftpViewAction::ClosePane(menu.side));
                close_menu = true;
            }
        });

    if close_menu || (!menu.just_opened && area_resp.response.clicked_elsewhere()) {
        ui_state.actions_menu = None;
    } else if let Some(m) = &mut ui_state.actions_menu {
        m.just_opened = false;
    }

    out
}

pub(super) fn render_context_menu(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &PanelState,
    left_browsable: bool,
    right_panel: &PanelState,
    right_browsable: bool,
    _lang: Language,
) -> Option<SftpViewAction> {
    let menu = ui_state.context_menu.clone()?;
    let mut out = None;
    let mut close_menu = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui_state.context_menu = None;
        return None;
    }

    let other_browsable = match menu.side {
        PaneSide::Left => right_browsable,
        PaneSide::Right => left_browsable,
    };
    let panel = match menu.side {
        PaneSide::Left => left_panel,
        PaneSide::Right => right_panel,
    };
    let panel_path = &panel.path;
    let selected_entries = if let Some(target) = &menu.target {
        let mut entries = panel.selected_entries();
        if entries.is_empty() {
            entries.push(target.clone());
        }
        entries
    } else {
        Vec::new()
    };

    let is_target = !selected_entries.is_empty();
    let single_entry = (selected_entries.len() == 1).then(|| &selected_entries[0]);
    let is_single_file = single_entry.is_some_and(|e| !e.is_dir);
    let item_count = if is_single_file {
        7
    } else if is_target {
        6
    } else {
        8
    };
    let menu_h = item_count as f32 * ITEM_H + 12.0;

    let screen = ctx.content_rect();
    let x = menu.pos.x.min(screen.right() - MENU_W - 8.0).max(8.0);
    let y = menu.pos.y.min(screen.bottom() - menu_h - 8.0).max(8.0);
    let menu_rect = Rect::from_min_size(pos2(x, y), vec2(MENU_W, menu_h));

    let area_resp = egui::Area::new(Id::unique("sftp_ctx_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
            paint_menu_card(ui.painter(), rect);
            let mut y = rect.top() + 6.0;

            if !is_target {
                let _ = draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open",
                    &*t!("sftp_ctx_open"),
                    false,
                    false,
                );
                let _ = draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open_with",
                    &*t!("sftp_ctx_open_with"),
                    false,
                    false,
                );
            } else if is_single_file
                && draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open_with",
                    &*t!("sftp_ctx_open_with"),
                    true,
                    false,
                )
                && let Some(entry) = single_entry
            {
                out = Some(SftpViewAction::OpenWith {
                    side: menu.side,
                    entry: entry.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "copy",
                &*t!("sftp_ctx_copy_to_target"),
                is_target && other_browsable,
                false,
            ) {
                out = Some(SftpViewAction::CopyToTarget {
                    from: menu.side,
                    entries: selected_entries.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "rename",
                &*t!("sftp_ctx_rename"),
                single_entry.is_some(),
                false,
            ) && let Some(entry) = single_entry
            {
                ui_state.dialog = Some(SftpDialog::Rename {
                    side: menu.side,
                    old_path: join_path(panel_path, &entry.name),
                    new_name: entry.name.clone(),
                });
                close_menu = true;
            }

            let ctx_delete_label = if selected_entries.len() > 1 {
                format!("{} ({})", &*t!("sftp_ctx_delete"), selected_entries.len())
            } else {
                t!("sftp_ctx_delete").to_string()
            };
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "delete",
                &ctx_delete_label,
                is_target,
                true,
            ) {
                ui_state.dialog = Some(SftpDialog::DeleteConfirm {
                    side: menu.side,
                    items: selected_entries
                        .iter()
                        .map(|entry| DeleteItem {
                            path: join_path(panel_path, &entry.name),
                            name: entry.name.clone(),
                            is_dir: entry.is_dir,
                        })
                        .collect(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "refresh",
                &*t!("sftp_ctx_refresh"),
                true,
                false,
            ) {
                out = Some(SftpViewAction::Refresh(menu.side));
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "new_folder",
                &*t!("sftp_ctx_new_folder"),
                true,
                false,
            ) {
                ui_state.dialog = Some(SftpDialog::NewFolder {
                    side: menu.side,
                    parent_path: panel_path.clone(),
                    name: String::new(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "perms",
                &*t!("sftp_ctx_edit_perms"),
                single_entry.is_some(),
                false,
            ) && let Some(entry) = single_entry
            {
                ui_state.dialog = Some(SftpDialog::EditPermissions {
                    side: menu.side,
                    path: join_path(panel_path, &entry.name),
                    parent_path: panel_path.clone(),
                    mode_bits: parse_perms_mode(&entry.perms, entry.is_dir),
                    owner: entry.owner.clone().unwrap_or_else(|| "--".to_string()),
                    group: entry.group.clone().unwrap_or_else(|| "--".to_string()),
                });
                close_menu = true;
            }
        });

    if close_menu || (!menu.just_opened && area_resp.response.clicked_elsewhere()) {
        ui_state.context_menu = None;
    } else if let Some(m) = &mut ui_state.context_menu {
        m.just_opened = false;
    }

    out
}
