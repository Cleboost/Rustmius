//! Unlock screens for the local vault and Sync Vault.

use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::input::TextField;
use crate::ui::media::icons::regular;
use crate::ui::theme;
use egui::{Color32, CornerRadius, Rect, RichText, Stroke, StrokeKind, Ui, vec2};
use rust_i18n::t;

pub struct UnlockCard<'a> {
    pub title: &'a str,
    pub desc: &'a str,
    pub submit: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum VaultErrorAction {
    None,
    Retry,
    StartEmpty,
}

fn card(ui: &mut Ui, card_h: f32, contents: impl FnOnce(&mut Ui)) {
    let area = ui.max_rect();
    let card_rect = Rect::from_center_size(area.center(), vec2(380.0, card_h));
    let painter = ui.painter_at(area);

    painter.rect_filled(
        card_rect,
        CornerRadius::same(theme::RADIUS_MODAL),
        Color32::from_rgba_unmultiplied(
            theme::modal_surface_elevated().r(),
            theme::modal_surface_elevated().g(),
            theme::modal_surface_elevated().b(),
            235,
        ),
    );
    painter.rect_stroke(
        card_rect,
        CornerRadius::same(theme::RADIUS_MODAL),
        Stroke::new(1.0_f32, theme::shade(22)),
        StrokeKind::Inside,
    );

    let mut card_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect.shrink(28.0)));
    card_ui.vertical_centered(contents);
}

fn heading(ui: &mut Ui, title: &str, desc: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::semibold(17.0))
            .color(theme::text_primary()),
    );
    ui.add_space(6.0);
    ui.label(
        RichText::new(desc)
            .font(theme::regular(12.5))
            .color(theme::text_muted()),
    );
    ui.add_space(18.0);
}

/// Renders the centered master-password card, with a second field when `confirm` is given.
/// Returns `true` when the user submits the form (button click or Enter key).
pub fn render_unlock_screen(
    ui: &mut Ui,
    text: UnlockCard,
    password: &mut String,
    confirm: Option<&mut String>,
    show_password: &mut bool,
    error: Option<&str>,
) -> bool {
    let mut card_h = if error.is_some() { 255.0 } else { 230.0 };
    if confirm.is_some() {
        card_h += 95.0;
    }
    let mut submitted = false;
    card(ui, card_h, |ui| {
        heading(ui, text.title, text.desc);

        let mut last_field = TextField::new("unlock_pw_input", password)
            .hint(&t!("panel_password"))
            .leading_icon(regular::LOCK)
            .secret(show_password, true)
            .height(36.0)
            .corner_radius(theme::RADIUS_MD)
            .auto_focus(true)
            .show(ui);
        if let Some(confirm) = confirm {
            ui.add_space(8.0);
            last_field = TextField::new("unlock_pw_confirm", confirm)
                .hint(&t!("sync_master_pass_confirm"))
                .leading_icon(regular::LOCK)
                .secret(show_password, true)
                .height(36.0)
                .corner_radius(theme::RADIUS_MD)
                .show(ui);
        }

        if let Some(err) = error {
            ui.add_space(8.0);
            ui.label(RichText::new(err).color(theme::danger()).size(12.5));
        }

        ui.add_space(16.0);
        let size = vec2(ui.available_width(), 38.0);
        let enter_pressed =
            last_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        submitted =
            button(ui, text.submit, ButtonVariant::Primary, size).clicked() || enter_pressed;
    });
    submitted
}

/// Shown when the local vault cannot be opened, so it is never replaced by an empty one silently.
pub fn render_vault_error(ui: &mut Ui, error: &str, confirm_reset: bool) -> VaultErrorAction {
    let mut action = VaultErrorAction::None;
    card(ui, 330.0, |ui| {
        let desc = if confirm_reset {
            t!("vault_reset_desc")
        } else {
            t!("vault_error_desc")
        };
        heading(ui, &t!("vault_error_title"), &desc);
        egui::ScrollArea::vertical()
            .max_height(70.0)
            .show(ui, |ui| {
                ui.label(RichText::new(error).color(theme::danger()).size(12.5));
            });
        ui.add_space(16.0);
        let size = vec2(ui.available_width(), 38.0);
        if button(ui, &t!("vault_retry_btn"), ButtonVariant::Primary, size).clicked() {
            action = VaultErrorAction::Retry;
        }
        ui.add_space(8.0);
        let (label, variant) = if confirm_reset {
            (t!("vault_reset_confirm_btn"), ButtonVariant::Danger)
        } else {
            (t!("vault_reset_btn"), ButtonVariant::Secondary)
        };
        if button(ui, &label, variant, size).clicked() {
            action = VaultErrorAction::StartEmpty;
        }
    });
    action
}
