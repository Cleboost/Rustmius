//! Floating quick-insert snippets popover anchored above the terminal session bar.

use crate::storage::snippet::Snippet;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Margin, Order, Rect,
    RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};
use rust_i18n::t;
use uuid::Uuid;

pub enum TermSnippetsAction {
    None,
    Insert(Uuid),
    Manage,
    Close,
}

pub fn render_terminal_snippets_popover(
    ctx: &egui::Context,
    tab_id: Uuid,
    term_rect: Rect,
    snippets: &[Snippet],
    query: &mut String,
) -> TermSnippetsAction {
    let mut action = TermSnippetsAction::None;

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        return TermSnippetsAction::Close;
    }

    let w = 320.0_f32.min((term_rect.width() - 16.0).max(200.0));
    let max_h = 310.0_f32.min((term_rect.height() - 16.0).max(150.0));
    let anchor = pos2(term_rect.right() - w - 10.0, term_rect.bottom() - max_h - 6.0);

    let area_resp = Area::new(Id::unique(("term_snippets_popover", tab_id)))
        .order(Order::Foreground)
        .fixed_pos(anchor)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(theme::DARK_SURFACE)
                .stroke(Stroke::new(1.0, theme::DARK_BORDER_STRONG))
                .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                .inner_margin(Margin::same(10))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                })
                .show(ui, |ui| {
                    ui.set_width(w - 20.0);
                    ui.set_max_height(max_h - 20.0);

                    // Search bar
                    let search_resp = ui.add(
                        egui::TextEdit::singleline(query)
                            .id_salt(("term_snip_search", tab_id))
                            .desired_width(f32::INFINITY)
                            .hint_text(
                                RichText::new(&*t!("snip_search"))
                                    .color(theme::DARK_MUTED)
                                    .font(theme::regular(12.5)),
                            )
                            .font(theme::regular(12.5))
                            .text_color(theme::TOPBAR_TEXT),
                    );
                    let focus_id = Id::unique(("term_snip_focus", tab_id));
                    let focused = ui.data_mut(|d| {
                        let was = d.get_temp::<bool>(focus_id).unwrap_or(false);
                        if !was {
                            d.insert_temp(focus_id, true);
                        }
                        was
                    });
                    if !focused {
                        search_resp.request_focus();
                    }

                    ui.add_space(8.0);

                    let matched: Vec<&Snippet> = snippets
                        .iter()
                        .filter(|s| query.trim().is_empty() || s.matches(query))
                        .collect();

                    let list_h = (max_h - 104.0).max(60.0);
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if matched.is_empty() {
                                ui.add_space(16.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(&*t!("snip_empty"))
                                            .font(theme::medium(12.5))
                                            .color(theme::DARK_MUTED),
                                    );
                                });
                            } else {
                                for snip in matched {
                                    let row_w = ui.available_width();
                                    let (rect, resp) = ui
                                        .allocate_exact_size(vec2(row_w, 42.0), Sense::click());
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                    let p = ui.painter();
                                    if resp.hovered() {
                                        p.rect_filled(
                                            rect,
                                            CornerRadius::same(theme::RADIUS_SM),
                                            theme::DARK_SURFACE_HOVER,
                                        );
                                    }
                                    let title = if snip.label.trim().is_empty() {
                                        snip.command.lines().next().unwrap_or("")
                                    } else {
                                        snip.label.as_str()
                                    };
                                    let preview = snip.command.replace('\n', " ↵ ");
                                    let max_tx = (rect.width() - 34.0).max(40.0);

                                    let mut t_job = egui::text::LayoutJob::simple_singleline(
                                        title.to_owned(),
                                        theme::semibold(12.5),
                                        theme::TOPBAR_TEXT,
                                    );
                                    t_job.wrap =
                                        egui::text::TextWrapping::truncate_at_width(max_tx);
                                    let tg = p.layout_job(t_job);

                                    let mut c_job = egui::text::LayoutJob::simple_singleline(
                                        preview,
                                        egui::FontId::monospace(11.0),
                                        theme::DARK_MUTED,
                                    );
                                    c_job.wrap =
                                        egui::text::TextWrapping::truncate_at_width(max_tx);
                                    let cg = p.layout_job(c_job);

                                    p.galley(pos2(rect.left() + 8.0, rect.top() + 5.0), tg, theme::TOPBAR_TEXT);
                                    p.galley(pos2(rect.left() + 8.0, rect.top() + 22.0), cg, theme::DARK_MUTED);

                                    icons::paint(
                                        p,
                                        pos2(rect.right() - 14.0, rect.center().y),
                                        regular::ARROW_LINE_RIGHT,
                                        13.0,
                                        if resp.hovered() {
                                            theme::ACCENT_GREEN
                                        } else {
                                            theme::DARK_MUTED
                                        },
                                        IconStyle::Regular,
                                    );

                                    if resp.clicked() {
                                        action = TermSnippetsAction::Insert(snip.id);
                                    }
                                    ui.add_space(2.0);
                                }
                            }
                        });

                    ui.add_space(6.0);
                    let sep_y = ui.cursor().top();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        sep_y,
                        Stroke::new(1.0, theme::DARK_DIVIDER),
                    );
                    ui.add_space(6.0);

                    let (foot_rect, foot_resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                    let foot_resp = foot_resp.on_hover_cursor(CursorIcon::PointingHand);
                    if foot_resp.hovered() {
                        ui.painter().rect_filled(
                            foot_rect,
                            CornerRadius::same(theme::RADIUS_SM),
                            theme::DARK_SURFACE_ELEVATED,
                        );
                    }
                    ui.painter().rect_stroke(
                        foot_rect,
                        CornerRadius::same(theme::RADIUS_SM),
                        Stroke::new(0.0, Color32::TRANSPARENT),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        foot_rect.center(),
                        Align2::CENTER_CENTER,
                        &*t!("snip_manage"),
                        theme::medium(11.5),
                        theme::DARK_ACCENT,
                    );
                    if foot_resp.clicked() {
                        action = TermSnippetsAction::Manage;
                    }
                });
        });

    // Click outside closes the popover
    let clicked_outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area_resp.response.rect.contains(p))
    });
    if clicked_outside && matches!(action, TermSnippetsAction::None) {
        action = TermSnippetsAction::Close;
    }

    action
}
