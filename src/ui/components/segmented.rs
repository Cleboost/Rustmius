//! Reusable segmented button group primitive.

use crate::ui::theme;
use egui::{Color32, CornerRadius, CursorIcon, RichText, Ui, vec2};

#[allow(dead_code)]
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
    min_btn_w: f32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for &(opt, label) in options {
            let active = *value == opt;
            let btn = egui::Button::new(RichText::new(label).size(12.0).color(if active {
                Color32::WHITE
            } else {
                theme::text_sidebar()
            }))
            .fill(if active {
                theme::ACCENT_BLUE
            } else {
                theme::shade(14)
            })
            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
            .min_size(vec2(min_btn_w, 28.0));
            if ui
                .add(btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
                && !active
            {
                *value = opt;
                changed = true;
            }
        }
    });
    changed
}
