//! Color palette tokens for Rustmius (light workspace, dark titlebar/overlays, semantic, terminal).

use egui::Color32;

// ------------------------------------------------------------ title bar ---
pub const TOPBAR_LEFT: Color32 = Color32::from_rgb(0x24, 0x2A, 0x38);
pub const TOPBAR_MID: Color32 = Color32::from_rgb(0x2E, 0x37, 0x43);
pub const TOPBAR_RIGHT: Color32 = Color32::from_rgb(0x2A, 0x30, 0x3E);
pub const TOPBAR_TAB_ACTIVE: Color32 = Color32::from_rgb(0x3E, 0x43, 0x4F);
pub const TOPBAR_TAB_INACTIVE: Color32 = Color32::from_rgb(0x2F, 0x33, 0x3E);
pub const TOPBAR_TAB_HOVER: Color32 = Color32::from_rgb(0x37, 0x3C, 0x48);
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

// ------------------------------------------------------------ workspace ---
pub const BG_BASE: Color32 = Color32::from_rgb(0xE6, 0xE8, 0xEA);
pub const MODAL_BG: Color32 = Color32::from_rgb(0xE8, 0xED, 0xEF);
pub const MODAL_SURFACE_ELEVATED: Color32 = Color32::from_rgb(0xF4, 0xF7, 0xF8);
pub const POPOVER_BG: Color32 = Color32::from_rgb(0xF3, 0xF5, 0xF6);

/// Translucent black overlays (premultiplied).
pub const fn shade(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(0, 0, 0, alpha)
}

/// Translucent white overlays (premultiplied).
pub const fn light(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

pub const SEPARATOR: Color32 = shade(16);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0x1B, 0x21, 0x29);
pub const TEXT_SIDEBAR: Color32 = Color32::from_rgb(0x24, 0x29, 0x2E);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x66, 0x72, 0x7A);
pub const TEXT_PLACEHOLDER: Color32 = Color32::from_rgb(0x7D, 0x87, 0x8A);
pub const TEXT_DISABLED: Color32 = Color32::from_rgb(0x7C, 0x87, 0x89);
pub const ICON_DARK: Color32 = Color32::from_rgb(0x1D, 0x25, 0x2F);
#[allow(dead_code)]
pub const ICON_MUTED: Color32 = Color32::from_rgb(0x98, 0xA0, 0xA6);

// ------------------------------------------------------------- semantic ---
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x24, 0x96, 0xEE);
pub const ACCENT_BLUE_TOP: Color32 = Color32::from_rgb(0x2A, 0x9C, 0xF1);
pub const ACCENT_BLUE_BOTTOM: Color32 = Color32::from_rgb(0x1E, 0x8A, 0xE5);
pub const FOCUS_RING: Color32 = Color32::from_rgb(0x3D, 0x8F, 0xE0);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(0x00, 0xC4, 0x8C);
pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(0xF2, 0x99, 0x4A);

pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
#[allow(dead_code)]
pub const DANGER_HOVER: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
pub const DANGER_BG: Color32 = Color32::from_rgb(0xFC, 0xE8, 0xE8);
pub const DANGER_BORDER: Color32 = Color32::from_rgb(0xF5, 0xA3, 0xA3);
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);
pub const DANGER_TEXT_MUTED: Color32 = Color32::from_rgb(0x7F, 0x1D, 0x1D);

// --------------------------------------------------------------- badges ---
pub const KEY_BADGE_BG: Color32 = Color32::from_rgb(0x0D, 0x47, 0x7A);
pub const HOST_BADGE_BG: Color32 = Color32::from_rgb(0x0E, 0x4A, 0x72);
#[allow(dead_code)]
pub const LOCAL_BADGE_BG: Color32 = Color32::from_rgb(0x16, 0x4E, 0x7A);
pub const BETA_BADGE_BG: Color32 = Color32::from_rgb(0xF9, 0x73, 0x16);

// ------------------------------------------------------------- terminal ---
pub const TERM_BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1F);
pub const TERM_FG: Color32 = Color32::from_rgb(0xE6, 0xEA, 0xF2);
