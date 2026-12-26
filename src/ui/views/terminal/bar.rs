//! Compact 28px session status & quick-action bar docked below a terminal pane.

use crate::core::term_theme::TermTheme;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme::{self, hex};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;
use uuid::Uuid;

pub const TERM_BAR_H: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermBarAction {
    None,
    OpenSftp,
    OpenSnippets,
    ToggleFind,
    ToggleSplit,
    Reconnect,
}

#[allow(clippy::too_many_arguments)]
fn bar_button(
    ui: &mut Ui,
    id: egui::Id,
    right_x: &mut f32,
    cy: f32,
    glyph: &str,
    label: &str,
    fg: Color32,
    accent: Option<Color32>,
) -> bool {
    let painter = ui.painter();
    let font = theme::medium(11.5);
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let w = 22.0 + galley.size().x + 8.0;
    *right_x -= w + 4.0;
    let rect = Rect::from_min_size(pos2(*right_x, cy - 10.5), vec2(w, 21.0));
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        let hover_bg = accent
            .map(|c| c.gamma_multiply(0.22))
            .unwrap_or(Color32::from_white_alpha(20));
        painter.rect_filled(rect, CornerRadius::same(5), hover_bg);
    }
    let color = if resp.hovered() {
        accent.unwrap_or(Color32::WHITE)
    } else {
        accent.map(|c| c.gamma_multiply(0.9)).unwrap_or(fg)
    };
    icons::paint(
        painter,
        pos2(rect.left() + 11.0, cy),
        glyph,
        13.0,
        color,
        IconStyle::Regular,
    );
    painter.text(
        pos2(rect.left() + 21.0, cy),
        Align2::LEFT_CENTER,
        label,
        theme::medium(11.5),
        color,
    );
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
pub fn render_terminal_bar(
    ui: &mut Ui,
    tab_id: Uuid,
    rect: Rect,
    term_theme: &TermTheme,
    title: &str,
    hostname: &str,
    port: u16,
    connected: bool,
    can_sftp: bool,
    can_split: bool,
    is_split: bool,
    active_pane: bool,
) -> TermBarAction {
    let painter = ui.painter_at(rect);
    let bg_base = hex(term_theme.background);
    // Slightly lift/shift the bar from the terminal background so it reads as chrome.
    let bar_bg = Color32::from_rgb(
        bg_base.r().saturating_add(10),
        bg_base.g().saturating_add(12),
        bg_base.b().saturating_add(16),
    );
    let fg = hex(term_theme.foreground);
    let muted = Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 165);

    painter.rect_filled(rect, 0.0, bar_bg);
    painter.hline(
        rect.x_range(),
        rect.top() + 0.5,
        Stroke::new(
            1.0,
            if active_pane && is_split {
                theme::accent().gamma_multiply(0.65)
            } else {
                Color32::from_white_alpha(18)
            },
        ),
    );

    let cy = rect.center().y;

    // Left: status dot + title + address
    let dot_color = if connected {
        theme::ACCENT_GREEN
    } else {
        theme::DANGER
    };
    painter.circle_filled(pos2(rect.left() + 12.0, cy), 3.5, dot_color);

    let addr = if port == 22 || hostname.is_empty() {
        hostname.to_owned()
    } else {
        format!("{hostname}:{port}")
    };
    let left_text = if addr.is_empty() || addr == title {
        title.to_owned()
    } else {
        format!("{title}  ·  {addr}")
    };

    // Right: action buttons (laid out right-to-left)
    let mut right_x = rect.right() - 6.0;
    let mut action = TermBarAction::None;

    if !connected
        && can_sftp
        && bar_button(
            ui,
            ui.scope_id().with((tab_id, "tbar_reconn")),
            &mut right_x,
            cy,
            regular::REFRESH,
            &t!("reconnect"),
            muted,
            Some(theme::ACCENT_GREEN),
        )
    {
        action = TermBarAction::Reconnect;
    }

    if can_split
        && bar_button(
            ui,
            ui.scope_id().with((tab_id, "tbar_split")),
            &mut right_x,
            cy,
            regular::COLUMNS,
            &t!("term_bar_split"),
            muted,
            if is_split { Some(theme::accent()) } else { None },
        )
    {
        action = TermBarAction::ToggleSplit;
    }

    if bar_button(
        ui,
        ui.scope_id().with((tab_id, "tbar_find")),
        &mut right_x,
        cy,
        regular::SEARCH,
        &t!("term_bar_find"),
        muted,
        None,
    ) {
        action = TermBarAction::ToggleFind;
    }

    if connected
        && bar_button(
            ui,
            ui.scope_id().with((tab_id, "tbar_snip")),
            &mut right_x,
            cy,
            regular::BRACKETS_CURLY,
            &t!("term_bar_snippets"),
            muted,
            None,
        )
    {
        action = TermBarAction::OpenSnippets;
    }

    if can_sftp
        && bar_button(
            ui,
            ui.scope_id().with((tab_id, "tbar_sftp")),
            &mut right_x,
            cy,
            regular::FOLDER_SIMPLE,
            &t!("term_bar_sftp"),
            muted,
            Some(theme::DARK_ACCENT),
        )
    {
        action = TermBarAction::OpenSftp;
    }

    let max_left_w = (right_x - rect.left() - 28.0).max(24.0);
    let mut job = egui::text::LayoutJob::simple_singleline(left_text, theme::medium(11.5), muted);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_left_w);
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.left() + 22.0, cy - galley.size().y * 0.5),
        galley,
        muted,
    );

    action
}
