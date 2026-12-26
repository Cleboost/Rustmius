//! Reusable setting row: label (+ optional description) on the left, control on the right.

use crate::ui::theme;
use egui::{Align, Layout, RichText, Ui};

pub fn setting_row(
    ui: &mut Ui,
    title: &str,
    description: Option<&str>,
    right_control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        if let Some(desc) = description {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(title)
                        .font(theme::semibold(13.5))
                        .color(theme::text_primary()),
                );
                ui.label(
                    RichText::new(desc)
                        .font(theme::regular(12.0))
                        .color(theme::text_muted()),
                );
            });
        } else {
            ui.label(
                RichText::new(title)
                    .font(theme::regular(13.0))
                    .color(theme::text_primary()),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), right_control);
    });
}
