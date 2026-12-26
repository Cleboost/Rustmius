//! Terminal theme picker: a grid of live previews painted with each theme's own colours.

use crate::core::term_theme::{TERM_THEMES, TermTheme, by_id};
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

const COLUMNS: usize = 3;
const GAP: f32 = 12.0;
const PREVIEW_H: f32 = 68.0;
const NAME_H: f32 = 26.0;

/// Returns `true` when the user picked another theme.
pub fn theme_grid(ui: &mut Ui, selected_id: &mut String) -> bool {
    let selected = by_id(selected_id).id;
    let mut changed = false;
    let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    for row in TERM_THEMES.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for term in row {
                if theme_tile(ui, term, width, term.id == selected) && term.id != selected {
                    *selected_id = term.id.to_string();
                    changed = true;
                }
            }
        });
    }
    changed
}

fn theme_tile(ui: &mut Ui, term: &TermTheme, width: f32, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, PREVIEW_H + NAME_H), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, term.name)
    });
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }

    let preview = Rect::from_min_size(rect.min, vec2(width, PREVIEW_H));
    let radius = CornerRadius::same(theme::RADIUS_MD);
    let painter = ui.painter();
    painter.rect_filled(preview, radius, theme::hex(term.background));
    painter
        .with_clip_rect(preview.shrink(2.0).intersect(ui.clip_rect()))
        .galley(
            preview.min + vec2(10.0, 9.0),
            ui.fonts_mut(|f| f.layout_job(sample(term))),
            theme::hex(term.foreground),
        );
    let border = if selected {
        Stroke::new(2.0, theme::accent())
    } else if resp.has_focus() {
        Stroke::new(2.0, theme::focus_ring())
    } else if resp.hovered() {
        Stroke::new(1.0, theme::text_muted())
    } else {
        Stroke::new(1.0, theme::shade(36))
    };
    painter.rect_stroke(preview, radius, border, StrokeKind::Inside);

    let name_y = preview.bottom() + NAME_H * 0.5 + 1.0;
    let (font, color) = if selected {
        (theme::semibold(12.5), theme::text_primary())
    } else {
        (theme::regular(12.5), theme::text_sidebar())
    };
    painter.text(
        pos2(rect.left() + 2.0, name_y),
        Align2::LEFT_CENTER,
        term.name,
        font,
        color,
    );
    if selected {
        icons::paint(
            painter,
            pos2(rect.right() - 9.0, name_y),
            regular::CHECK,
            14.0,
            theme::accent(),
            IconStyle::Regular,
        );
    }
    resp.clicked()
}

/// A short shell session touching the colours people judge a theme by.
fn sample(term: &TermTheme) -> LayoutJob {
    let [_, red, green, yellow, blue, magenta, cyan, _] =
        [0, 1, 2, 3, 4, 5, 6, 7].map(|i| term.ansi[i]);
    let mut job = LayoutJob::default();
    for (text, color) in [
        ("root@web", green),
        (":", term.foreground),
        ("~/app", blue),
        ("$ ls\n", term.foreground),
        ("src  ", blue),
        ("run.sh  ", green),
        ("link\n", cyan),
        ("error ", red),
        ("warn ", yellow),
        ("main ", magenta),
        ("ok", term.foreground),
    ] {
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::monospace(11.0),
                color: theme::hex(color),
                line_height: Some(17.0),
                ..Default::default()
            },
        );
    }
    job
}
