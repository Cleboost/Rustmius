//! Shared card primitives: section card, choice card, and flat item card (Hosts & Keychain).

use crate::ui::media::icons::{self, IconStyle, fill, regular};
use crate::ui::theme;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Margin, Painter, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

pub const CARD_HEIGHT: f32 = 64.0;
pub const CARD_CORNER_RADIUS: u8 = 12;

pub struct CardActionsResponse {
    pub edit_clicked: bool,
    pub delete_clicked: bool,
    #[allow(dead_code)]
    pub hovered: bool,
}

pub struct ItemCardResponse {
    pub clicked: bool,
    #[allow(dead_code)]
    pub double_clicked: bool,
    #[allow(dead_code)]
    pub secondary_clicked: bool,
    pub edit_clicked: bool,
    pub delete_clicked: bool,
    #[allow(dead_code)]
    pub drag_started: bool,
    #[allow(dead_code)]
    pub drag_stopped: bool,
    #[allow(dead_code)]
    pub hovered: bool,
}

/// Framed translucent section card with an optional title heading.
pub fn section_card(ui: &mut Ui, title: Option<&str>, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(theme::card())
        .stroke(Stroke::new(1.0_f32, theme::shade(14)))
        .corner_radius(CornerRadius::same(theme::RADIUS_LG))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(t) = title {
                ui.label(
                    RichText::new(t)
                        .font(theme::semibold(13.0))
                        .color(theme::text_primary()),
                );
                ui.add_space(6.0);
            }
            add_contents(ui);
        });
}

