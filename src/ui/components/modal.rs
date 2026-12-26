//! Unified modal shell, confirmation dialog, and text prompt dialog primitives.

use crate::ui::components::button::{ButtonVariant, button, button_enabled, icon_button_at};
use crate::ui::components::input::TextField;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align, Align2, Color32, CornerRadius, Id, Layout, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalTone {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalHeaderStyle {
    Standard,
    DarkBar,
}

pub struct ModalConfig<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub header_icon: Option<(&'static str, Color32)>,
    pub width: f32,
    pub fixed_height: Option<f32>,
    pub tone: ModalTone,
    pub header_style: ModalHeaderStyle,
    pub dismiss_on_backdrop: bool,
    pub dismiss_on_escape: bool,
    pub show_close_button: bool,
}

impl<'a> ModalConfig<'a> {
    pub fn light(id: &'a str, title: &'a str, width: f32) -> Self {
        Self {
            id,
            title,
            header_icon: None,
            width,
            fixed_height: None,
            tone: ModalTone::Light,
            header_style: ModalHeaderStyle::Standard,
            dismiss_on_backdrop: false,
            dismiss_on_escape: true,
            show_close_button: true,
        }
    }

    pub fn dark(id: &'a str, title: &'a str, width: f32) -> Self {
        Self {
            id,
            title,
            header_icon: None,
            width,
            fixed_height: None,
            tone: ModalTone::Dark,
            header_style: ModalHeaderStyle::Standard,
            dismiss_on_backdrop: false,
            dismiss_on_escape: true,
            show_close_button: true,
        }
    }
}

/// Renders a centered modal with backdrop, drop shadow, rounded frame, header bar, and body.
/// Returns `true` if the modal was dismissed (close button, Escape, backdrop, or body setting `*close = true`).
pub fn show_modal(
    ctx: &egui::Context,
    config: ModalConfig<'_>,
    body: impl FnOnce(&mut Ui, &mut bool),
) -> bool {
    let mut closed = false;
    if config.dismiss_on_escape && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return true;
    }

    let screen = ctx.content_rect();
    let backdrop_alpha = match config.tone {
        ModalTone::Light => 95,
        ModalTone::Dark => 140,
    };
    egui::Area::new(Id::unique((config.id, "backdrop")))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(backdrop_alpha));
            if config.dismiss_on_backdrop && resp.clicked() {
                closed = true;
            }
        });

    let modal_w = (screen.width() - 64.0).min(config.width);
    let (bg, border, hdr_bg, hdr_text, sep) = match (config.tone, config.header_style) {
        (ModalTone::Light, ModalHeaderStyle::Standard) => (
            theme::modal_bg(),
            theme::shade(24),
            theme::modal_bg(),
            theme::text_primary(),
            theme::separator(),
        ),
        (ModalTone::Light, ModalHeaderStyle::DarkBar) => (
            theme::modal_bg(),
            theme::shade(24),
            theme::TOPBAR_LEFT,
            theme::TOPBAR_TEXT,
            theme::separator(),
        ),
        (ModalTone::Dark, _) => (
            theme::DARK_SURFACE,
            theme::DARK_BORDER,
            theme::DARK_SURFACE,
            theme::TOPBAR_TEXT,
            theme::DARK_DIVIDER,
        ),
    };

    let area = egui::Area::new(Id::unique((config.id, "surface")))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0));

    area.show(ctx, |ui| {
        let header_h = 46.0;
        let frame_fill = bg;
        let frame = egui::Frame::NONE
            .fill(frame_fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(theme::RADIUS_MODAL));

        frame.show(ui, |ui| {
            ui.set_width(modal_w);
            if let Some(h) = config.fixed_height {
                ui.set_height(h.min(screen.height() - 64.0));
            }

            // Header bar
            let (header, _) = ui.allocate_exact_size(vec2(modal_w, header_h), Sense::hover());
            let painter = ui.painter().clone();
            if config.header_style == ModalHeaderStyle::DarkBar {
                painter.rect_filled(
                    header,
                    CornerRadius {
                        nw: theme::RADIUS_MODAL,
                        ne: theme::RADIUS_MODAL,
                        sw: 0,
                        se: 0,
                    },
                    hdr_bg,
                );
            } else {
                painter.hline(header.x_range(), header.bottom(), Stroke::new(1.0, sep));
            }

            let mut text_x = header.left() + 20.0;
            if let Some((glyph, color)) = config.header_icon {
                icons::paint(
                    &painter,
                    pos2(text_x + 6.0, header.center().y),
                    glyph,
                    16.0,
                    color,
                    IconStyle::Regular,
                );
                text_x += 22.0;
            }
            painter.text(
                pos2(text_x, header.center().y),
                Align2::LEFT_CENTER,
                config.title,
                theme::semibold(14.5),
                hdr_text,
            );

            if config.show_close_button {
                let close_r = Rect::from_center_size(
                    pos2(header.right() - 24.0, header.center().y),
                    vec2(28.0, 28.0),
                );
                let dark_close = matches!(
                    (config.tone, config.header_style),
                    (ModalTone::Dark, _) | (_, ModalHeaderStyle::DarkBar)
                );
                if icon_button_at(
                    ui,
                    &painter,
                    close_r,
                    (config.id, "close"),
                    regular::X,
                    IconStyle::Regular,
                    14.0,
                    false,
                    dark_close,
                    false,
                )
                .clicked()
                {
                    closed = true;
                }
            }

            // Body container
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width((modal_w - 36.0).max(100.0));
                    body(ui, &mut closed);
                });
        });

        // Subtle outer border polish when fixed height is used
        let rect = ui.min_rect();
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS_MODAL),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    });

    closed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmResult {
    None,
    Confirm,
    Cancel,
}

