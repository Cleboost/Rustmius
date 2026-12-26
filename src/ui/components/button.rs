//! Reusable button and icon-button primitives.

use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Painter, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
    vec2,
};
use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    DangerSubtle,
    Ghost,
    #[allow(dead_code)]
    Link,
    DarkSecondary,
    DarkDanger,
    DarkSuccess,
}

pub fn button(ui: &mut Ui, label: &str, variant: ButtonVariant, min_size: Vec2) -> Response {
    button_enabled(ui, true, label, variant, min_size)
}

pub fn button_enabled(
    ui: &mut Ui,
    enabled: bool,
    label: &str,
    variant: ButtonVariant,
    min_size: Vec2,
) -> Response {
    let (fill, stroke, text_color, font) = match variant {
        ButtonVariant::Primary => (
            if enabled {
                theme::ACCENT_BLUE
            } else {
                theme::shade(22)
            },
            Stroke::NONE,
            if enabled {
                Color32::WHITE
            } else {
                theme::text_disabled()
            },
            theme::semibold(13.0),
        ),
        ButtonVariant::Secondary => (
            theme::shade(18),
            Stroke::NONE,
            theme::text_primary(),
            theme::semibold(13.0),
        ),
        ButtonVariant::Danger => (
            if enabled {
                theme::DANGER
            } else {
                theme::shade(22)
            },
            Stroke::NONE,
            if enabled {
                Color32::WHITE
            } else {
                theme::text_disabled()
            },
            theme::semibold(13.0),
        ),
        ButtonVariant::DangerSubtle => (
            Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 18),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 55)),
            theme::danger(),
            theme::medium(12.0),
        ),
        ButtonVariant::Ghost => (
            Color32::TRANSPARENT,
            Stroke::NONE,
            theme::text_muted(),
            theme::medium(12.5),
        ),
        ButtonVariant::Link => (
            Color32::TRANSPARENT,
            Stroke::NONE,
            theme::accent(),
            theme::medium(12.0),
        ),
        ButtonVariant::DarkSecondary => (
            theme::DARK_SURFACE_ELEVATED,
            Stroke::new(1.0, theme::DARK_BORDER_STRONG),
            theme::TOPBAR_TEXT,
            theme::medium(13.0),
        ),
        ButtonVariant::DarkDanger => (
            theme::DARK_DANGER_BG,
            Stroke::new(1.0, theme::DARK_DANGER_BORDER),
            theme::DARK_DANGER_FG,
            theme::medium(12.5),
        ),
        ButtonVariant::DarkSuccess => (
            theme::DARK_SUCCESS,
            Stroke::NONE,
            Color32::WHITE,
            theme::medium(13.0),
        ),
    };

    let btn = egui::Button::new(RichText::new(label).font(font).color(text_color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme::RADIUS_SM + 1))
        .min_size(min_size);

    let resp = ui.add_enabled(enabled, btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    ui: &mut Ui,
    glyph: &str,
    style: IconStyle,
    icon_size: f32,
    size: Vec2,
    tooltip: Option<&str>,
    danger_hover: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let mut resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if let Some(tip) = tooltip {
        resp = resp.on_hover_text(tip);
    }
    if resp.hovered() {
        let bg = if danger_hover {
            Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 28)
        } else {
            theme::shade(16)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::RADIUS_SM), bg);
    }
    let fg = if danger_hover && resp.hovered() {
        theme::danger()
    } else {
        theme::icon()
    };
    icons::paint(ui.painter(), rect.center(), glyph, icon_size, fg, style);
    resp
}

#[allow(clippy::too_many_arguments)]
pub fn icon_button_at(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    glyph: &str,
    style: IconStyle,
    icon_size: f32,
    active: bool,
    dark: bool,
    close_hover: bool,
) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let mut color = if dark {
        theme::TOPBAR_ICON
    } else {
        theme::icon()
    };
    if resp.hovered() || active {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let bg = if close_hover && resp.hovered() {
            theme::WINDOW_CLOSE_HOVER
        } else if dark {
            theme::TOPBAR_TAB_HOVER
        } else {
            theme::shade(if active { 18 } else { 12 })
        };
        painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_SM), bg);
        if dark {
            color = Color32::WHITE;
        }
    }
    icons::paint(painter, rect.center(), glyph, icon_size, color, style);
    resp
}

/// Width a list row keeps free for its trailing buttons.
pub const ROW_ACTIONS_W: f32 = 270.0;

/// Trailing edit and delete icons of a list row, laid out right to left.
/// Returns `(edit_clicked, delete_clicked)`.
pub fn row_icon_actions(ui: &mut Ui) -> (bool, bool) {
    let size = vec2(28.0, 28.0);
    let mut icon = |glyph, tip: &str, danger| {
        icon_button(ui, glyph, IconStyle::Regular, 15.0, size, Some(tip), danger).clicked()
    };
    let delete = icon(regular::TRASH, &t!("ctx_delete"), true);
    let edit = icon(regular::PENCIL_SIMPLE, &t!("ctx_edit"), false);
    (edit, delete)
}
