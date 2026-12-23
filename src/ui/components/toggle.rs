//! Reusable animated toggle switch primitive.

use crate::ui::theme;
use egui::{Color32, CornerRadius, CursorIcon, Sense, Ui, pos2, vec2};

pub fn toggle_switch(ui: &mut Ui, id: &str, value: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    let anim = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id), *value, 0.12);
    let bg = theme::shade(36).lerp_to_gamma(theme::ACCENT_BLUE, anim);
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    let knob_x = rect.left() + 11.0 + anim * 16.0;
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), 8.5, Color32::WHITE);
    changed
}
