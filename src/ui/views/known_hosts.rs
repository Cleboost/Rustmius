//! Known Hosts management view (extracted from `src/app/modals.rs`).

use crate::storage::known_hosts::KnownHostEntry;
use crate::ui::components::badge::{paint_icon_tile, pill_badge};
use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::card::section_card;
use crate::ui::components::empty_state::empty_state;
use crate::ui::media::icons::{IconStyle, regular};
use crate::ui::theme;
use egui::{Align, Color32, Layout, Margin, RichText, Sense, Ui, vec2};
use rust_i18n::t;

/// Renders the Known Hosts list. Returns `Some((host, port))` when the user clicks Delete.
pub fn render_known_hosts_view(
    ui: &mut Ui,
    combined: &[(KnownHostEntry, bool)],
) -> Option<(String, u16)> {
    let mut to_remove: Option<(String, u16)> = None;

    egui::Frame::NONE
        .inner_margin(Margin::symmetric(24, 20))
        .show(ui, |ui| {
            // Header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&*t!("nav_known_hosts"))
                        .font(theme::semibold(18.0))
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                pill_badge(
                    ui,
                    &combined.len().to_string(),
                    theme::shade(14),
                    theme::TEXT_MUTED,
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(&*t!("kh_subtitle"))
                    .font(theme::regular(12.5))
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(16.0);

            if combined.is_empty() {
                empty_state(ui, regular::GLOBE, IconStyle::Regular, &t!("kh_empty"), "");
                return;
            }

            let src_vault_os = t!("kh_source_vault_os");
            let src_os = t!("kh_source_os");
            let delete_label = t!("kh_delete");

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (entry, in_vault) in combined {
                        section_card(ui, None, |ui| {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                                paint_icon_tile(
                                    ui.painter(),
                                    icon_rect,
                                    theme::shade(10),
                                    if *in_vault {
                                        regular::VAULT
                                    } else {
                                        regular::GLOBE
                                    },
                                    IconStyle::Regular,
                                    18.0,
                                    theme::RADIUS_MD,
                                );

                                ui.add_space(8.0);

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        let host_label: std::borrow::Cow<'_, str> =
                                            if entry.port == 22 {
                                                std::borrow::Cow::Borrowed(entry.host.as_str())
                                            } else {
                                                std::borrow::Cow::Owned(format!(
                                                    "{}:{}",
                                                    entry.host, entry.port
                                                ))
                                            };
                                        ui.label(
                                            RichText::new(host_label.as_ref())
                                                .font(theme::semibold(13.5))
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                        pill_badge(
                                            ui,
                                            &entry.algorithm,
                                            theme::shade(12),
                                            theme::TEXT_MUTED,
                                        );
                                        let (src_text, src_bg, src_fg) = if *in_vault {
                                            (
                                                &*src_vault_os,
                                                Color32::from_rgba_unmultiplied(
                                                    0x24, 0x96, 0xEE, 28,
                                                ),
                                                theme::ACCENT_BLUE,
                                            )
                                        } else {
                                            (&*src_os, theme::shade(10), theme::TEXT_MUTED)
                                        };
                                        pill_badge(ui, src_text, src_bg, src_fg);
                                    });
                                    ui.add_space(3.0);
                                    ui.label(
                                        RichText::new(&entry.fingerprint_sha256)
                                            .monospace()
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button(
                                        ui,
                                        &delete_label,
                                        ButtonVariant::DangerSubtle,
                                        vec2(0.0, 28.0),
                                    )
                                    .clicked()
                                    {
                                        to_remove = Some((entry.host.clone(), entry.port));
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                });
        });

    to_remove
}
