//! Color palette tokens for Rustmius (themed workspace, dark titlebar/overlays, semantic, terminal).

use egui::Color32;
use std::sync::atomic::{AtomicBool, Ordering};

// ------------------------------------------------------------ title bar ---
pub const TOPBAR_LEFT: Color32 = Color32::from_rgb(0x1B, 0x1F, 0x2E);
pub const TOPBAR_MID: Color32 = Color32::from_rgb(0x20, 0x25, 0x36);
pub const TOPBAR_RIGHT: Color32 = Color32::from_rgb(0x1D, 0x21, 0x31);
pub const TOPBAR_TAB_ACTIVE: Color32 = Color32::from_rgb(0x38, 0x3E, 0x54);
pub const TOPBAR_TAB_INACTIVE: Color32 = Color32::from_rgb(0x25, 0x2A, 0x3B);
pub const TOPBAR_TAB_HOVER: Color32 = Color32::from_rgb(0x2F, 0x35, 0x49);
pub const TOPBAR_TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xF0);
pub const TOPBAR_MUTED: Color32 = Color32::from_rgb(0x96, 0x9A, 0xA5);
pub const TOPBAR_ICON: Color32 = Color32::from_rgb(0x9A, 0xA0, 0xAC);
pub const WINDOW_CLOSE_HOVER: Color32 = Color32::from_rgb(0xE8, 0x11, 0x23);

// -------------------------------------------------- dark overlay / popover ---
pub const DARK_SURFACE: Color32 = Color32::from_rgb(0x23, 0x26, 0x31);
pub const DARK_SURFACE_ELEVATED: Color32 = Color32::from_rgb(0x2E, 0x32, 0x3F);
pub const DARK_SURFACE_HOVER: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x4E);
pub const DARK_BORDER: Color32 = Color32::from_rgb(0x36, 0x3A, 0x48);
pub const DARK_BORDER_STRONG: Color32 = Color32::from_rgb(0x45, 0x4A, 0x5C);
pub const DARK_DIVIDER: Color32 = Color32::from_rgb(0x32, 0x36, 0x43);
pub const DARK_INPUT_BG: Color32 = Color32::from_rgb(0x16, 0x19, 0x22);
pub const DARK_INPUT_BORDER: Color32 = Color32::from_rgb(0x3E, 0x43, 0x52);
pub const DARK_MUTED: Color32 = Color32::from_rgb(0x7B, 0x80, 0x92);
pub const DARK_DANGER_BG: Color32 = Color32::from_rgb(0x45, 0x1A, 0x1F);
pub const DARK_DANGER_BORDER: Color32 = Color32::from_rgb(0x99, 0x1B, 0x1B);
pub const DARK_DANGER_FG: Color32 = Color32::from_rgb(0xFC, 0xA5, 0xA5);
pub const DARK_SUCCESS: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
#[allow(dead_code)]
pub const DARK_SUCCESS_HOVER: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
pub const DARK_RW_BG: Color32 = Color32::from_rgb(0x78, 0x35, 0x0F);
pub const DARK_RW_FG: Color32 = Color32::from_rgb(0xFC, 0xD3, 0x4D);
pub const DARK_RO_BG: Color32 = Color32::from_rgb(0x14, 0x53, 0x2D);
pub const DARK_RO_FG: Color32 = Color32::from_rgb(0x86, 0xEF, 0xAC);

// ------------------------------------------------- light / dark workspace ---
static DARK_MODE: AtomicBool = AtomicBool::new(false);

pub(super) fn set_dark(dark: bool) {
    DARK_MODE.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK_MODE.load(Ordering::Relaxed)
}

