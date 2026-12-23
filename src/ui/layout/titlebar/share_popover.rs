//! Multiplayer share popover anchored to a session tab in the titlebar.

use super::{SessionTabView, TitlebarAction};
use crate::ui::components::badge::{paint_beta_badge, paint_icon_pill};
use crate::ui::components::button::{ButtonVariant, button};
use crate::ui::components::input::TextField;
use crate::ui::media::avatar::paint_avatar;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, RichText, Sense, Stroke,
    pos2, vec2,
};
use rust_i18n::t;
use uuid::Uuid;

pub(super) fn render_share_popover(
    ctx: &egui::Context,
    sid: Uuid,
    anchor_right: Pos2,
    sessions: &[SessionTabView<'_>],
    share_toggled_this_frame: bool,
    open_share_session: &mut Option<Uuid>,
    action: &mut TitlebarAction,
) {
    let popup_w = 340.0;
    let screen_w = ctx.content_rect().width();
    let popup_x = (anchor_right.x - popup_w + 18.0).clamp(8.0, (screen_w - popup_w - 8.0).max(8.0));
    let popup_pos = pos2(popup_x, anchor_right.y);
    let copied_key = egui::Id::unique("titlebar_share_copied_until");
    let now = ctx.input(|i| i.time);
    let copied_until = ctx.data(|d| d.get_temp::<f64>(copied_key)).unwrap_or(0.0);
    let just_copied = now < copied_until;

    let gh_input_key = egui::Id::unique("titlebar_share_github_input");
    let gh_input_current = ctx
        .data(|d| d.get_temp::<String>(gh_input_key))
        .unwrap_or_default();
    let nickname_key = egui::Id::unique("titlebar_share_nickname");
    let saved_nickname = ctx
        .data(|d| d.get_temp::<String>(nickname_key))
        .unwrap_or_default();
    let gh_saved_name_key = egui::Id::unique("titlebar_share_github_saved_name");
    let saved_gh = ctx
        .data(|d| d.get_temp::<String>(gh_saved_name_key))
        .filter(|s| !s.is_empty());

    let popup_can_share = ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::unique(("titlebar_can_share_tab", sid)))
            .unwrap_or(true)
    });
    let popup_is_sharing = popup_can_share
        && ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::unique(("titlebar_is_sharing_tab", sid)))
                .unwrap_or(false)
        });
    let tab_connected = sessions
        .iter()
        .find(|s| s.id == sid)
        .map(|s| s.is_connected)
        .unwrap_or(true);

    let area_resp = egui::Area::new(egui::Id::unique("multiplayer_share_popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(popup_pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::DARK_SURFACE)
                .stroke(Stroke::new(1.0, theme::DARK_BORDER))
                .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(popup_w - 28.0);
                    // Header row
                    ui.allocate_ui_with_layout(
                        vec2(popup_w - 28.0, 26.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (icon_r, _) =
                                ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            icons::paint(
                                ui.painter(),
                                icon_r.center(),
                                regular::SHARE_FAT,
                                14.0,
                                theme::TOPBAR_MUTED,
                                IconStyle::Regular,
                            );
                            ui.label(
                                RichText::new(&*t!("mp_title"))
                                    .font(theme::medium(13.5))
                                    .color(theme::TOPBAR_MUTED),
                            );
                            let (badge_r, badge_resp) =
                                ui.allocate_exact_size(vec2(18.0, 16.0), Sense::hover());
                            paint_beta_badge(ui.painter(), badge_r.center());
                            badge_resp.on_hover_text(&*t!("mp_beta_tooltip"));

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if popup_can_share {
                                    let label = if just_copied {
                                        t!("mp_copied")
                                    } else {
                                        t!("mp_copy_link")
                                    };
                                    let label_font = theme::medium(12.5);
                                    let label_w = ui
                                        .painter()
                                        .layout_no_wrap(
                                            label.to_string(),
                                            label_font.clone(),
                                            Color32::WHITE,
                                        )
                                        .size()
                                        .x;
                                    let btn_size = vec2((label_w + 36.0).max(96.0), 26.0);
                                    let (br, bresp) =
                                        ui.allocate_exact_size(btn_size, Sense::click());
                                    let bresp = if tab_connected {
                                        bresp.on_hover_cursor(CursorIcon::PointingHand)
                                    } else {
                                        bresp.on_hover_cursor(CursorIcon::NotAllowed)
                                    };
                                    let bg = if !tab_connected {
                                        Color32::from_rgb(0x25, 0x28, 0x33)
                                    } else if bresp.hovered() {
                                        theme::DARK_SURFACE_HOVER
                                    } else {
                                        theme::DARK_SURFACE_ELEVATED
                                    };
                                    let fg = if tab_connected {
                                        theme::TOPBAR_TEXT
                                    } else {
                                        Color32::from_rgb(0x5A, 0x5E, 0x6E)
                                    };
                                    ui.painter().rect_filled(
                                        br,
                                        CornerRadius::same(theme::RADIUS_SM),
                                        bg,
                                    );
                                    icons::paint(
                                        ui.painter(),
                                        pos2(br.left() + 14.0, br.center().y),
                                        if just_copied {
                                            regular::CHECK
                                        } else {
                                            regular::COPY
                                        },
                                        12.5,
                                        fg,
                                        IconStyle::Regular,
                                    );
                                    ui.painter().text(
                                        pos2(br.left() + 26.0, br.center().y),
                                        Align2::LEFT_CENTER,
                                        &*label,
                                        label_font,
                                        fg,
                                    );
                                    if tab_connected && bresp.clicked() {
                                        *action = TitlebarAction::CopyShareLink(sid);
                                        if !saved_nickname.is_empty() {
                                            ctx.data_mut(|d| {
                                                d.insert_temp(copied_key, now + 1.5);
                                            });
                                        }
                                    }

                                    ui.add_space(6.0);
                                    let mode_key =
                                        egui::Id::unique(("titlebar_share_mode_rw", sid));
                                    let is_rw = ctx
                                        .data(|d| d.get_temp::<bool>(mode_key))
                                        .unwrap_or(false);
                                    let (mr, mresp) = ui
                                        .allocate_exact_size(vec2(52.0, 26.0), Sense::click());
                                    let mresp = mresp.on_hover_cursor(CursorIcon::PointingHand);
                                    let (mbg, mfg, mglyph, mtxt) = mode_badge_style(is_rw);
                                    paint_icon_pill(
                                        ui.painter(),
                                        mr,
                                        mglyph,
                                        mtxt,
                                        mbg,
                                        mfg,
                                        theme::RADIUS_SM,
                                    );
                                    if mresp.clicked() {
                                        let next = !is_rw;
                                        ctx.data_mut(|d| d.insert_temp(mode_key, next));
                                        *action = TitlebarAction::SetSessionShareMode(sid, next);
                                    }
                                } else {
                                    let my_mode_key =
                                        egui::Id::unique(("titlebar_guest_my_mode", sid));
                                    let is_rw = ctx
                                        .data(|d| d.get_temp::<bool>(my_mode_key))
                                        .unwrap_or(false);
                                    let (mr, _) = ui
                                        .allocate_exact_size(vec2(52.0, 26.0), Sense::hover());
                                    let (mbg, mfg, mglyph, mtxt) = mode_badge_style(is_rw);
                                    paint_icon_pill(
                                        ui.painter(),
                                        mr,
                                        mglyph,
                                        mtxt,
                                        mbg,
                                        mfg,
                                        theme::RADIUS_SM,
                                    );
                                }
                            });
                        },
                    );

                    ui.add_space(10.0);
                    let div_y = ui.cursor().top();
                    let div_rect = Rect::from_min_max(
                        pos2(ui.max_rect().left(), div_y),
                        pos2(ui.max_rect().right(), div_y + 1.0),
                    );
                    ui.painter()
                        .rect_filled(div_rect, CornerRadius::ZERO, theme::DARK_DIVIDER);
                    ui.add_space(16.0);

                    let display_name = if !saved_nickname.is_empty() {
                        saved_nickname.as_str()
                    } else {
                        saved_gh.as_deref().unwrap_or("")
                    };
                    let guest_host_key = egui::Id::unique(("titlebar_guest_host", sid));
                    let guest_host: Option<(String, Option<String>)> = if !popup_can_share {
                        ctx.data(|d| d.get_temp(guest_host_key)).flatten()
                    } else {
                        None
                    };

                    if !popup_can_share && guest_host.is_none() {
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&*t!("mp_connecting_to_host"))
                                    .font(theme::medium(12.5))
                                    .color(theme::DARK_MUTED),
                            );
                        });
                        ui.add_space(6.0);
                    } else if let Some((host_nick, host_gh)) = guest_host {
                        participant_row(
                            ui,
                            &host_nick,
                            host_gh.as_deref(),
                            &t!("mp_host_role"),
                        );
                    } else if !display_name.is_empty() {
                        let role = if popup_can_share {
                            t!("mp_host_role")
                        } else {
                            t!("mp_guest_role")
                        };
                        participant_row(ui, display_name, saved_gh.as_deref(), &role);
                    } else {
                        let mut gh_input = gh_input_current;
                        ui.horizontal(|ui| {
                            let input_w = (popup_w - 28.0 - 74.0 - 8.0).max(100.0);
                            let resp = TextField::new("tb_share_gh_input", &mut gh_input)
                                .hint(&t!("mp_github_username_hint"))
                                .leading_icon(regular::BRAND_GITHUB)
                                .width(input_w)
                                .height(30.0)
                                .corner_radius(theme::RADIUS_SM)
                                .dark(true)
                                .show(ui);
                            if resp.changed() {
                                ctx.data_mut(|d| {
                                    d.insert_temp(gh_input_key, gh_input.clone());
                                });
                            }
                            if button(
                                ui,
                                &t!("mp_save"),
                                ButtonVariant::DarkSecondary,
                                vec2(66.0, 30.0),
                            )
                            .clicked()
                            {
                                let cleaned = gh_input.trim().trim_start_matches('@').to_owned();
                                if !cleaned.is_empty() {
                                    *action = TitlebarAction::SaveGithubUsername(cleaned.clone());
                                    ctx.data_mut(|d| {
                                        d.insert_temp(gh_saved_name_key, cleaned);
                                    });
                                }
                            }
                        });
                    }

                    if popup_can_share && !tab_connected {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&*t!("mp_connect_before_share"))
                                    .font(theme::medium(12.0))
                                    .color(theme::TOPBAR_MUTED),
                            );
                        });
                    }

                    let peers_key = egui::Id::unique(("titlebar_share_peers", sid));
                    let connected_peers: Vec<(Uuid, String, Option<String>, bool)> =
                        ctx.data(|d| d.get_temp(peers_key)).unwrap_or_default();

                    if connected_peers.is_empty() && popup_can_share && tab_connected {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(&*t!("mp_empty_hint_1"))
                                    .font(theme::medium(12.5))
                                    .color(theme::DARK_MUTED),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(&*t!("mp_empty_hint_2"))
                                    .font(theme::medium(12.5))
                                    .color(theme::DARK_MUTED),
                            );
                        });
                    } else {
                        for (peer_id, peer_nick, peer_gh, peer_rw) in connected_peers {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (av_r, _) =
                                    ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                paint_avatar(
                                    ui,
                                    av_r,
                                    CornerRadius::same(7),
                                    peer_gh.as_deref(),
                                    &peer_nick,
                                    theme::medium(12.5),
                                );
                                ui.label(
                                    RichText::new(&peer_nick)
                                        .font(theme::medium(13.0))
                                        .color(theme::TOPBAR_TEXT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (pr, presp) = ui.allocate_exact_size(
                                        vec2(48.0, 22.0),
                                        if popup_can_share {
                                            Sense::click()
                                        } else {
                                            Sense::hover()
                                        },
                                    );
                                    let (pbg, pfg, pglyph, ptxt) = mode_badge_style(peer_rw);
                                    paint_icon_pill(
                                        ui.painter(),
                                        pr,
                                        pglyph,
                                        ptxt,
                                        pbg,
                                        pfg,
                                        5,
                                    );
                                    if popup_can_share {
                                        if presp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            *action = TitlebarAction::SetPeerShareMode(
                                                sid, peer_id, !peer_rw,
                                            );
                                        }
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let (kr, kresp) = ui
                                            .allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                        let kresp = kresp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(&*t!("mp_kick"));
                                        let (kbg, kfg) = if kresp.hovered() {
                                            (theme::DARK_DANGER_BG, theme::DARK_DANGER_FG)
                                        } else {
                                            (theme::DARK_SURFACE_ELEVATED, theme::TOPBAR_MUTED)
                                        };
                                        ui.painter().rect_filled(kr, CornerRadius::same(5), kbg);
                                        icons::paint(
                                            ui.painter(),
                                            kr.center(),
                                            regular::X,
                                            11.0,
                                            kfg,
                                            IconStyle::Regular,
                                        );
                                        if kresp.clicked() {
                                            *action = TitlebarAction::KickPeer(sid, peer_id);
                                        }
                                    }
                                });
                            });
                        }
                    }

                    if popup_is_sharing {
                        ui.add_space(10.0);
                        let sdiv_y = ui.cursor().top();
                        let sdiv_rect = Rect::from_min_max(
                            pos2(ui.max_rect().left(), sdiv_y),
                            pos2(ui.max_rect().right(), sdiv_y + 1.0),
                        );
                        ui.painter()
                            .rect_filled(sdiv_rect, CornerRadius::ZERO, theme::DARK_DIVIDER);
                        ui.add_space(10.0);
                        if button(
                            ui,
                            &t!("mp_stop_sharing"),
                            ButtonVariant::DarkDanger,
                            vec2(popup_w - 28.0, 28.0),
                        )
                        .clicked()
                        {
                            *action = TitlebarAction::StopSharing(sid);
                        }
                    }
                    ui.add_space(6.0);
                });
        });

    let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let clicked_outside = !share_toggled_this_frame
        && ctx.input(|i| i.pointer.any_click())
        && ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area_resp.response.rect.contains(p));
    if esc_pressed || clicked_outside {
        *open_share_session = None;
    }
}

fn mode_badge_style(is_rw: bool) -> (Color32, Color32, &'static str, &'static str) {
    if is_rw {
        (
            theme::DARK_RW_BG,
            theme::DARK_RW_FG,
            regular::PENCIL_SIMPLE,
            "RW",
        )
    } else {
        (theme::DARK_RO_BG, theme::DARK_RO_FG, regular::EYE, "RO")
    }
}

fn participant_row(ui: &mut egui::Ui, name: &str, github: Option<&str>, role: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (av_r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        paint_avatar(
            ui,
            av_r,
            CornerRadius::same(7),
            github,
            name,
            theme::medium(12.5),
        );
        ui.label(
            RichText::new(name)
                .font(theme::medium(13.0))
                .color(theme::TOPBAR_TEXT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(role)
                    .font(theme::medium(11.0))
                    .color(Color32::from_rgb(0x6B, 0x72, 0x80)),
            );
        });
    });
}
