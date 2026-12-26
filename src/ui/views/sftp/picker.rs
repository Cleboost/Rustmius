//! Host/Local picker and remote connection error views for an SFTP pane.

use crate::i18n::Language;
use crate::storage::Host;
use crate::ui::media::icons::{self, IconStyle, bold, regular};
use crate::ui::media::os_icons::paint_os_tile;
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

// Short-lived return value, at most one per frame.
#[allow(clippy::large_enum_variant)]
pub(super) enum PickerChoice {
    None,
    Local,
    Host(Host),
}

pub(super) enum ErrorAction {
    None,
    Retry,
    Close,
}

pub(super) fn render_host_picker(
    ui: &mut Ui,
    panel_id: Id,
    hosts: &[Host],
    _lang: Language,
) -> PickerChoice {
    let mut choice = PickerChoice::None;
    let inner = ui.max_rect().shrink(28.0);

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.vertical(|ui| {
        ui.label(
            egui::RichText::new(&*t!("sftp_select_host"))
                .font(theme::semibold(17.0))
                .color(theme::text_primary()),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(&*t!("sftp_select_host_desc"))
                .font(theme::regular(13.0))
                .color(theme::text_muted()),
        );
        ui.add_space(16.0);

        egui::ScrollArea::vertical()
            .id_salt(panel_id.with("picker_scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Local computer option first
                let row_w = ui.available_width();
                let (local_rect, local_resp) =
                    ui.allocate_exact_size(vec2(row_w, 54.0), Sense::click());
                let local_resp = local_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let p = ui.painter();
                p.rect_filled(
                    local_rect,
                    CornerRadius::same(8),
                    if local_resp.hovered() {
                        theme::light(110)
                    } else {
                        theme::light(70)
                    },
                );
                p.rect_stroke(
                    local_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, theme::separator()),
                    egui::StrokeKind::Inside,
                );
                let ltile = Rect::from_min_size(
                    pos2(local_rect.left() + 12.0, local_rect.center().y - 16.0),
                    vec2(32.0, 32.0),
                );
                p.rect_filled(
                    ltile,
                    CornerRadius::same(7),
                    Color32::from_rgb(0x16, 0x4E, 0x7A),
                );
                icons::paint(
                    p,
                    ltile.center(),
                    regular::TERMINAL_WINDOW,
                    16.0,
                    Color32::WHITE,
                    IconStyle::Regular,
                );
                p.text(
                    pos2(ltile.right() + 12.0, local_rect.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &*t!("sftp_local"),
                    theme::semibold(13.5),
                    theme::text_primary(),
                );
                p.text(
                    pos2(ltile.right() + 12.0, local_rect.center().y + 9.0),
                    Align2::LEFT_CENTER,
                    &*t!("sftp_local_desc"),
                    theme::regular(12.0),
                    theme::text_muted(),
                );
                if local_resp.clicked() {
                    choice = PickerChoice::Local;
                }
                ui.add_space(10.0);

                if hosts.is_empty() {
                    ui.label(
                        egui::RichText::new(&*t!("sftp_no_hosts"))
                            .font(theme::regular(13.0))
                            .color(theme::text_muted()),
                    );
                    return;
                }

                for host in hosts {
                    let row_w = ui.available_width();
                    let (row_rect, resp) =
                        ui.allocate_exact_size(vec2(row_w, 54.0), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let p = ui.painter();
                    p.rect_filled(
                        row_rect,
                        CornerRadius::same(8),
                        if resp.hovered() {
                            theme::light(110)
                        } else {
                            theme::light(70)
                        },
                    );
                    p.rect_stroke(
                        row_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, theme::separator()),
                        egui::StrokeKind::Inside,
                    );

                    let tile = Rect::from_min_size(
                        pos2(row_rect.left() + 12.0, row_rect.center().y - 16.0),
                        vec2(32.0, 32.0),
                    );
                    paint_os_tile(p, tile, host.os, &host.source);

                    let title = if host.label.is_empty() {
                        &host.hostname
                    } else {
                        &host.label
                    };
                    p.text(
                        pos2(tile.right() + 12.0, row_rect.center().y - 8.0),
                        Align2::LEFT_CENTER,
                        title,
                        theme::semibold(13.5),
                        theme::text_primary(),
                    );
                    p.text(
                        pos2(tile.right() + 12.0, row_rect.center().y + 9.0),
                        Align2::LEFT_CENTER,
                        format!("{}@{}:{}", host.username, host.hostname, host.port),
                        theme::regular(12.0),
                        theme::text_muted(),
                    );

                    if resp.hovered() {
                        icons::paint_rotated(
                            p,
                            pos2(row_rect.right() - 18.0, row_rect.center().y),
                            bold::CARET_DOWN,
                            13.0,
                            theme::text_muted(),
                            IconStyle::Bold,
                            -std::f32::consts::FRAC_PI_2,
                        );
                    }

                    if resp.clicked() {
                        choice = PickerChoice::Host(host.clone());
                    }
                    ui.add_space(6.0);
                }
            });
    });

    choice
}

pub(super) fn render_remote_error(
    ui: &mut Ui,
    title: &str,
    err: &str,
    _lang: Language,
) -> ErrorAction {
    let mut action = ErrorAction::None;
    let area = ui.max_rect();
    let box_w = (area.width() - 64.0).min(420.0);
    let left = (area.center().x - box_w * 0.5).max(area.left() + 24.0);
    let top = (area.center().y - 80.0).max(area.top() + 32.0);
    let rect = Rect::from_min_size(pos2(left, top), vec2(box_w, 160.0));

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.vertical(|ui| {
        ui.label(
            egui::RichText::new(format!("{} — {}", &*t!("sftp_error_prefix"), title))
                .font(theme::semibold(15.0))
                .color(theme::danger()),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(err)
                .font(theme::regular(12.5))
                .color(theme::text_primary()),
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if ui.button(&*t!("sftp_retry")).clicked() {
                action = ErrorAction::Retry;
            }
            if ui.button(&*t!("close")).clicked() {
                action = ErrorAction::Close;
            }
        });
    });

    action
}