/// Opaque colour from `0xRRGGBB`.
pub const fn hex(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Tokens that follow the app theme: `name: light, dark;`
macro_rules! themed {
    ($($(#[$doc:meta])* $name:ident: $light:expr, $dark:expr;)*) => {
        $($(#[$doc])* pub fn $name() -> Color32 { hex(if is_dark() { $dark } else { $light }) })*
    };
}

themed! {
    bg_base: 0xF0F2F6, 0x161926;
    sidebar_bg: 0xE6E9F0, 0x121520;
    modal_bg: 0xF3F5F9, 0x1D2130;
    modal_surface_elevated: 0xFFFFFF, 0x262B3C;
    popover_bg: 0xFFFFFF, 0x272C3E;
    card: 0xFFFFFF, 0x212638;
    card_hover: 0xFFFFFF, 0x2A3046;
    input_bg: 0xFFFFFF, 0x0F121C;

    text_primary: 0x1B2129, 0xE8EAF0;
    text_sidebar: 0x24292E, 0xD3D7E0;
    text_muted: 0x56616A, 0xA0A7B5;
    text_placeholder: 0x66717A, 0x8E96A6;
    text_disabled: 0x7C8789, 0x737B8B;
    icon: 0x1D252F, 0xC9CEDA;

    /// Accent for text, icons and thin strokes. Fills under white text use [`ACCENT_BLUE`].
    accent: 0x0B62B5, 0x5AB0FA;
    focus_ring: 0x3D8FE0, 0x4AA3F5;
    /// Danger for text, icons and thin strokes. Fills under white text use [`DANGER`].
    danger: 0xBE2323, 0xF98080;

    danger_bg: 0xFCE8E8, 0x3A1E23;
    danger_border: 0xF5A3A3, 0x7F2F36;
    danger_text: 0xB91C1C, 0xFCA5A5;
    danger_text_muted: 0x7F1D1D, 0xE9B8B8;
}

/// Translucent overlay that stands out from the surface: black on light, white on dark.
pub fn shade(alpha: u8) -> Color32 {
    if is_dark() {
        Color32::from_white_alpha(alpha)
    } else {
        Color32::from_black_alpha(alpha)
    }
}

/// Translucent white that lifts a surface, much fainter on dark where white is loud.
pub fn light(alpha: u8) -> Color32 {
    Color32::from_white_alpha(if is_dark() { alpha / 8 } else { alpha })
}

pub fn separator() -> Color32 {
    shade(16)
}

// ------------------------------------------------------------- semantic ---
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x18, 0x75, 0xD0);
pub const ACCENT_BLUE_TOP: Color32 = Color32::from_rgb(0x1C, 0x7A, 0xD4);
pub const ACCENT_BLUE_BOTTOM: Color32 = Color32::from_rgb(0x14, 0x6A, 0xC0);
/// Accent for text and icons on surfaces that stay dark in both themes.
pub const DARK_ACCENT: Color32 = Color32::from_rgb(0x4A, 0xA3, 0xF5);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(0x00, 0xC4, 0x8C);
pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(0xF2, 0x99, 0x4A);

pub const DANGER: Color32 = Color32::from_rgb(0xD9, 0x2D, 0x2D);

// --------------------------------------------------------------- badges ---
pub const KEY_BADGE_BG: Color32 = Color32::from_rgb(0x0D, 0x47, 0x7A);
pub const HOST_BADGE_BG: Color32 = Color32::from_rgb(0x0E, 0x4A, 0x72);
#[allow(dead_code)]
pub const LOCAL_BADGE_BG: Color32 = Color32::from_rgb(0x16, 0x4E, 0x7A);
pub const BETA_BADGE_BG: Color32 = Color32::from_rgb(0xF9, 0x73, 0x16);

// ------------------------------------------------------------- terminal ---
pub const TERM_BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1F);
pub const TERM_FG: Color32 = Color32::from_rgb(0xE6, 0xEA, 0xF2);

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_in_both_themes() {
        for dark in [false, true] {
            set_dark(dark);
            let surfaces = [
                bg_base(),
                sidebar_bg(),
                card_hover(),
                modal_bg(),
                popover_bg(),
                card(),
                input_bg(),
            ];
            let texts = [
                text_primary(),
                text_sidebar(),
                text_muted(),
                accent(),
                danger(),
            ];
            for surface in surfaces {
                for text in texts {
                    let ratio = contrast(text, surface);
                    assert!(
                        ratio >= 4.5,
                        "dark={dark} {text:?} on {surface:?}: {ratio:.2}"
                    );
                }
            }
            assert!(contrast(text_placeholder(), input_bg()) >= 4.5);
            assert!(contrast(danger_text(), danger_bg()) >= 4.5);
            assert!(contrast(danger_text_muted(), danger_bg()) >= 4.5);
        }
        set_dark(false);
        for fill in [ACCENT_BLUE, ACCENT_BLUE_TOP, DANGER] {
            assert!(contrast(Color32::WHITE, fill) >= 4.3, "{fill:?}");
        }
    }
}
