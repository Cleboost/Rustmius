//! Termius-style modal dialogs for SFTP actions (New Folder, Rename, Delete, Permissions, File Exists).

use super::state::{
    PaneSide, PanelState, ReuploadChoice, SftpDialog, SftpUiState, SftpViewAction,
    unique_duplicate_name,
};
use crate::i18n::Language;
use crate::ui::components::toggle::toggle_switch;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

pub(super) fn render_action_dialog(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &PanelState,
    right_panel: &PanelState,
    _lang: Language,
) -> Option<SftpViewAction> {
    let mut dialog = ui_state.dialog.take()?;
    let mut out = None;
    let mut keep_open = true;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return None;
    }

    let screen = ctx.content_rect();
    egui::Area::new(Id::unique("sftp_dialog_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_response(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(95));
        });

    egui::Window::new("sftp_action_dialog")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(vec2(360.0, 0.0))
        .order(egui::Order::Foreground)
        .frame(
            egui::Frame::NONE
                .fill(theme::modal_bg())
                .stroke(Stroke::new(1.0, theme::separator()))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(20)),
        )
        .show(ctx, |ui| match &mut dialog {
            SftpDialog::NewFolder {
                side,
                parent_path,
                name,
            } => {
                if render_dark_modal_header(ui, &t!("sftp_dlg_new_folder"), "sftp_nf_close") {
                    keep_open = false;
                }
                ui.add_space(12.0);
                let valid = !name.trim().is_empty();
                let resp = ui.add(
                    egui::TextEdit::singleline(name)
                        .desired_width(f32::INFINITY)
                        .hint_text(format!("{} *", &*t!("sftp_dlg_new_folder"))),
                );
                if !valid {
                    ui.painter().rect_stroke(
                        resp.rect,
                        CornerRadius::same(6),
                        Stroke::new(1.2, theme::danger()),
                        egui::StrokeKind::Inside,
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Required")
                            .font(theme::regular(11.0))
                            .color(theme::text_muted()),
                    );
                }
                resp.request_focus();
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = egui::Button::new(
                        egui::RichText::new(&*t!("sftp_dlg_confirm")).color(if valid {
                            Color32::WHITE
                        } else {
                            theme::text_disabled()
                        }),
                    )
                    .fill(if valid {
                        theme::ACCENT_BLUE
                    } else {
                        theme::shade(22)
                    })
                    .corner_radius(CornerRadius::same(8));
                    if ui.add_enabled(valid, btn).clicked() || (enter && valid) {
                        out = Some(SftpViewAction::CreateDir {
                            side: *side,
                            parent_path: parent_path.clone(),
                            name: name.trim().to_string(),
                        });
                        keep_open = false;
                    }
                });
            }
            SftpDialog::Rename {
                side,
                old_path,
                new_name,
            } => {
                if render_dark_modal_header(ui, &t!("sftp_dlg_rename"), "sftp_ren_close") {
                    keep_open = false;
                }
                ui.add_space(12.0);
                let resp =
                    ui.add(egui::TextEdit::singleline(new_name).desired_width(f32::INFINITY));
                resp.request_focus();
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let valid = !new_name.trim().is_empty();
                    let btn = egui::Button::new(
                        egui::RichText::new(&*t!("sftp_dlg_confirm")).color(if valid {
                            Color32::WHITE
                        } else {
                            theme::text_disabled()
                        }),
                    )
                    .fill(if valid {
                        theme::ACCENT_BLUE
                    } else {
                        theme::shade(22)
                    })
                    .corner_radius(CornerRadius::same(8));
                    if ui.add_enabled(valid, btn).clicked() || (enter && valid) {
                        out = Some(SftpViewAction::Rename {
                            side: *side,
                            old_path: old_path.clone(),
                            new_name: new_name.trim().to_string(),
                        });
                        keep_open = false;
                    }
                });
            }
            SftpDialog::DeleteConfirm { side, items } => {
                let title = if items.len() > 1 {
                    &*t!("sftp_dlg_delete_many_desc")
                } else {
                    &*t!("sftp_dlg_delete_desc")
                };
                if render_dark_modal_header(ui, title, "sftp_del_close") {
                    keep_open = false;
                }
                ui.add_space(12.0);
                if items.len() == 1 {
                    ui.label(
                        egui::RichText::new(items[0].name.as_str())
                            .font(theme::regular(13.0))
                            .color(theme::text_primary()),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("sftp_del_list")
                        .max_height(160.0)
                        .show(ui, |ui| {
                            for item in items.iter() {
                                ui.label(
                                    egui::RichText::new(format!("• {}", item.name))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                            }
                        });
                }
                ui.add_space(16.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if items.len() > 1 {
                        format!("{} ({})", &*t!("sftp_ctx_delete"), items.len())
                    } else {
                        t!("sftp_ctx_delete").to_string()
                    };
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(btn_label).color(Color32::WHITE))
                                .fill(theme::DANGER)
                                .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        out = Some(SftpViewAction::Delete {
                            side: *side,
                            items: items.clone(),
                        });
                        keep_open = false;
                    }
                });
            }
            SftpDialog::EditPermissions {
                side,
                path,
                parent_path,
                mode_bits,
                owner,
                group,
            } => {
                if render_dark_modal_header(ui, &t!("sftp_dlg_perms_title"), "sftp_perms_close") {
                    keep_open = false;
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(parent_path.as_str())
                        .font(theme::regular(12.5))
                        .color(theme::text_muted()),
                );
                ui.add_space(10.0);

                let (hdr_row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                let hp = ui.painter();
                hp.text(
                    pos2(hdr_row.left(), hdr_row.center().y),
                    Align2::LEFT_CENTER,
                    "File Access",
                    theme::semibold(12.5),
                    theme::text_primary(),
                );
                let col_r = hdr_row.right() - 138.0;
                let col_w = hdr_row.right() - 82.0;
                let col_x = hdr_row.right() - 26.0;
                for (cx, lbl) in [(col_r, "Read"), (col_w, "Write"), (col_x, "Execute")] {
                    hp.text(
                        pos2(cx, hdr_row.center().y),
                        Align2::CENTER_CENTER,
                        lbl,
                        theme::semibold(12.5),
                        theme::text_primary(),
                    );
                }

                let rows = [
                    ("Owner", 0o400_u32, 0o200_u32, 0o100_u32),
                    ("Groups", 0o040_u32, 0o020_u32, 0o010_u32),
                    ("Others", 0o004_u32, 0o002_u32, 0o001_u32),
                ];
                for (r_idx, (role, r_bit, w_bit, x_bit)) in rows.into_iter().enumerate() {
                    let (row_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    let rp = ui.painter();
                    rp.line_segment(
                        [row_rect.left_bottom(), row_rect.right_bottom()],
                        Stroke::new(1.0, theme::separator()),
                    );
                    rp.text(
                        pos2(row_rect.left(), row_rect.center().y),
                        Align2::LEFT_CENTER,
                        role,
                        theme::regular(13.0),
                        theme::text_muted(),
                    );
                    for (c_idx, (cx, bit)) in [(col_r, r_bit), (col_w, w_bit), (col_x, x_bit)]
                        .into_iter()
                        .enumerate()
                    {
                        let sw_rect =
                            Rect::from_center_size(pos2(cx, row_rect.center().y), vec2(38.0, 22.0));
                        let mut sw_ui = ui.new_child(egui::UiBuilder::new().max_rect(sw_rect));
                        let mut on = (*mode_bits & bit) != 0;
                        let sw_id = format!("sftp_perm_sw_{r_idx}_{c_idx}");
                        if toggle_switch(&mut sw_ui, &sw_id, &mut on) {
                            *mode_bits ^= bit;
                        }
                    }
                }

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Ownership")
                        .font(theme::semibold(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(4.0);
                for (lbl, val) in [("User", owner.as_str()), ("Group", group.as_str())] {
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                    let rp = ui.painter();
                    rp.line_segment(
                        [r.left_bottom(), r.right_bottom()],
                        Stroke::new(1.0, theme::separator()),
                    );
                    rp.text(
                        pos2(r.left(), r.center().y),
                        Align2::LEFT_CENTER,
                        lbl,
                        theme::regular(13.0),
                        theme::text_muted(),
                    );
                    rp.text(
                        pos2(r.right(), r.center().y),
                        Align2::RIGHT_CENTER,
                        val,
                        theme::regular(13.0),
                        theme::text_muted(),
                    );
                }

                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(&*t!("panel_save")).color(Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        out = Some(SftpViewAction::Chmod {
                            side: *side,
                            path: path.clone(),
                            mode: *mode_bits,
                        });
                        keep_open = false;
                    }
                });
            }
            SftpDialog::FileExists { from, entry } => {
                if render_dark_modal_header(ui, &t!("sftp_exists_title"), "sftp_exists_close") {
                    keep_open = false;
                }
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(format!(
                        "\"{}\" {}\n{}",
                        entry.name,
                        &*t!("sftp_exists_body_1"),
                        &*t!("sftp_exists_body_2")
                    ))
                    .font(theme::regular(13.0))
                    .color(theme::text_primary()),
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(&*t!("sftp_exists_stop")).color(Color32::WHITE),
                            )
                            .fill(theme::DANGER)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        keep_open = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(&*t!("sftp_exists_duplicate"))
                                        .color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            let target_entries = match from.opposite() {
                                PaneSide::Left => &left_panel.entries,
                                PaneSide::Right => &right_panel.entries,
                            };
                            let dup_name = unique_duplicate_name(&entry.name, target_entries);
                            out = Some(SftpViewAction::CopyWithTargetName {
                                from: *from,
                                entry: entry.clone(),
                                target_name: dup_name,
                            });
                            keep_open = false;
                        }
                        if ui
                            .add(
                                egui::Button::new(&*t!("sftp_exists_replace"))
                                    .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            out = Some(SftpViewAction::CopyWithTargetName {
                                from: *from,
                                entry: entry.clone(),
                                target_name: entry.name.clone(),
                            });
                            keep_open = false;
                        }
                        if ui
                            .add(egui::Button::new(&*t!("sftp_exists_skip")).frame(false))
                            .clicked()
                        {
                            keep_open = false;
                        }
                    });
                });
            }
            SftpDialog::ReuploadConfirm {
                file_name,
                local_path,
            } => {
                if render_dark_modal_header(ui, &t!("sftp_reupload_title"), "sftp_reup_close") {
                    out = Some(SftpViewAction::ReuploadDecision {
                        local_path: local_path.clone(),
                        choice: ReuploadChoice::Cancel,
                    });
                    keep_open = false;
                }
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(format!(
                        "\"{}\" {}",
                        file_name,
                        &*t!("sftp_reupload_body")
                    ))
                    .font(theme::regular(13.0))
                    .color(theme::text_primary()),
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if ui.button(&*t!("kh_btn_cancel")).clicked() {
                        out = Some(SftpViewAction::ReuploadDecision {
                            local_path: local_path.clone(),
                            choice: ReuploadChoice::Cancel,
                        });
                        keep_open = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(&*t!("sftp_reupload_always"))
                                        .color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            out = Some(SftpViewAction::ReuploadDecision {
                                local_path: local_path.clone(),
                                choice: ReuploadChoice::AlwaysUpload,
                            });
                            keep_open = false;
                        }
                        if ui
                            .add(
                                egui::Button::new(&*t!("sftp_reupload_upload"))
                                    .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            out = Some(SftpViewAction::ReuploadDecision {
                                local_path: local_path.clone(),
                                choice: ReuploadChoice::UploadOnce,
                            });
                            keep_open = false;
                        }
                    });
                });
            }
        });

    if keep_open {
        ui_state.dialog = Some(dialog);
    }

    out
}

fn render_dark_modal_header(ui: &mut Ui, title: &str, close_id: &str) -> bool {
    let (hdr_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        hdr_rect
            .expand2(vec2(20.0, 20.0))
            .with_max_y(hdr_rect.bottom()),
        CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        theme::TOPBAR_LEFT,
    );
    p.text(
        pos2(hdr_rect.left(), hdr_rect.center().y - 4.0),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(15.0),
        theme::TOPBAR_TEXT,
    );
    let close_rect = Rect::from_min_size(
        pos2(hdr_rect.right() - 24.0, hdr_rect.center().y - 16.0),
        vec2(24.0, 24.0),
    );
    let c_resp = ui
        .interact(close_rect, Id::unique(close_id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    icons::paint(
        p,
        close_rect.center(),
        regular::X,
        14.0,
        if c_resp.hovered() {
            Color32::WHITE
        } else {
            theme::TOPBAR_ICON
        },
        IconStyle::Regular,
    );
    c_resp.clicked()
}
