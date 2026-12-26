//! SSH host key verification modal (extracted from `src/app/modals.rs`).

use crate::core::ssh::{HostKeyDecision, HostKeyPrompt};
use crate::storage::known_hosts::HostKeyCheckResult;
use crate::ui::components::badge::pill_badge;
use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::card::section_card;
use crate::ui::components::modal::{ModalConfig, show_modal};
use crate::ui::media::icons::regular;
use crate::ui::theme;
use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke, vec2};
use rust_i18n::t;

/// Renders the host-key trust / mismatch modal.
/// Returns `Some(decision)` once the user picks an action or closes the modal.
pub fn render_host_key_modal(
    ctx: &egui::Context,
    prompt: &HostKeyPrompt,
) -> Option<HostKeyDecision> {
    let is_changed = matches!(prompt.status, HostKeyCheckResult::Changed { .. });
    let mut decision: Option<HostKeyDecision> = None;

    let title = if is_changed {
        t!("kh_modal_changed_title")
    } else {
        t!("kh_modal_unknown_title")
    };
    let icon_color = if is_changed {
        theme::danger()
    } else {
        theme::accent()
    };

    let mut cfg = ModalConfig::light("host_key_modal", &title, 520.0);
    cfg.header_icon = Some((regular::VAULT, icon_color));

    let closed = show_modal(ctx, cfg, |ui, close| {
        if let HostKeyCheckResult::Changed {
            old_fingerprint,
            old_algorithm,
        } = &prompt.status
        {
            egui::Frame::NONE
                .fill(theme::danger_bg())
                .stroke(Stroke::new(1.0, theme::danger_border()))
                .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&*t!("kh_modal_changed_banner"))
                            .font(theme::semibold(13.0))
                            .color(theme::danger_text()),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(&*t!("kh_modal_changed_desc"))
                            .font(theme::regular(12.0))
                            .color(theme::danger_text_muted()),
                    );
                });
            ui.add_space(12.0);

            section_card(ui, None, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}:", &*t!("kh_host_label")))
                            .font(theme::medium(12.0))
                            .color(theme::text_muted()),
                    );
                    ui.label(
                        RichText::new(format!("{}:{}", prompt.host, prompt.port))
                            .font(theme::semibold(13.0))
                            .color(theme::text_primary()),
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("{} ({old_algorithm})", &*t!("kh_old_key_label")))
                        .font(theme::medium(11.5))
                        .color(theme::text_muted()),
                );
                ui.label(
                    RichText::new(old_fingerprint)
                        .monospace()
                        .size(11.5)
                        .color(theme::text_muted()),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        &*t!("kh_new_key_label"),
                        prompt.algorithm
                    ))
                    .font(theme::medium(11.5))
                    .color(theme::danger_text()),
                );
                ui.label(
                    RichText::new(&prompt.fingerprint_sha256)
                        .monospace()
                        .size(11.5)
                        .color(theme::text_primary()),
                );
            });
        } else {
            ui.label(
                RichText::new(&*t!("kh_modal_unknown_desc"))
                    .font(theme::regular(12.5))
                    .color(theme::text_muted()),
            );
            ui.add_space(12.0);

            section_card(ui, None, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}:", &*t!("kh_host_label")))
                            .font(theme::medium(12.0))
                            .color(theme::text_muted()),
                    );
                    ui.label(
                        RichText::new(format!("{}:{}", prompt.host, prompt.port))
                            .font(theme::semibold(13.0))
                            .color(theme::text_primary()),
                    );
                    ui.add_space(4.0);
                    pill_badge(ui, &prompt.algorithm, theme::shade(12), theme::text_muted());
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(&*t!("kh_fingerprint_label"))
                        .font(theme::medium(11.5))
                        .color(theme::text_muted()),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(&prompt.fingerprint_sha256)
                        .monospace()
                        .size(12.0)
                        .color(theme::text_primary()),
                );
            });
        }

        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let cancel_label = if is_changed {
                t!("kh_btn_cancel_conn")
            } else {
                t!("kh_btn_cancel")
            };
            if button(ui, &cancel_label, ButtonVariant::Secondary, vec2(0.0, 36.0)).clicked() {
                decision = Some(HostKeyDecision::Cancel);
                *close = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if is_changed {
                    if button(
                        ui,
                        &t!("kh_btn_replace"),
                        ButtonVariant::Danger,
                        vec2(0.0, 36.0),
                    )
                    .clicked()
                    {
                        decision = Some(HostKeyDecision::TrustAndSave);
                        *close = true;
                    }
                } else if button(
                    ui,
                    &t!("kh_btn_add"),
                    ButtonVariant::Primary,
                    vec2(0.0, 36.0),
                )
                .clicked()
                {
                    decision = Some(HostKeyDecision::TrustAndSave);
                    *close = true;
                }
                if button(
                    ui,
                    &t!("kh_btn_once"),
                    ButtonVariant::Secondary,
                    vec2(0.0, 36.0),
                )
                .clicked()
                {
                    decision = Some(HostKeyDecision::AllowOnce);
                    *close = true;
                }
            });
        });
    });

    if closed && decision.is_none() {
        Some(HostKeyDecision::Cancel)
    } else {
        decision
    }
}
