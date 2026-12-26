//! Termius design tokens and global egui theme setup.

pub mod metrics;
pub mod palette;
pub mod typography;

pub use metrics::*;
pub use palette::*;
pub use typography::*;

use crate::storage::store::AppTheme;
use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

/// Switches the palette when the resolved theme changed. Cheap enough to call every frame.
pub fn sync_app_theme(ctx: &egui::Context, theme: AppTheme) {
    let dark = match theme {
        AppTheme::Light => false,
        AppTheme::Dark => true,
        AppTheme::System => ctx.system_theme() == Some(egui::Theme::Dark),
    };
    if dark != is_dark() {
        set_dark(dark);
        apply_style(ctx);
    }
}

pub fn apply_termius_theme(ctx: &egui::Context, theme: AppTheme) {
    install_fonts(ctx);
    sync_app_theme(ctx, theme);
    apply_style(ctx);
}

fn apply_style(ctx: &egui::Context) {
    let mut style = Style::default();
    // Pin egui's own theme, otherwise an OS switch would swap to its unstyled variant.
    let mut visuals = if is_dark() {
        ctx.set_theme(egui::Theme::Dark);
        Visuals::dark()
    } else {
        ctx.set_theme(egui::Theme::Light);
        Visuals::light()
    };

    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = popover_bg();
    visuals.window_stroke = Stroke::new(1.0_f32, shade(24));
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.faint_bg_color = light(60);
    visuals.extreme_bg_color = input_bg();
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, text_primary());

    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(RADIUS_SM);
        w.fg_stroke = Stroke::new(1.0_f32, text_primary());
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, shade(20));
    visuals.widgets.inactive.weak_bg_fill = shade(18);
    visuals.widgets.inactive.bg_fill = shade(18);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, shade(28));
    visuals.widgets.hovered.weak_bg_fill = shade(28);
    visuals.widgets.hovered.bg_fill = shade(28);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, shade(44));
    visuals.widgets.active.weak_bg_fill = shade(38);
    visuals.widgets.active.bg_fill = shade(38);
    visuals.widgets.active.bg_stroke = Stroke::NONE;

    visuals.selection.bg_fill = ACCENT_BLUE.linear_multiply(0.25);
    visuals.selection.stroke = Stroke::new(1.0_f32, focus_ring());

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

    // `set_theme` only takes effect next frame, so fill both of egui's style slots.
    ctx.all_styles_mut(|s| *s = style.clone());
}
