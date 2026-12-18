//! Reusable Termius-style right side drawer panel (extracted from `host_modal`).

use crate::ui::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{CornerRadius, RichText, Sense, Stroke, Ui, vec2};

/// Renders the right-edge drawer shell (background, left separator, padding,
/// title/subtitle header, and `ARROW_LINE_RIGHT` close button), then invokes `body`.
/// Returns `true` if the close button was clicked.
pub fn render_side_panel(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let mut closed = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::light(48));
    painter.vline(
        rect.left() + 0.5,
        rect.y_range(),
        Stroke::new(1.0_f32, theme::SEPARATOR),
    );

    let inner = rect.shrink2(vec2(14.0, 12.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));

    child.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(title)
                        .font(theme::semibold(15.0))
                        .color(theme::TEXT_PRIMARY),
                );
                if let Some(sub) = subtitle {
                    ui.label(
                        RichText::new(sub)
                            .font(theme::regular(12.0))
                            .color(theme::TEXT_MUTED),
                    );
                }
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (close_rect, close_resp) =
                    ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                let close_resp = close_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if close_resp.hovered() {
                    ui.painter()
                        .rect_filled(close_rect, CornerRadius::same(6), theme::shade(16));
                }
                icons::paint(
                    ui.painter(),
                    close_rect.center(),
                    regular::ARROW_LINE_RIGHT,
                    15.0,
                    theme::ICON_DARK,
                    IconStyle::Regular,
                );
                if close_resp.clicked() {
                    closed = true;
                }
            });
        });

        ui.add_space(12.0);
        body(ui);
    });

    closed
}
