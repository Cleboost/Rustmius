//! Termius-style Settings modal (General + Terminal + Sync Vault).

mod term_themes;

use crate::i18n::Language;
use crate::storage::gist_sync::SyncConfig;
use crate::storage::store::{AppSettings, AppTheme};
use crate::ui::components::popover::{MenuEntry, MenuIcon, render_popover_menu};
use crate::ui::components::segmented::segmented_control;
use crate::ui::components::setting_row::setting_row;
use crate::ui::media::avatar;
use crate::ui::media::icons::{self, IconStyle, bold, fill, regular};
use crate::ui::theme;
use egui::{
    Align2, Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Terminal,
    SyncVault,
    Multiplayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncOnboardingStep {
    ChooseMode,
    Configure { is_existing: bool },
}

pub struct SettingsModalState {
    pub open: bool,
    pub tab: SettingsTab,
    pub lang_menu_open: bool,
    pub sync_step: SyncOnboardingStep,
    pub token_input: String,
    pub show_token: bool,
    pub password_input: String,
    pub confirm_password_input: String,
    pub show_password: bool,
    pub sync_busy: bool,
    pub sync_status: Option<String>,
    pub sync_error: Option<String>,
}

impl Default for SettingsModalState {
    fn default() -> Self {
        Self {
            open: false,
            tab: SettingsTab::General,
            lang_menu_open: false,
            sync_step: SyncOnboardingStep::ChooseMode,
            token_input: String::new(),
            show_token: false,
            password_input: String::new(),
            confirm_password_input: String::new(),
            show_password: false,
            sync_busy: false,
            sync_status: None,
            sync_error: None,
        }
    }
}

pub enum SyncUiAction {
    None,
    CreateNew { token: String, password: String },
    ConnectExisting { token: String, password: String },
    SyncNow,
    ToggleAutoSync(bool),
    ToggleAutoUnlock(bool),
    Disconnect,
}

use crate::ui::components::toggle::toggle_switch;

pub(crate) fn _unused_placeholder() {}

fn settings_card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(theme::modal_surface_elevated())
        .stroke(Stroke::new(1.0_f32, theme::shade(14)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

pub fn render_settings_modal(
    ctx: &egui::Context,
    state: &mut SettingsModalState,
    settings: &mut AppSettings,
    sync_cfg: Option<&SyncConfig>,
) -> (SyncUiAction, bool) {
    let mut action = SyncUiAction::None;
    let mut settings_changed = false;
    if !state.open {
        return (action, false);
    }

    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("settings_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(90));
            if resp.clicked() {
                state.open = false;
            }
        });

    let modal_w = (screen.width() - 80.0).min(820.0);
    let modal_h = (screen.height() - 80.0).min(540.0);
    let modal_rect = Rect::from_center_size(screen.center(), vec2(modal_w, modal_h));

    egui::Area::new(egui::Id::unique("settings_modal"))
        .order(egui::Order::Foreground)
        .fixed_pos(modal_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(modal_w, modal_h), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(12), theme::modal_bg());
            painter.rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(1.0_f32, theme::shade(24)),
                StrokeKind::Inside,
            );

            // Top bar of modal
            let header_h = 46.0;
            let header = Rect::from_min_size(rect.min, vec2(modal_w, header_h));
            painter.hline(
                header.x_range(),
                header.bottom(),
                Stroke::new(1.0_f32, theme::separator()),
            );
            painter.text(
                pos2(header.left() + 20.0, header.center().y),
                Align2::LEFT_CENTER,
                &*t!("settings_title"),
                theme::semibold(14.5),
                theme::text_primary(),
            );

            let close_r = Rect::from_center_size(
                pos2(header.right() - 24.0, header.center().y),
                vec2(28.0, 28.0),
            );
            let close_resp = ui
                .interact(
                    close_r,
                    ui.scope_id().with("settings_close"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if close_resp.hovered() {
                painter.rect_filled(close_r, CornerRadius::same(6), theme::shade(16));
            }
            icons::paint(
                painter,
                close_r.center(),
                regular::X,
                14.0,
                theme::text_muted(),
                IconStyle::Regular,
            );
            if close_resp.clicked() {
                state.open = false;
            }

            // Left sidebar inside modal
            let side_w = 186.0;
            let side_rect = Rect::from_min_max(
                pos2(rect.left(), header.bottom()),
                pos2(rect.left() + side_w, rect.bottom()),
            );
            painter.rect_filled(
                side_rect,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 12,
                    se: 0,
                },
                theme::light(40),
            );
            painter.vline(
                side_rect.right(),
                side_rect.y_range(),
                Stroke::new(1.0_f32, theme::separator()),
            );

            let tabs = [
                (
                    SettingsTab::General,
                    &*t!("settings_general"),
                    regular::GEAR,
                    IconStyle::Regular,
                ),
                (
                    SettingsTab::Terminal,
                    &*t!("settings_terminal"),
                    fill::TERMINAL_WINDOW,
                    IconStyle::Fill,
                ),
                (
                    SettingsTab::SyncVault,
                    &*t!("settings_sync_vault"),
                    regular::CLOUD,
                    IconStyle::Regular,
                ),
                (
                    SettingsTab::Multiplayer,
                    &*t!("mp_title"),
                    regular::SHARE_FAT,
                    IconStyle::Regular,
                ),
            ];
            for (i, (t, label, glyph, style)) in tabs.iter().enumerate() {
                let item = Rect::from_min_size(
                    pos2(
                        side_rect.left() + 10.0,
                        side_rect.top() + 14.0 + i as f32 * 40.0,
                    ),
                    vec2(side_w - 20.0, 34.0),
                );
                let resp = ui
                    .interact(item, ui.scope_id().with(("set_tab", i)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if state.tab == *t {
                    painter.rect_filled(item, CornerRadius::same(7), theme::shade(18));
                } else if resp.hovered() {
                    painter.rect_filled(item, CornerRadius::same(7), theme::shade(10));
                }
                icons::paint(
                    painter,
                    pos2(item.left() + 18.0, item.center().y),
                    glyph,
                    15.0,
                    theme::icon(),
                    *style,
                );
                painter.text(
                    pos2(item.left() + 36.0, item.center().y),
                    Align2::LEFT_CENTER,
                    *label,
                    theme::medium(13.5),
                    theme::text_primary(),
                );
                if *t == SettingsTab::SyncVault && sync_cfg.is_some() {
                    painter.circle_filled(
                        pos2(item.right() - 14.0, item.center().y),
                        4.0,
                        theme::ACCENT_GREEN,
                    );
                }
                if *t == SettingsTab::Multiplayer {
                    let bc = pos2(item.right() - 18.0, item.center().y);
                    let badge_r = Rect::from_center_size(bc, vec2(18.0, 16.0));
                    crate::ui::components::badge::paint_beta_badge(painter, bc);
                    ui.interact(
                        badge_r,
                        ui.scope_id().with("beta_badge_tip"),
                        Sense::hover(),
                    )
                    .on_hover_text(&*t!("mp_beta_tooltip"));
                }
                if resp.clicked() {
                    state.tab = *t;
                }
            }

            painter.text(
                pos2(side_rect.left() + 22.0, side_rect.bottom() - 22.0),
                Align2::LEFT_CENTER,
                &*t!("settings_version"),
                theme::regular(12.0),
                theme::text_muted(),
            );
            painter.text(
                pos2(side_rect.right() - 18.0, side_rect.bottom() - 22.0),
                Align2::RIGHT_CENTER,
                env!("CARGO_PKG_VERSION"),
                theme::regular(12.0),
                theme::text_muted(),
            );

            // Right content
            let content_rect =
                Rect::from_min_max(pos2(side_rect.right(), header.bottom()), rect.max).shrink(24.0);
            let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));

            match state.tab {
                SettingsTab::General => {
                    let mut lang_anchor: Option<Rect> = None;
                    egui::ScrollArea::vertical().show(&mut content_ui, |ui| {
                        settings_card(ui, |ui| {
                            let desc = t!("general_theme_desc");
                            setting_row(ui, &t!("general_theme_title"), Some(&*desc), |ui| {
                                // Listed backwards: the row lays its control out right to left.
                                settings_changed |= segmented_control(
                                    ui,
                                    &mut settings.theme,
                                    &[
                                        (AppTheme::Dark, &*t!("theme_dark")),
                                        (AppTheme::Light, &*t!("theme_light")),
                                        (AppTheme::System, &*t!("theme_system")),
                                    ],
                                    64.0,
                                );
                            });
                        });
                        ui.add_space(6.0);
                        settings_card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(
                                        RichText::new(&*t!("general_language_title"))
                                            .font(theme::semibold(13.5))
                                            .color(theme::text_primary()),
                                    );
                                    ui.label(
                                        RichText::new(&*t!("general_language_desc"))
                                            .font(theme::regular(12.0))
                                            .color(theme::text_muted()),
                                    );
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (sel_rect, sel_resp) = ui
                                            .allocate_exact_size(vec2(126.0, 32.0), Sense::click());
                                        let sel_resp = sel_resp
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        let bg = if state.lang_menu_open || sel_resp.hovered() {
                                            theme::shade(22)
                                        } else {
                                            theme::shade(14)
                                        };
                                        ui.painter().rect_filled(
                                            sel_rect,
                                            CornerRadius::same(7),
                                            bg,
                                        );
                                        ui.painter().rect_stroke(
                                            sel_rect,
                                            CornerRadius::same(7),
                                            Stroke::new(1.0_f32, theme::shade(18)),
                                            StrokeKind::Inside,
                                        );
                                        ui.painter().text(
                                            pos2(sel_rect.left() + 12.0, sel_rect.center().y),
                                            Align2::LEFT_CENTER,
                                            settings.language.label(),
                                            theme::medium(13.0),
                                            theme::text_primary(),
                                        );
                                        icons::paint(
                                            ui.painter(),
                                            pos2(
                                                sel_rect.right() - 14.0,
                                                sel_rect.center().y + 0.5,
                                            ),
                                            bold::CARET_DOWN,
                                            11.0,
                                            theme::text_muted(),
                                            IconStyle::Bold,
                                        );
                                        if sel_resp.clicked() {
                                            state.lang_menu_open = !state.lang_menu_open;
                                        }
                                        lang_anchor = Some(sel_rect);
                                    },
                                );
                            });
                        });
                    });

                    if let Some(anchor) = lang_anchor
                        && let Some(id) = render_popover_menu(
                            ctx,
                            "settings_lang_popover",
                            anchor,
                            148.0,
                            &mut state.lang_menu_open,
                            &[
                                MenuEntry::item(
                                    0,
                                    MenuIcon::Badge("EN"),
                                    "English",
                                    settings.language == Language::En,
                                ),
                                MenuEntry::item(
                                    1,
                                    MenuIcon::Badge("FR"),
                                    "Français",
                                    settings.language == Language::Fr,
                                ),
                                MenuEntry::item(
                                    2,
                                    MenuIcon::Badge("ES"),
                                    "Español",
                                    settings.language == Language::Es,
                                ),
                            ],
                        )
                    {
                        let next = match id {
                            0 => Language::En,
                            1 => Language::Fr,
                            _ => Language::Es,
                        };
                        if settings.language != next {
                            settings.language = next;
                            crate::i18n::apply(next);
                            settings_changed = true;
                        }
                    }
                }
                SettingsTab::Terminal => {
                    egui::ScrollArea::vertical().show(&mut content_ui, |ui| {
                        settings_card(ui, |ui| {
                            ui.label(
                                RichText::new(&*t!("term_settings_title"))
                                    .font(theme::semibold(14.0))
                                    .color(theme::text_primary()),
                            );
                            ui.add_space(14.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&*t!("term_copy_on_select"))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if toggle_switch(
                                            ui,
                                            "set_copy_on_select",
                                            &mut settings.copy_on_select,
                                        ) {
                                            settings_changed = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&*t!("term_bright_bold"))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if toggle_switch(
                                            ui,
                                            "set_bright_bold",
                                            &mut settings.bright_bold,
                                        ) {
                                            settings_changed = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&*t!("term_text_size"))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let plus_btn =
                                            egui::Button::new("+").min_size(vec2(28.0, 28.0));
                                        if ui
                                            .add(plus_btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            settings.text_size =
                                                (settings.text_size + 1.0).min(28.0);
                                            settings_changed = true;
                                        }
                                        ui.label(
                                            RichText::new(format!("{}", settings.text_size as i32))
                                                .font(theme::medium(13.0))
                                                .color(theme::text_primary()),
                                        );
                                        let minus_btn =
                                            egui::Button::new("-").min_size(vec2(28.0, 28.0));
                                        if ui
                                            .add(minus_btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            settings.text_size =
                                                (settings.text_size - 1.0).max(9.0);
                                            settings_changed = true;
                                        }
                                    },
                                );
                            });
                        });

                        ui.add_space(14.0);

                        settings_card(ui, |ui| {
                            ui.label(
                                RichText::new(&*t!("term_theme_title"))
                                    .font(theme::semibold(14.0))
                                    .color(theme::text_primary()),
                            );
                            ui.label(
                                RichText::new(&*t!("term_theme_desc"))
                                    .font(theme::regular(12.0))
                                    .color(theme::text_muted()),
                            );
                            ui.add_space(8.0);
                            settings_changed |=
                                term_themes::theme_grid(ui, &mut settings.terminal_theme);
                        });
                    });
                }
                SettingsTab::SyncVault => {
                    egui::ScrollArea::vertical().show(&mut content_ui, |ui| {
                        action = render_sync_vault_tab(ui, state, sync_cfg, settings.auto_unlock);
                    });
                }
                SettingsTab::Multiplayer => {
                    egui::ScrollArea::vertical().show(&mut content_ui, |ui| {
                        settings_card(ui, |ui| {
                            ui.label(
                                RichText::new(&*t!("mp_title"))
                                    .font(theme::semibold(14.0))
                                    .color(theme::text_primary()),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&*t!("mp_settings_desc"))
                                    .font(theme::regular(12.5))
                                    .color(theme::text_muted()),
                            );
                            ui.add_space(14.0);

                            let nick_edit_key = egui::Id::unique("settings_gh_avatar_last_edit");
                            let nick_commit_key = egui::Id::unique("settings_gh_avatar_committed");
                            let mut nick_has_focus = false;
                            let mut nick_lost_focus = false;
                            let now = ui.ctx().input(|i| i.time);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&*t!("mp_settings_nickname"))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mut nick = settings
                                            .multiplayer_nickname
                                            .clone()
                                            .unwrap_or_default();
                                        let resp = ui.add_sized(
                                            vec2(220.0, 30.0),
                                            egui::TextEdit::singleline(&mut nick)
                                                .hint_text(&*t!("mp_nickname_hint")),
                                        );
                                        nick_has_focus = resp.has_focus();
                                        nick_lost_focus = resp.lost_focus();
                                        let use_github_avatar =
                                            settings.multiplayer_github.is_some();
                                        if resp.changed() {
                                            let trimmed = nick.trim().trim_start_matches('@');
                                            settings.multiplayer_nickname = if trimmed.is_empty() {
                                                None
                                            } else {
                                                Some(trimmed.to_owned())
                                            };
                                            if use_github_avatar {
                                                settings.multiplayer_github =
                                                    settings.multiplayer_nickname.clone();
                                            }
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp(nick_edit_key, now);
                                            });
                                            settings_changed = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            let mut enabled = settings.multiplayer_github.is_some();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&*t!("mp_settings_github_avatar"))
                                        .font(theme::regular(13.0))
                                        .color(theme::text_primary()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if toggle_switch(ui, "set_use_github_avatar", &mut enabled)
                                        {
                                            settings.multiplayer_github = if enabled {
                                                settings.multiplayer_nickname.clone()
                                            } else {
                                                None
                                            };
                                            settings_changed = true;
                                        }
                                        if enabled && let Some(gh) = &settings.multiplayer_github {
                                            let committed: Option<String> =
                                                ui.ctx().data(|d| d.get_temp(nick_commit_key));
                                            let last_edit: Option<f64> =
                                                ui.ctx().data(|d| d.get_temp(nick_edit_key));
                                            let effective_gh =
                                                if committed.as_deref() == Some(gh.as_str()) {
                                                    Some(gh.clone())
                                                } else if nick_lost_focus
                                                    || !nick_has_focus
                                                    || last_edit.is_none_or(|t| now - t >= 0.4)
                                                {
                                                    ui.ctx().data_mut(|d| {
                                                        d.insert_temp(nick_commit_key, gh.clone());
                                                        d.remove::<f64>(nick_edit_key);
                                                    });
                                                    Some(gh.clone())
                                                } else {
                                                    ui.ctx().request_repaint_after(
                                                        std::time::Duration::from_millis(400),
                                                    );
                                                    committed
                                                };

                                            ui.add_space(8.0);
                                            let (av_r, _) = ui.allocate_exact_size(
                                                vec2(24.0, 24.0),
                                                Sense::hover(),
                                            );
                                            if let Some(preview_gh) = effective_gh {
                                                avatar::paint_github_avatar(
                                                    ui,
                                                    av_r,
                                                    CornerRadius::same(6),
                                                    &preview_gh,
                                                    &preview_gh,
                                                    theme::medium(11.5),
                                                );
                                            } else {
                                                avatar::paint_avatar_fallback(
                                                    ui,
                                                    av_r,
                                                    CornerRadius::same(6),
                                                    gh,
                                                    theme::medium(11.5),
                                                );
                                            }
                                        } else {
                                            ui.ctx().data_mut(|d| {
                                                d.remove::<String>(nick_commit_key);
                                                d.remove::<f64>(nick_edit_key);
                                            });
                                        }
                                    },
                                );
                            });
                        });
                    });
                }
            }
        });

    (action, settings_changed)
}

