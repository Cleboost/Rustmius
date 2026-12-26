//! Reusable styled dropdown trigger button.

use crate::ui::media::icons::{self, IconStyle, bold};
use crate::ui::theme;
use egui::{Align2, CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2};

#[allow(dead_code)]
pub fn select_trigger(ui: &mut Ui, size: Vec2, label: &str, open: &mut bool) -> Rect {
    let (sel_rect, sel_resp) = ui.allocate_exact_size(size, Sense::click());
    let sel_resp = sel_resp.on_hover_cursor(CursorIcon::PointingHand);
    let bg = if *open || sel_resp.hovered() {
        theme::shade(22)
    } else {
        theme::shade(14)
    };
    ui.painter()
        .rect_filled(sel_rect, CornerRadius::same(7), bg);
    ui.painter().rect_stroke(
        sel_rect,
        CornerRadius::same(7),
        Stroke::new(1.0, theme::shade(18)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        pos2(sel_rect.left() + 12.0, sel_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::medium(13.0),
        theme::text_primary(),
    );
    icons::paint(
        ui.painter(),
        pos2(sel_rect.right() - 14.0, sel_rect.center().y + 0.5),
        bold::CARET_DOWN,
        11.0,
        theme::text_muted(),
        IconStyle::Bold,
    );
    if sel_resp.clicked() {
        *open = !*open;
    }
    sel_rect
}
