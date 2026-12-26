//! Search box over the top right corner of a terminal.

use crate::core::terminal::TerminalState;
use crate::ui::components::button::icon_button_at;
use crate::ui::media::icons::{IconStyle, regular};
use crate::ui::theme;
use egui::{Align2, CornerRadius, Key, Margin, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use rust_i18n::t;
use uuid::Uuid;

#[derive(Default)]
pub struct TerminalSearch {
    text: String,
    missing: bool,
    focused: bool,
}

/// Draws the box if `search` is open, and closes it on Escape.
pub fn render_search(
    ui: &mut Ui,
    id: Uuid,
    area: Rect,
    terminal: &mut TerminalState,
    search: &mut Option<TerminalSearch>,
) {
    let Some(state) = search else {
        return;
    };
    let width = 340.0_f32.min(area.width() - 24.0);
    let rect = Rect::from_min_size(
        pos2(area.right() - width - 16.0, area.top() + 8.0),
        vec2(width, 40.0),
    );
    let mut ui = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(("search", id)));
    // Keeps clicks between the buttons from reaching the terminal.
    ui.interact(rect, ui.scope_id().with("back"), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same(theme::RADIUS_LG),
        theme::DARK_SURFACE,
        egui::Stroke::new(1.0_f32, theme::TOPBAR_TAB_HOVER),
        egui::StrokeKind::Inside,
    );
    let center = rect.center().y;
    let button = |ui: &mut Ui, right: f32, salt: &str, glyph: &str, hint: &str| {
        let rect = Rect::from_center_size(pos2(rect.right() - right, center), vec2(28.0, 28.0));
        let style = IconStyle::Regular;
        icon_button_at(
            ui, &painter, rect, salt, glyph, style, 14.0, false, true, false,
        )
        .on_hover_text(hint)
        .clicked()
    };
    let close = button(&mut ui, 20.0, "close", regular::X, &t!("close"));
    let newer_hint = t!("term_find_newer");
    let mut newer = button(&mut ui, 50.0, "newer", regular::CARET_DOWN, &newer_hint);
    let older_hint = t!("term_find_older");
    let mut older = button(&mut ui, 80.0, "older", regular::CARET_UP, &older_hint);

    let none = t!("term_find_none");
    let mut text_right = rect.right() - 100.0;
    if state.missing {
        let shown = painter.text(
            pos2(text_right, center),
            Align2::RIGHT_CENTER,
            &*none,
            theme::regular(11.5),
            theme::TOPBAR_MUTED,
        );
        text_right = shown.left() - 8.0;
    }
    let font = theme::regular(13.0);
    let row = ui.fonts_mut(|f| f.row_height(&font));
    let field = Rect::from_min_max(
        pos2(rect.left() + 14.0, center - row * 0.5),
        pos2(text_right, center + row * 0.5),
    );
    let hint = t!("term_find");
    let resp = ui.put(
        field,
        egui::TextEdit::singleline(&mut state.text)
            .id_salt("text")
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(font.clone())
            .text_color(theme::TOPBAR_TEXT)
            .desired_width(field.width())
            .hint_text(
                egui::RichText::new(&*hint)
                    .font(font)
                    .color(theme::TOPBAR_MUTED),
            ),
    );
    if resp.lost_focus() {
        let (enter, escape, shift) = ui.input(|i| {
            (
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
            )
        });
        if escape {
            *search = None;
            return;
        }
        older |= enter && !shift;
        newer |= enter && shift;
    }
    // Otherwise the next key would go to the shell.
    if older || newer || !state.focused {
        state.focused = true;
        resp.request_focus();
    }
    if resp.changed() {
        terminal.clear_selection();
        older = true;
    }
    if older || newer {
        state.missing = !terminal.find(&state.text, older) && !state.text.is_empty();
    }
    if close {
        *search = None;
    }
}
