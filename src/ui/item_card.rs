//! Shared Termius-style card action buttons (pencil + optional trash) for Hosts & Keychain.

use crate::ui::icons::{self, IconStyle, fill, regular};
use crate::ui::theme;
use egui::{Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};

pub struct CardActionsResponse {
    pub edit_clicked: bool,
    pub delete_clicked: bool,
    #[allow(dead_code)]
    pub hovered: bool,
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
        .on_hover_cursor(egui::CursorIcon::PointingHand)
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
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Delete");
        Some((trash_rect, resp))
    } else {
        None
    };

    let any_hovered = edit_resp.hovered() || trash_resp.as_ref().is_some_and(|(_, r)| r.hovered());

    if show_actions || any_hovered {
        if edit_resp.hovered() {
            ui.painter()
                .rect_filled(edit_rect, CornerRadius::same(6), theme::shade(16));
        }
        icons::paint(
            ui.painter(),
            edit_rect.center(),
            fill::PENCIL_SIMPLE,
            15.0,
            theme::ICON_DARK,
            IconStyle::Fill,
        );

        if let Some((trash_rect, ref r)) = trash_resp {
            if r.hovered() {
                ui.painter().rect_filled(
                    trash_rect,
                    CornerRadius::same(6),
                    Color32::from_rgba_unmultiplied(198, 40, 40, 28),
                );
            }
            icons::paint(
                ui.painter(),
                trash_rect.center(),
                regular::TRASH,
                15.0,
                if r.hovered() {
                    Color32::from_rgb(0xC6, 0x28, 0x28)
                } else {
                    theme::ICON_DARK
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
