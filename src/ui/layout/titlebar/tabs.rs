//! Titlebar tab strip rendering (SFTP + Session tabs + horizontal wheel scroll + "+").

use super::{ActiveTab, SessionTabView, TitlebarAction};
use crate::storage::OsKind;
use crate::ui::media::icons::{self, IconStyle, fill, regular};
use crate::ui::media::os_icons::paint_os_mini_badge;
use crate::ui::theme;
use egui::{Color32, CornerRadius, CursorIcon, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use rust_i18n::t;
use uuid::Uuid;

pub(super) fn render_tab_strip(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    active: ActiveTab,
    sessions: &[SessionTabView<'_>],
    open_share_session: &mut Option<Uuid>,
    action: &mut TitlebarAction,
) -> (Option<(Uuid, Pos2, String)>, bool) {
    let ctx = ui.ctx().clone();
    let left = rect.left();
    let right = rect.right();
    let cy = rect.center().y;
    let tab_top = rect.top() + 9.0;
    let tab_bot = rect.top() + 39.0;

    let tabs_left = left + 187.0;
    let tabs_right_limit = (right - 151.0).max(tabs_left);
    let plus_reserve = 36.0;
    let max_tabs_right = (tabs_right_limit - plus_reserve).max(tabs_left);
    let tabs_clip_rect = Rect::from_min_max(
        pos2(tabs_left, rect.top()),
        pos2(max_tabs_right, rect.bottom()),
    );
    let scroll_id = ui.scope_id().with("titlebar_tabs_scroll_x");
    let prev_scroll_x = ctx.data(|d| d.get_temp::<f32>(scroll_id).unwrap_or(0.0));
    let mut scroll_x = prev_scroll_x;
    if ui.rect_contains_pointer(tabs_clip_rect) {
        let delta = ctx.input(|i| i.smooth_scroll_delta);
        let wheel = if delta.x.abs() > delta.y.abs() {
            delta.x
        } else {
            delta.y
        };
        if wheel != 0.0 {
            scroll_x = (scroll_x - wheel).max(0.0);
        }
    }

    let tab_painter = painter.with_clip_rect(tabs_clip_rect);
    let mut x = tabs_left - scroll_x;
    let mut total_tabs_width = 0.0_f32;
    let mut share_anchor: Option<(Uuid, Pos2, String)> = None;
    let mut share_toggled_this_frame = false;

    #[allow(clippy::too_many_arguments)]
    let mut tab = |ui: &mut Ui,
                   id: egui::Id,
                   session_id: Option<Uuid>,
                   glyph: &str,
                   os: Option<OsKind>,
                   title: &str,
                   is_active: bool,
                   closable: bool,
                   is_sharing: bool,
                   peer_count: usize|
     -> (bool, bool, f32) {
        let fg = if is_active {
            theme::TOPBAR_TEXT
        } else {
            theme::TOPBAR_MUTED
        };
        let font = theme::medium(13.0);
        let title_galley = tab_painter.layout_no_wrap(title.to_owned(), font, fg);
        let tw = title_galley.size().x;
        let badge_galley = (is_sharing && peer_count > 0).then(|| {
            tab_painter.layout_no_wrap(
                peer_count.to_string(),
                theme::medium(10.5),
                theme::DARK_RO_FG,
            )
        });
        let badge_w = badge_galley.as_ref().map(|g| (g.size().x + 8.0).max(16.0));
        let badge_reserve = badge_w.map(|w| w + 4.0).unwrap_or(0.0);
        let width = if closable {
            32.0 + tw + 34.0 + badge_reserve
        } else {
            32.0 + tw + 15.0
        };
        let r = Rect::from_min_max(pos2(x, tab_top), pos2(x + width, tab_bot));
        let hit_r = r.intersect(tabs_clip_rect);
        let (resp_hovered, resp_clicked) = if hit_r.width() > 0.0 {
            let resp = ui
                .interact(hit_r, id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            (resp.hovered(), resp.clicked())
        } else {
            (false, false)
        };
        let bg = if is_active {
            theme::TOPBAR_TAB_ACTIVE
        } else if resp_hovered {
            theme::TOPBAR_TAB_HOVER
        } else {
            theme::TOPBAR_TAB_INACTIVE
        };

        let mut close_clicked = false;
        let mut cresp_hovered = false;
        let cr = Rect::from_center_size(pos2(x + 16.0, cy), vec2(20.0, 20.0));
        if closable && hit_r.width() > 0.0 {
            let hit_cr = cr.intersect(tabs_clip_rect);
            let (hovered, clicked) = if hit_cr.width() > 0.0 {
                let cresp = ui
                    .interact(hit_cr, id.with("close"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                (cresp.hovered(), cresp.clicked())
            } else {
                (false, false)
            };
            cresp_hovered = hovered;
            close_clicked = clicked;
        }

        let show_close = closable && (is_active || resp_hovered || cresp_hovered);

        if hit_r.width() > 0.0 {
            tab_painter.rect_filled(r, CornerRadius::same(theme::RADIUS_SM), bg);
            if show_close {
                if cresp_hovered {
                    tab_painter.rect_filled(cr, CornerRadius::same(4), theme::TOPBAR_TAB_HOVER);
                }
                icons::paint(
                    &tab_painter,
                    cr.center(),
                    regular::X,
                    12.0,
                    theme::TOPBAR_TEXT,
                    IconStyle::Regular,
                );
            } else {
                match os {
                    Some(kind) if kind != OsKind::Unknown => {
                        paint_os_mini_badge(&tab_painter, pos2(x + 16.0, cy), kind);
                    }
                    _ => {
                        icons::paint(
                            &tab_painter,
                            pos2(x + 16.0, cy),
                            glyph,
                            14.0,
                            if is_active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(0xDD, 0xE0, 0xE7)
                            },
                            IconStyle::Fill,
                        );
                    }
                }
            }
            tab_painter.galley(
                pos2(x + 32.0, cy - title_galley.size().y * 0.5),
                title_galley,
                fg,
            );
        }

        let mut share_clicked = false;
        let is_share_open = session_id.is_some() && session_id == *open_share_session;
        if closable && hit_r.width() > 0.0 {
            let sr = Rect::from_center_size(pos2(r.right() - 16.0, cy), vec2(20.0, 20.0));
            let hit_sr = sr.intersect(tabs_clip_rect);
            let (sresp_hovered, sresp_clicked) = if hit_sr.width() > 0.0 {
                let sresp = ui
                    .interact(hit_sr, id.with("share"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                (sresp.hovered(), sresp.clicked())
            } else {
                (false, false)
            };
            if sresp_hovered || is_share_open {
                tab_painter.rect_filled(sr, CornerRadius::same(4), theme::TOPBAR_TAB_HOVER);
            }
            if is_sharing || resp_hovered || sresp_hovered || is_share_open {
                let share_color = if is_sharing {
                    Color32::from_rgb(0x4A, 0xDE, 0x80)
                } else {
                    theme::TOPBAR_TEXT
                };
                icons::paint(
                    &tab_painter,
                    sr.center(),
                    regular::SHARE_FAT,
                    13.0,
                    share_color,
                    IconStyle::Regular,
                );
            }
            if let (Some(bg_galley), Some(bw)) = (badge_galley, badge_w) {
                let br =
                    Rect::from_center_size(pos2(sr.left() - bw * 0.5 - 2.0, cy), vec2(bw, 16.0));
                tab_painter.rect_filled(br, CornerRadius::same(8), theme::DARK_RO_BG);
                tab_painter.galley(
                    pos2(
                        br.center().x - bg_galley.size().x * 0.5,
                        br.center().y - bg_galley.size().y * 0.5,
                    ),
                    bg_galley,
                    theme::DARK_RO_FG,
                );
            }
            share_clicked = sresp_clicked;
            if share_clicked && let Some(sid) = session_id {
                *open_share_session = if is_share_open { None } else { Some(sid) };
                share_toggled_this_frame = true;
            }
            if let Some(sid) = session_id
                && *open_share_session == Some(sid)
            {
                share_anchor = Some((sid, pos2(r.right(), r.bottom() + 6.0), title.to_owned()));
            }
        }
        let clicked = resp_clicked && !close_clicked && !share_clicked;
        x += width + 4.0;
        total_tabs_width += width + 4.0;
        (clicked, close_clicked, x)
    };

    let (sftp_clicked, _, mut end_x) = tab(
        ui,
        ui.scope_id().with("tab_sftp"),
        None,
        fill::FOLDER_SIMPLE,
        None,
        &t!("tab_sftp"),
        active == ActiveTab::Sftp,
        false,
        false,
        0,
    );
    if sftp_clicked {
        *action = TitlebarAction::Select(ActiveTab::Sftp);
    }

    for s in sessions {
        let (glyph, os) = if s.is_serial {
            (regular::PLUG, None)
        } else {
            (fill::TERMINAL_WINDOW, Some(s.os))
        };
        let (clicked, closed, nx) = tab(
            ui,
            ui.scope_id().with(("tab_session", s.id)),
            Some(s.id),
            glyph,
            os,
            s.title,
            active == ActiveTab::Session(s.id),
            true,
            s.is_sharing,
            s.peer_count,
        );
        if clicked {
            *action = TitlebarAction::Select(ActiveTab::Session(s.id));
        }
        if closed {
            *action = TitlebarAction::CloseSession(s.id);
        }
        end_x = nx;
    }

    let max_scroll = (total_tabs_width - 4.0 - tabs_clip_rect.width()).max(0.0);
    let clamped_scroll = scroll_x.clamp(0.0, max_scroll);
    if clamped_scroll != prev_scroll_x {
        ctx.data_mut(|d| d.insert_temp(scroll_id, clamped_scroll));
    }

    // "+" new tab
    let plus_cx = (end_x - 4.0 + 23.0).min(tabs_right_limit - 13.0);
    let plus = Rect::from_center_size(pos2(plus_cx, cy), vec2(26.0, 26.0));
    let presp = ui
        .interact(plus, ui.scope_id().with("tb_plus"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let pcol = if presp.hovered() {
        theme::TOPBAR_TEXT
    } else {
        Color32::from_rgb(0x67, 0x6A, 0x79)
    };
    if presp.hovered() {
        painter.rect_filled(
            plus,
            CornerRadius::same(theme::RADIUS_SM),
            theme::TOPBAR_TAB_HOVER,
        );
    }
    icons::paint(
        painter,
        plus.center(),
        regular::PLUS,
        15.0,
        pcol,
        IconStyle::Regular,
    );
    if presp.clicked() {
        *action = TitlebarAction::Select(ActiveTab::Vaults);
    }

    (share_anchor, share_toggled_this_frame)
}