/// Clickable onboarding/mode choice card with leading colored icon tile.
#[allow(dead_code)]
pub fn choice_card(ui: &mut Ui, accent: Color32, glyph: &str, title: &str, subtitle: &str) -> bool {
    let w = ui.available_width();
    let h = 68.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();

    let bg = if resp.hovered() {
        theme::card_hover()
    } else {
        theme::card()
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS_LG), bg);
    let border = if resp.hovered() {
        Stroke::new(1.2_f32, theme::accent())
    } else {
        Stroke::new(1.0_f32, theme::shade(16))
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::RADIUS_LG),
        border,
        StrokeKind::Inside,
    );

    let badge = Rect::from_min_size(
        pos2(rect.left() + 14.0, rect.center().y - 20.0),
        vec2(40.0, 40.0),
    );
    painter.rect_filled(badge, CornerRadius::same(9), accent);
    icons::paint(
        painter,
        badge.center(),
        glyph,
        20.0,
        Color32::WHITE,
        IconStyle::Fill,
    );

    let tx = badge.right() + 14.0;
    painter.text(
        pos2(tx, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(14.0),
        theme::text_primary(),
    );
    painter.text(
        pos2(tx, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        subtitle,
        theme::regular(12.0),
        theme::text_muted(),
    );

    resp.clicked()
}

/// One line of text cut with an ellipsis at `max_w`.
fn elided(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    painter.layout_job(job)
}

/// Paints the card surface: a soft shadow lifts it on light, a crisp border & accent lift on dark.
pub fn paint_card_frame(painter: &Painter, rect: Rect, hovered: bool, selected: bool) {
    let fill = if hovered {
        theme::card_hover()
    } else {
        theme::card()
    };
    let stroke = if selected {
        Stroke::new(1.5_f32, theme::accent())
    } else if hovered {
        if theme::is_dark() {
            Stroke::new(1.0_f32, theme::accent().gamma_multiply(0.55))
        } else {
            Stroke::new(1.0_f32, theme::shade(34))
        }
    } else if theme::is_dark() {
        Stroke::new(1.0_f32, Color32::from_white_alpha(18))
    } else {
        Stroke::new(1.0_f32, theme::shade(14))
    };
    if !theme::is_dark() {
        let shadow = egui::epaint::Shadow {
            offset: [0, if hovered { 3 } else { 1 }],
            blur: if hovered { 12 } else { 4 },
            spread: 0,
            color: Color32::from_black_alpha(if hovered { 26 } else { 16 }),
        };
        painter.add(shadow.as_shape(rect, CornerRadius::same(CARD_CORNER_RADIUS)));
    }
    painter.rect(
        rect,
        CornerRadius::same(CARD_CORNER_RADIUS),
        fill,
        stroke,
        StrokeKind::Inside,
    );
}

/// Renders a flat item card (icon badge, title, subtitle, and optional edit/delete actions)
/// inside `rect`.
#[allow(clippy::too_many_arguments)]
pub fn render_item_card(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    rect: Rect,
    title: &str,
    subtitle: &str,
    selected: bool,
    show_edit: bool,
    show_delete: bool,
    paint_icon: impl FnOnce(&Painter, Rect),
) -> ItemCardResponse {
    let card_resp = ui
        .interact(
            rect,
            ui.scope_id().with((id_salt, "card")),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);

    paint_card_frame(ui.painter(), rect, card_resp.hovered(), selected);

    let badge_size = 40.0;
    let badge = Rect::from_min_size(
        pos2(rect.left() + 12.0, rect.center().y - badge_size * 0.5),
        vec2(badge_size, badge_size),
    );
    paint_icon(ui.painter(), badge);

    let actions_w = if show_edit && show_delete {
        68.0
    } else if show_edit || show_delete {
        38.0
    } else {
        12.0
    };
    let tx = badge.right() + 12.0;
    let right_pad = if card_resp.hovered() || selected {
        actions_w
    } else {
        12.0
    };
    let max_w = (rect.right() - tx - right_pad).max(40.0);

    let label = elided(
        ui.painter(),
        title,
        theme::semibold(13.5),
        theme::text_primary(),
        max_w,
    );
    let detail = elided(
        ui.painter(),
        subtitle,
        theme::regular(12.0),
        theme::text_muted(),
        max_w,
    );
    let top = rect.center().y - (label.size().y + 3.0 + detail.size().y) * 0.5;
    let detail_y = top + label.size().y + 3.0;
    ui.painter()
        .galley(pos2(tx, top), label, theme::text_primary());
    ui.painter()
        .galley(pos2(tx, detail_y), detail, theme::text_muted());

    let actions = if show_edit {
        render_card_actions(
            ui,
            id_salt,
            rect,
            show_delete,
            card_resp.hovered() || selected,
        )
    } else {
        CardActionsResponse {
            edit_clicked: false,
            delete_clicked: false,
            hovered: false,
        }
    };

    ItemCardResponse {
        clicked: card_resp.clicked() && !actions.edit_clicked && !actions.delete_clicked,
        double_clicked: card_resp.double_clicked()
            && !actions.edit_clicked
            && !actions.delete_clicked,
        secondary_clicked: card_resp.secondary_clicked(),
        edit_clicked: actions.edit_clicked,
        delete_clicked: actions.delete_clicked,
        drag_started: card_resp.drag_started(),
        drag_stopped: card_resp.drag_stopped(),
        hovered: card_resp.hovered() || actions.hovered,
    }
}

/// Paints and interacts with the trailing edit (filled pencil) and optional
/// delete (trash) icon buttons on a card.
pub fn render_card_actions(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    card_rect: Rect,
    show_delete: bool,
    show_actions: bool,
) -> CardActionsResponse {
    let edit_center_x = if show_delete {
        card_rect.right() - 52.0
    } else {
        card_rect.right() - 22.0
    };
    let edit_rect =
        Rect::from_center_size(pos2(edit_center_x, card_rect.center().y), vec2(28.0, 28.0));
    let edit_resp = ui
        .interact(
            edit_rect,
            ui.scope_id().with((&id_salt, "edit")),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Edit");

    let trash_resp = if show_delete {
        let trash_rect = Rect::from_center_size(
            pos2(card_rect.right() - 22.0, card_rect.center().y),
            vec2(28.0, 28.0),
        );
        let resp = ui
            .interact(
                trash_rect,
                ui.scope_id().with((&id_salt, "trash")),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Delete");
        Some((trash_rect, resp))
    } else {
        None
    };

    let any_hovered = edit_resp.hovered() || trash_resp.as_ref().is_some_and(|(_, r)| r.hovered());

    if show_actions || any_hovered {
        if edit_resp.hovered() {
            ui.painter().rect_filled(
                edit_rect,
                CornerRadius::same(theme::RADIUS_SM),
                theme::shade(16),
            );
        }
        icons::paint(
            ui.painter(),
            edit_rect.center(),
            fill::PENCIL_SIMPLE,
            15.0,
            theme::icon(),
            IconStyle::Fill,
        );

        if let Some((trash_rect, ref r)) = trash_resp {
            if r.hovered() {
                ui.painter().rect_filled(
                    trash_rect,
                    CornerRadius::same(theme::RADIUS_SM),
                    Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 28),
                );
            }
            icons::paint(
                ui.painter(),
                trash_rect.center(),
                regular::TRASH,
                15.0,
                if r.hovered() {
                    theme::danger()
                } else {
                    theme::icon()
                },
                IconStyle::Regular,
            );
        }
    }

    CardActionsResponse {
        edit_clicked: edit_resp.clicked(),
        delete_clicked: trash_resp.as_ref().is_some_and(|(_, r)| r.clicked()),
        hovered: any_hovered,
    }
}
