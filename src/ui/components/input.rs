//! Reusable text and secret input primitives.

use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Color32, CornerRadius, CursorIcon, Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

pub struct TextField<'a> {
    id: &'a str,
    text: &'a mut String,
    hint: &'a str,
    leading_icon: Option<&'static str>,
    secret: Option<&'a mut bool>,
    allow_secret_toggle: bool,
    height: f32,
    width: Option<f32>,
    corner_radius: u8,
    invalid: bool,
    auto_focus: bool,
    dark: bool,
}

impl<'a> TextField<'a> {
    pub fn new(id: &'a str, text: &'a mut String) -> Self {
        Self {
            id,
            text,
            hint: "",
            leading_icon: None,
            secret: None,
            allow_secret_toggle: true,
            height: 34.0,
            width: None,
            corner_radius: 7,
            invalid: false,
            auto_focus: false,
            dark: false,
        }
    }

    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    pub fn leading_icon(mut self, icon: &'static str) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    pub fn secret(mut self, show: &'a mut bool, allow_toggle: bool) -> Self {
        self.secret = Some(show);
        self.allow_secret_toggle = allow_toggle;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn corner_radius(mut self, r: u8) -> Self {
        self.corner_radius = r;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = dark;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let w = self.width.unwrap_or_else(|| ui.available_width());
        let (rect, box_resp) = ui.allocate_exact_size(vec2(w, self.height), Sense::click());

        let bg = if self.dark {
            theme::DARK_INPUT_BG
        } else {
            theme::input_bg()
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(self.corner_radius), bg);

        let icon_color = if self.dark {
            theme::TOPBAR_MUTED
        } else {
            theme::text_muted()
        };
        let text_left = if let Some(glyph) = self.leading_icon {
            icons::paint(
                ui.painter(),
                pos2(rect.left() + 14.0, rect.center().y),
                glyph,
                14.0,
                icon_color,
                IconStyle::Regular,
            );
            rect.left() + 28.0
        } else {
            rect.left() + 10.0
        };

        let has_eye = self.secret.is_some() && self.allow_secret_toggle;
        let is_password = self.secret.as_ref().is_some_and(|s| !**s);
        let right_pad = if has_eye { 32.0 } else { 10.0 };

        let font = theme::regular(13.0);
        let row_h = ui.fonts_mut(|f| f.row_height(&font));
        let edit_w = (rect.right() - right_pad - text_left).max(1.0);
        let edit_rect = Rect::from_center_size(
            pos2(text_left + edit_w * 0.5, rect.center().y),
            vec2(edit_w, row_h),
        );

        let text_color = if self.dark {
            theme::TOPBAR_TEXT
        } else {
            theme::text_primary()
        };
        let hint_color = if self.dark {
            Color32::from_rgb(0x8E, 0x94, 0xA6)
        } else {
            theme::text_placeholder()
        };

        let resp = ui.place(
            edit_rect,
            TextEdit::singleline(self.text)
                .id_salt(self.id)
                .password(is_password)
                .frame(egui::Frame::NONE)
                .margin(Margin::ZERO)
                .font(font.clone())
                .text_color(text_color)
                .desired_width(edit_w)
                .hint_text(RichText::new(self.hint).color(hint_color).font(font)),
        );

        if box_resp.clicked() {
            resp.request_focus();
        }
        if self.auto_focus {
            // Focus once each time the field appears. The first pass of a dialog only measures it
            // and drops the focus, so keep asking until it is really there.
            let state_id = resp.id.with("tf_initial_focus");
            let pass = ui.ctx().cumulative_pass_nr();
            let seen = ui.data(|d| d.get_temp::<(u64, bool)>(state_id));
            let done = seen.is_some_and(|(last, done)| done && pass <= last + 1);
            // Read before asking: only focus that survived a pass counts.
            let focused = done || resp.has_focus();
            if !focused {
                resp.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(state_id, (pass, focused)));
        }

        if let Some(show) = self.secret
            && self.allow_secret_toggle
        {
            let eye_r = Rect::from_center_size(
                pos2(rect.right() - 17.0, rect.center().y),
                vec2(24.0, 24.0),
            );
            let eye_resp = ui
                .interact(eye_r, ui.scope_id().with((self.id, "eye")), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if eye_resp.hovered() {
                let hbg = if self.dark {
                    theme::DARK_SURFACE_HOVER
                } else {
                    theme::shade(12)
                };
                ui.painter()
                    .rect_filled(eye_r, CornerRadius::same(theme::RADIUS_SM), hbg);
            }
            let eye_glyph = if *show {
                regular::EYE_SLASH
            } else {
                regular::EYE
            };
            icons::paint(
                ui.painter(),
                eye_r.center(),
                eye_glyph,
                14.5,
                icon_color,
                IconStyle::Regular,
            );
            if eye_resp.clicked() {
                *show = !*show;
            }
        }

        let stroke = if self.invalid {
            Stroke::new(1.2, theme::danger())
        } else if resp.has_focus() {
            Stroke::new(1.2, theme::focus_ring())
        } else if self.dark {
            Stroke::new(1.0, theme::DARK_INPUT_BORDER)
        } else {
            Stroke::new(1.0, theme::shade(22))
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(self.corner_radius),
            stroke,
            StrokeKind::Inside,
        );

        resp
    }
}

/// Borderless single-line text input centered vertically inside `rect`.
#[allow(dead_code)]
pub fn single_line_raw_input(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    hint: &str,
    id: &str,
) -> Response {
    let font = theme::regular(13.0);
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let centered_rect = Rect::from_min_size(
        pos2(rect.min.x, (rect.center().y - row_h * 0.5).max(rect.min.y)),
        vec2(rect.width(), row_h.min(rect.height())),
    );
    ui.put(
        centered_rect,
        TextEdit::singleline(text)
            .id_salt(id)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(font.clone())
            .text_color(theme::text_primary())
            .desired_width(rect.width())
            .hint_text(
                RichText::new(hint)
                    .color(theme::text_placeholder())
                    .font(font),
            ),
    )
}
