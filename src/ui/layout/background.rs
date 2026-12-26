//! Solid off-white workspace backdrop.

use crate::ui::theme;
use egui::{LayerId, Rect};

pub fn paint_backdrop(ctx: &egui::Context, rect: Rect) {
    let painter = ctx.layer_painter(LayerId::background());
    painter.rect_filled(rect, 0.0, theme::bg_base());
}
