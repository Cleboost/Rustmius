//! Termius design tokens and global egui theme setup.

pub mod metrics;
pub mod palette;
pub mod typography;

pub use metrics::*;
pub use palette::*;
pub use typography::*;

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

pub fn apply_termius_theme(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = Style::default();
    let mut visuals = Visuals::light();

    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = Color32::from_rgb(0xF4, 0xF6, 0xF7);
    visuals.window_stroke = Stroke::new(1.0_f32, shade(24));
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.faint_bg_color = light(60);
    visuals.extreme_bg_color = light(90);
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, TEXT_PRIMARY);

    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(RADIUS_SM);
        w.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, shade(20));
    visuals.widgets.inactive.weak_bg_fill = shade(18);
    visuals.widgets.inactive.bg_fill = shade(18);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.weak_bg_fill = shade(28);
    visuals.widgets.hovered.bg_fill = shade(28);
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.weak_bg_fill = shade(38);
    visuals.widgets.active.bg_fill = shade(38);
    visuals.widgets.active.bg_stroke = Stroke::NONE;

    visuals.selection.bg_fill = ACCENT_BLUE.linear_multiply(0.25);
    visuals.selection.stroke = Stroke::new(1.0_f32, FOCUS_RING);

    style.visuals = visuals;
    style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, regular(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, medium(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, regular(11.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, semibold(16.0));

    ctx.set_global_style(style);
}
