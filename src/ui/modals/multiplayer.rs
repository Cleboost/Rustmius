//! Multiplayer modals: Join Request (dark) and Nickname prompt (light).

use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::modal::{ModalConfig, PromptResult, show_modal, show_prompt_dialog};
use crate::ui::media::avatar::paint_avatar;
use crate::ui::media::icons::regular;
use crate::ui::theme;
use egui::{Align, CornerRadius, Layout, RichText, Sense, vec2};
use rust_i18n::t;

/// Renders the dark incoming multiplayer join-request modal.
/// Returns `Some(true)` if accepted, `Some(false)` if rejected, or `None` while open.
pub fn render_join_request_modal(
    ctx: &egui::Context,
    nickname: &str,
    github_username: Option<&str>,
    session_title: &str,
) -> Option<bool> {
    let mut decision: Option<bool> = None;
    let title = t!("mp_join_request");
    let mut cfg = ModalConfig::dark("join_request_modal", &title, 360.0);
    cfg.header_icon = Some((regular::SHARE_FAT, theme::TOPBAR_MUTED));
    cfg.dismiss_on_escape = false;
    cfg.show_close_button = false;

    let _ = show_modal(ctx, cfg, |ui, close| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let (av_r, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            paint_avatar(
                ui,
                av_r,
                CornerRadius::same(theme::RADIUS_LG),
                github_username,
                nickname,
                theme::medium(18.0),
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(nickname)
                        .font(theme::medium(15.0))
                        .color(theme::TOPBAR_TEXT),
                );
                ui.label(
                    RichText::new(session_title)
                        .font(theme::medium(12.0))
                        .color(theme::TOPBAR_MUTED),
                );
            });
        });

        ui.add_space(18.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if button(
                ui,
                &t!("mp_accept"),
                ButtonVariant::DarkSuccess,
                vec2(88.0, 32.0),
            )
            .clicked()
            {
                decision = Some(true);
                *close = true;
            }
            if button(
                ui,
                &t!("mp_reject"),
                ButtonVariant::DarkSecondary,
                vec2(88.0, 32.0),
            )
            .clicked()
            {
                decision = Some(false);
                *close = true;
            }
        });
    });

    decision
}

/// Renders the multiplayer nickname prompt modal.
pub fn render_nickname_modal(ctx: &egui::Context, input: &mut String) -> PromptResult {
    let title = t!("mp_nickname_modal_title");
    let desc = t!("mp_nickname_modal_desc");
    show_prompt_dialog(
        ctx,
        "mp_nickname_modal",
        &title,
        Some(&desc),
        input,
        &t!("mp_nickname_hint"),
        &t!("mp_continue"),
        &t!("mp_cancel"),
        None,
        true,
    )
}