const GITHUB_NEW_TOKEN_URL: &str =
    "https://github.com/settings/tokens/new?scopes=gist&description=Rustmius+Sync+Vault";

fn styled_secret_field(
    ui: &mut Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    leading_icon: &str,
    show: &mut bool,
    allow_toggle: bool,
) {
    let h = 36.0;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());

    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), theme::input_bg());

    icons::paint(
        ui.painter(),
        pos2(rect.left() + 15.0, rect.center().y),
        leading_icon,
        14.5,
        theme::text_muted(),
        IconStyle::Regular,
    );

    let right_pad = if allow_toggle { 34.0 } else { 10.0 };
    let text_left = rect.left() + 32.0;
    let edit_w = (rect.right() - right_pad - text_left).max(1.0);
    let font = theme::regular(13.0);
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let edit_rect = Rect::from_center_size(
        pos2(text_left + edit_w * 0.5, rect.center().y),
        vec2(edit_w, row_h),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(text)
            .id_salt(id)
            .password(!*show)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(font.clone())
            .text_color(theme::text_primary())
            .desired_width(edit_w)
            .hint_text(
                RichText::new(hint)
                    .color(theme::text_placeholder())
                    .font(font),
            ),
    );

    if allow_toggle {
        let eye_r =
            Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(26.0, 26.0));
        let eye_resp = ui
            .interact(eye_r, ui.scope_id().with((id, "eye")), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if eye_resp.hovered() {
            ui.painter()
                .rect_filled(eye_r, CornerRadius::same(6), theme::shade(12));
        }
        let glyph = if *show {
            regular::EYE_SLASH
        } else {
            regular::EYE
        };
        icons::paint(
            ui.painter(),
            eye_r.center(),
            glyph,
            14.5,
            theme::text_muted(),
            IconStyle::Regular,
        );
        if eye_resp.clicked() {
            *show = !*show;
        }
    }

    let stroke = if resp.has_focus() {
        Stroke::new(1.5_f32, theme::focus_ring())
    } else {
        Stroke::new(1.0_f32, theme::shade(24))
    };
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(8), stroke, StrokeKind::Inside);
}

