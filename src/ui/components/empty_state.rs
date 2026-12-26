//! Reusable centered empty-state placeholder (icon badge + title + subtitle).

use crate::ui::media::icons::{self, IconStyle};
use crate::ui::theme;
use egui::{Align2, CornerRadius, Rect, Ui, pos2, vec2};

pub fn empty_state(ui: &mut Ui, glyph: &str, style: IconStyle, title: &str, subtitle: &str) {
    let avail = ui.available_rect_before_wrap();
    let center = avail.center();
    let badge_rect = Rect::from_center_size(pos2(center.x, center.y - 42.0), vec2(48.0, 48.0));
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(12), theme::shade(18));
    icons::paint(
        ui.painter(),
        badge_rect.center(),
        glyph,
        22.0,
        theme::icon(),
        style,
    );
    ui.painter().text(
        pos2(center.x, center.y + 4.0),
        Align2::CENTER_CENTER,
        title,
        theme::semibold(15.0),
        theme::text_sidebar(),
    );
    if !subtitle.is_empty() {
        ui.painter().text(
            pos2(center.x, center.y + 28.0),
            Align2::CENTER_CENTER,
            subtitle,
            theme::regular(12.5),
            theme::text_muted(),
        );
    }
}
