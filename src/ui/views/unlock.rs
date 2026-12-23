//! Sync Vault unlock screen (extracted from `src/app/modals.rs`).

use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::input::TextField;
use crate::ui::media::icons::regular;
use crate::ui::theme;
use egui::{Color32, CornerRadius, Rect, RichText, Stroke, StrokeKind, Ui, vec2};
use rust_i18n::t;

/// Renders the centered master-password unlock card.
/// Returns `true` when the user submits the form (button click or Enter key).
pub fn render_unlock_screen(
    ui: &mut Ui,
    password: &mut String,
    show_password: &mut bool,
    error: Option<&str>,
) -> bool {
    let area = ui.max_rect();
    let card_w = 380.0;
    let card_h = if error.is_some() { 255.0 } else { 230.0 };
    let card_rect = Rect::from_center_size(area.center(), vec2(card_w, card_h));
    let painter = ui.painter_at(area);

    painter.rect_filled(
        card_rect.translate(vec2(0.0, 6.0)),
        CornerRadius::same(theme::RADIUS_MODAL),
        Color32::from_black_alpha(30),
    );
    painter.rect_filled(
        card_rect,
        CornerRadius::same(theme::RADIUS_MODAL),
        Color32::from_rgba_unmultiplied(
            theme::MODAL_SURFACE_ELEVATED.r(),
            theme::MODAL_SURFACE_ELEVATED.g(),
            theme::MODAL_SURFACE_ELEVATED.b(),
            235,
        ),
    );
    painter.rect_stroke(
        card_rect,
        CornerRadius::same(theme::RADIUS_MODAL),
        Stroke::new(1.0_f32, theme::shade(22)),
        StrokeKind::Inside,
    );

    let mut submitted = false;
    let mut card_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect.shrink(28.0)));
    card_ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(&*t!("unlock_title"))
                .font(theme::semibold(17.0))
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(&*t!("unlock_desc"))
                .font(theme::regular(12.5))
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(18.0);

        let pw_resp = TextField::new("unlock_pw_input", password)
            .hint(&t!("panel_password"))
            .leading_icon(regular::LOCK)
            .secret(show_password, true)
            .height(36.0)
            .corner_radius(theme::RADIUS_MD)
            .auto_focus(true)
            .show(ui);

        if let Some(err) = error {
            ui.add_space(8.0);
            ui.label(RichText::new(err).color(theme::DANGER).size(12.5));
        }

        ui.add_space(16.0);
        let field_w = ui.available_width();
        let enter_pressed =
            pw_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if button(
            ui,
            &t!("unlock_btn"),
            ButtonVariant::Primary,
            vec2(field_w, 38.0),
        )
        .clicked()
            || enter_pressed
        {
            submitted = true;
        }
    });

    submitted
}