fn choice_card(ui: &mut Ui, accent: Color32, glyph: &str, title: &str, subtitle: &str) -> bool {
    let w = ui.available_width();
    let h = 68.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();

    let bg = if resp.hovered() {
        theme::card_hover()
    } else {
        theme::card()
    };
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    let border = if resp.hovered() {
        Stroke::new(1.2_f32, theme::accent())
    } else {
        Stroke::new(1.0_f32, theme::shade(16))
    };
    painter.rect_stroke(rect, CornerRadius::same(10), border, StrokeKind::Inside);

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

fn render_sync_vault_tab(
    ui: &mut Ui,
    state: &mut SettingsModalState,
    sync_cfg: Option<&SyncConfig>,
    auto_unlock: bool,
) -> SyncUiAction {
    let mut action = SyncUiAction::None;

    if let Some(cfg) = sync_cfg {
        settings_card(ui, |ui| {
            ui.horizontal(|ui| {
                let (badge, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                ui.painter()
                    .rect_filled(badge, CornerRadius::same(9), theme::ACCENT_GREEN);
                icons::paint(
                    ui.painter(),
                    badge.center(),
                    fill::CLOUD,
                    20.0,
                    Color32::WHITE,
                    IconStyle::Fill,
                );
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(&*t!("sync_active_title"))
                            .font(theme::semibold(14.5))
                            .color(theme::text_primary()),
                    );
                    ui.label(
                        RichText::new(&*t!("sync_active_desc"))
                            .font(theme::regular(12.0))
                            .color(theme::text_muted()),
                    );
                });
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Gist ID : {}", cfg.gist_id))
                        .font(theme::regular(12.0))
                        .color(theme::text_muted()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let open_btn = egui::Button::new(
                        RichText::new(&*t!("sync_open_github"))
                            .font(theme::medium(12.0))
                            .color(theme::accent()),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE);
                    if ui
                        .add(open_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                            "https://gist.github.com/{}",
                            cfg.gist_id
                        )));
                    }
                });
            });

            let last = cfg
                .last_sync
                .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
                .unwrap_or_else(|| t!("sync_never").to_string());
            ui.label(
                RichText::new(format!("{} : {last}", &*t!("sync_last_sync")))
                    .font(theme::regular(12.0))
                    .color(theme::text_muted()),
            );

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&*t!("sync_auto"))
                        .font(theme::regular(13.0))
                        .color(theme::text_primary()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut auto = cfg.auto_sync;
                    if toggle_switch(ui, "set_auto_sync", &mut auto) {
                        action = SyncUiAction::ToggleAutoSync(auto);
                    }
                });
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&*t!("sync_auto_unlock"))
                        .font(theme::regular(13.0))
                        .color(theme::text_primary()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut unlock = auto_unlock;
                    if toggle_switch(ui, "set_auto_unlock", &mut unlock) {
                        action = SyncUiAction::ToggleAutoUnlock(unlock);
                    }
                });
            });

            if let Some(status) = &state.sync_status {
                ui.add_space(8.0);
                ui.label(RichText::new(status).color(theme::accent()).size(12.5));
            }
            if let Some(err) = &state.sync_error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).color(theme::danger()).size(12.5));
            }

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let sync_label = if state.sync_busy {
                    t!("sync_in_progress")
                } else {
                    t!("sync_now")
                };
                let sync_btn = egui::Button::new(
                    RichText::new(&*sync_label)
                        .color(Color32::WHITE)
                        .font(theme::semibold(13.0)),
                )
                .fill(theme::ACCENT_BLUE)
                .corner_radius(CornerRadius::same(7))
                .min_size(vec2(124.0, 34.0));
                if ui
                    .add_enabled(!state.sync_busy, sync_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    action = SyncUiAction::SyncNow;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let disc_btn = egui::Button::new(
                        RichText::new(&*t!("sync_disconnect"))
                            .color(theme::danger())
                            .font(theme::medium(13.0)),
                    )
                    .fill(theme::shade(16))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(vec2(110.0, 34.0));
                    if ui
                        .add_enabled(!state.sync_busy, disc_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = SyncUiAction::Disconnect;
                    }
                });
            });
        });
        return action;
    }

    match state.sync_step {
        SyncOnboardingStep::ChooseMode => {
            ui.horizontal(|ui| {
                let (badge, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter()
                    .rect_filled(badge, CornerRadius::same(11), theme::ACCENT_BLUE);
                icons::paint(
                    ui.painter(),
                    badge.center(),
                    fill::CLOUD,
                    22.0,
                    Color32::WHITE,
                    IconStyle::Fill,
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(&*t!("sync_hero_title"))
                            .font(theme::semibold(16.0))
                            .color(theme::text_primary()),
                    );
                    ui.label(
                        RichText::new(&*t!("sync_hero_desc"))
                            .font(theme::regular(12.5))
                            .color(theme::text_muted()),
                    );
                });
            });

            ui.add_space(18.0);
            ui.label(
                RichText::new(&*t!("sync_question"))
                    .font(theme::semibold(13.5))
                    .color(theme::text_primary()),
            );
            ui.add_space(10.0);

            if choice_card(
                ui,
                theme::ACCENT_BLUE,
                fill::PLUS,
                &t!("sync_new_title"),
                &t!("sync_new_desc"),
            ) {
                state.sync_error = None;
                state.sync_status = None;
                state.sync_step = SyncOnboardingStep::Configure { is_existing: false };
            }

            ui.add_space(10.0);

            if choice_card(
                ui,
                theme::ACCENT_GREEN,
                fill::VAULT,
                &t!("sync_existing_title"),
                &t!("sync_existing_desc"),
            ) {
                state.sync_error = None;
                state.sync_status = None;
                state.sync_step = SyncOnboardingStep::Configure { is_existing: true };
            }
        }
        SyncOnboardingStep::Configure { is_existing } => {
            settings_card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (badge, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(
                        badge,
                        CornerRadius::same(8),
                        if is_existing {
                            theme::ACCENT_GREEN
                        } else {
                            theme::ACCENT_BLUE
                        },
                    );
                    icons::paint(
                        ui.painter(),
                        badge.center(),
                        if is_existing {
                            fill::VAULT
                        } else {
                            fill::CLOUD
                        },
                        17.0,
                        Color32::WHITE,
                        IconStyle::Fill,
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let heading = if is_existing {
                            &*t!("sync_existing_title")
                        } else {
                            &*t!("sync_new_title")
                        };
                        ui.label(
                            RichText::new(heading)
                                .font(theme::semibold(14.5))
                                .color(theme::text_primary()),
                        );
                        ui.label(
                            RichText::new(&*t!("sync_step_2"))
                                .font(theme::regular(11.5))
                                .color(theme::text_muted()),
                        );
                    });
                });

                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&*t!("sync_token_label"))
                            .font(theme::medium(12.5))
                            .color(theme::text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let gen_btn = egui::Button::new(
                            RichText::new(&*t!("sync_generate_token"))
                                .font(theme::semibold(11.5))
                                .color(theme::accent()),
                        )
                        .fill(theme::ACCENT_BLUE.linear_multiply(0.12))
                        .stroke(Stroke::new(
                            1.0_f32,
                            theme::ACCENT_BLUE.linear_multiply(0.3),
                        ))
                        .corner_radius(CornerRadius::same(6));
                        if ui
                            .add(gen_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.ctx()
                                .open_url(egui::OpenUrl::new_tab(GITHUB_NEW_TOKEN_URL));
                        }
                    });
                });
                ui.add_space(6.0);
                styled_secret_field(
                    ui,
                    "sync_token_input",
                    &mut state.token_input,
                    "ghp_xxxxxxxxxxxxxxxxxxxx",
                    regular::KEY,
                    &mut state.show_token,
                    true,
                );

                ui.add_space(12.0);
                ui.label(
                    RichText::new(&*t!("sync_master_pass"))
                        .font(theme::medium(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(6.0);
                styled_secret_field(
                    ui,
                    "sync_pass_input",
                    &mut state.password_input,
                    &t!("panel_password"),
                    regular::LOCK,
                    &mut state.show_password,
                    true,
                );

                if !is_existing {
                    ui.add_space(10.0);
                    styled_secret_field(
                        ui,
                        "sync_pass_confirm",
                        &mut state.confirm_password_input,
                        &t!("sync_master_pass_confirm"),
                        regular::LOCK,
                        &mut state.show_password,
                        false,
                    );
                }

                if let Some(status) = &state.sync_status {
                    ui.add_space(10.0);
                    ui.label(RichText::new(status).color(theme::accent()).size(12.5));
                }
                if let Some(err) = &state.sync_error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(err).color(theme::danger()).size(12.5));
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let back_btn = egui::Button::new(
                        RichText::new(&*t!("sync_back"))
                            .font(theme::medium(13.0))
                            .color(theme::text_primary()),
                    )
                    .fill(theme::shade(16))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(vec2(92.0, 36.0));
                    if ui
                        .add_enabled(!state.sync_busy, back_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.sync_error = None;
                        state.sync_step = SyncOnboardingStep::ChooseMode;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cta_text = if state.sync_busy {
                            &*t!("sync_connecting")
                        } else if is_existing {
                            &*t!("sync_find_connect")
                        } else {
                            &*t!("sync_create_sync")
                        };
                        let cta = egui::Button::new(
                            RichText::new(cta_text)
                                .color(Color32::WHITE)
                                .font(theme::semibold(13.0)),
                        )
                        .fill(theme::ACCENT_BLUE)
                        .corner_radius(CornerRadius::same(7))
                        .min_size(vec2(180.0, 36.0));

                        if ui
                            .add_enabled(!state.sync_busy, cta)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            if state.token_input.trim().is_empty() {
                                state.sync_error = Some(t!("sync_err_token").to_string());
                            } else if state.password_input.is_empty() {
                                state.sync_error = Some(t!("sync_err_pass").to_string());
                            } else if !is_existing
                                && state.password_input != state.confirm_password_input
                            {
                                state.sync_error = Some(t!("sync_err_pass_mismatch").to_string());
                            } else {
                                state.sync_error = None;
                                if is_existing {
                                    action = SyncUiAction::ConnectExisting {
                                        token: state.token_input.trim().to_string(),
                                        password: state.password_input.clone(),
                                    };
                                } else {
                                    action = SyncUiAction::CreateNew {
                                        token: state.token_input.trim().to_string(),
                                        password: state.password_input.clone(),
                                    };
                                }
                            }
                        }
                    });
                });
            });
        }
    }

    action
}
