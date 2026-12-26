//! Reusable Termius-style split button (`+ <label> | ▾`).

use crate::ui::media::icons::{self, IconStyle, bold};
use crate::ui::theme;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};

pub struct SplitButtonResponse {
    pub primary_clicked: bool,
    pub menu_toggled: bool,
    pub rect: Rect,
}

/// Renders a `+ <label>` primary button paired with a `2px`-separated rotating caret button.
pub fn render_split_button(
    ui: &mut Ui,
    id_salt: &str,
    left_top: egui::Pos2,
    height: f32,
    label: &str,
    menu_open: &mut bool,
) -> SplitButtonResponse {
    let painter = ui.painter();
    let label_galley =
        painter.layout_no_wrap(label.to_string(), theme::semibold(13.0), Color32::WHITE);
    let primary_w = (36.0 + label_galley.size().x + 12.0).max(96.0);
    let primary = Rect::from_min_size(left_top, vec2(primary_w, height));
    let cy = primary.center().y;

    let nresp = ui
        .interact(
            primary,
            ui.scope_id().with((id_salt, "primary")),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    painter.rect_filled(
        primary,
        CornerRadius {
            nw: 8,
            ne: 2,
            sw: 8,
            se: 2,
        },
        if nresp.hovered() {
            theme::ACCENT_BLUE_BOTTOM
        } else {
            theme::ACCENT_BLUE
        },
    );
    let plus_c = pos2(primary.left() + 14.5, cy);
    let plus_stroke = Stroke::new(1.7_f32, Color32::WHITE);
    painter.line_segment(
        [
            pos2(plus_c.x - 5.5, plus_c.y),
            pos2(plus_c.x + 5.5, plus_c.y),
        ],
        plus_stroke,
    );
    painter.line_segment(
        [
            pos2(plus_c.x, plus_c.y - 5.5),
            pos2(plus_c.x, plus_c.y + 5.5),
        ],
        plus_stroke,
    );
    painter.text(
        pos2(primary.left() + 28.0, cy),
        Align2::LEFT_CENTER,
        label,
        theme::semibold(13.0),
        Color32::WHITE,
    );

    let chevron = Rect::from_min_size(
        pos2(primary.right() + 2.0, primary.top()),
        vec2(30.0, height),
    );
    let chresp = ui
        .interact(
            chevron,
            ui.scope_id().with((id_salt, "menu")),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    painter.rect_filled(
        chevron,
        CornerRadius {
            nw: 2,
            ne: 8,
            sw: 2,
            se: 8,
        },
        if chresp.hovered() || *menu_open {
            theme::ACCENT_BLUE_BOTTOM
        } else {
            theme::ACCENT_BLUE
        },
    );
    let chevron_t = ui.ctx().animate_bool_with_time(
        ui.scope_id().with((id_salt, "menu_anim")),
        *menu_open,
        0.14,
    );
    icons::paint_rotated(
        painter,
        chevron.center() + vec2(0.0, 0.5),
        bold::CARET_DOWN,
        12.0,
        Color32::WHITE,
        IconStyle::Bold,
        chevron_t * std::f32::consts::PI,
    );

    let menu_toggled = chresp.clicked();
    if menu_toggled {
        *menu_open = !*menu_open;
    }

    SplitButtonResponse {
        primary_clicked: nresp.clicked(),
        menu_toggled,
        rect: primary.union(chevron),
    }
}