#[allow(clippy::too_many_arguments)]
pub fn show_confirm_dialog(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    message: &str,
    confirm_label: &str,
    cancel_label: &str,
    is_danger: bool,
) -> ConfirmResult {
    let mut result = ConfirmResult::None;
    let closed = show_modal(ctx, ModalConfig::light(id, title, 360.0), |ui, close| {
        ui.label(
            RichText::new(message)
                .font(theme::regular(13.0))
                .color(theme::text_sidebar()),
        );
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let variant = if is_danger {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Primary
            };
            if button(ui, confirm_label, variant, vec2(88.0, 34.0)).clicked() {
                result = ConfirmResult::Confirm;
                *close = true;
            }
            if button(ui, cancel_label, ButtonVariant::Secondary, vec2(88.0, 34.0)).clicked() {
                result = ConfirmResult::Cancel;
                *close = true;
            }
        });
    });
    if closed && result == ConfirmResult::None {
        result = ConfirmResult::Cancel;
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptResult {
    None,
    Submit,
    Cancel,
}

#[allow(clippy::too_many_arguments)]
pub fn show_prompt_dialog(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    subtitle: Option<&str>,
    value: &mut String,
    hint: &str,
    confirm_label: &str,
    cancel_label: &str,
    secret: Option<&mut bool>,
    required: bool,
) -> PromptResult {
    let mut result = PromptResult::None;
    let closed = show_modal(ctx, ModalConfig::light(id, title, 380.0), |ui, close| {
        if let Some(sub) = subtitle {
            ui.label(
                RichText::new(sub)
                    .font(theme::regular(12.5))
                    .color(theme::text_muted()),
            );
            ui.add_space(10.0);
        }
        let valid = !required || !value.trim().is_empty();
        let mut field = TextField::new(id, value)
            .hint(hint)
            .auto_focus(true)
            .invalid(required && !valid);
        if let Some(show) = secret {
            field = field.secret(show, true).leading_icon(regular::LOCK);
        }
        let resp = field.show(ui);
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
            && (resp.has_focus() || resp.lost_focus());

        ui.add_space(14.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_enabled(
                ui,
                valid,
                confirm_label,
                ButtonVariant::Primary,
                vec2(92.0, 34.0),
            )
            .clicked()
                || (enter && valid)
            {
                result = PromptResult::Submit;
                *close = true;
            }
            if button(ui, cancel_label, ButtonVariant::Secondary, vec2(88.0, 34.0)).clicked() {
                result = PromptResult::Cancel;
                *close = true;
            }
        });
    });
    if closed && result == PromptResult::None {
        result = PromptResult::Cancel;
    }
    result
}
