//! Reusable pill badges, beta badge, and icon tiles.

use crate::ui::media::icons::{self, IconStyle};
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, Margin, Painter, Pos2, Rect, RichText, Ui, pos2, vec2};

/// Inline rounded pill badge (algorithm tags, source tags, counts).
pub fn pill_badge(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::medium(10.5)).color(fg));
        });
}

/// Paints a pill badge with a leading icon glyph and label inside `rect` (e.g. RW / RO badges).
#[allow(clippy::too_many_arguments)]
pub fn paint_icon_pill(
    painter: &Painter,
    rect: Rect,
    glyph: &str,
    text: &str,
    bg: Color32,
    fg: Color32,
    radius: u8,
) {
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    icons::paint(
        painter,
        pos2(rect.left() + 12.0, rect.center().y),
        glyph,
        11.5,
        fg,
        IconStyle::Regular,
    );
    painter.text(
        pos2(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::medium(11.0),
        fg,
    );
}

/// Paints a compact orange `β` beta badge centered on `center`.
pub fn paint_beta_badge(painter: &Painter, center: Pos2) {
    let badge_r = Rect::from_center_size(center, vec2(18.0, 16.0));
    painter.rect_filled(badge_r, CornerRadius::same(4), theme::BETA_BADGE_BG);
    painter.text(
        badge_r.center(),
        Align2::CENTER_CENTER,
        "β",
        theme::semibold(11.0),
        Color32::WHITE,
    );
}

/// Paints a rounded square icon tile (Host/Key/Local/Cloud badge).
pub fn paint_icon_tile(
    painter: &Painter,
    rect: Rect,
    bg: Color32,
    glyph: &str,
    style: IconStyle,
    icon_size: f32,
    radius: u8,
) {
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    icons::paint(
        painter,
        rect.center(),
        glyph,
        icon_size,
        Color32::WHITE,
        style,
    );
}
