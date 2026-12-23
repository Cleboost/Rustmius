//! Reusable Termius-style right side drawer panel.

use crate::ui::components::button::icon_button;
use crate::ui::media::icons::{IconStyle, regular};
use crate::ui::theme;
use egui::{Align, Layout, RichText, Stroke, Ui, vec2};

/// Renders the right-edge drawer shell (background, left separator, padding,
/// title/subtitle header, and close button), then invokes `body`.
/// Returns `true` if the close button or Escape was triggered.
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

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    regular::ARROW_LINE_RIGHT,
                    IconStyle::Regular,
                    15.0,
                    vec2(28.0, 28.0),
                    None,
                    false,
                )
                .clicked()
                {
                    closed = true;
                }
            });
        });

        ui.add_space(12.0);
        body(ui);
    });

    closed
}
