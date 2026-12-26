//! Layout and corner-radius metrics for Rustmius.

/// macOS keeps its native traffic lights, drawn over our own title bar.
pub const NATIVE_CONTROLS: bool = cfg!(target_os = "macos");
/// Shorter on macOS so the tabs line up with the traffic lights.
pub const TITLEBAR_H: f32 = if NATIVE_CONTROLS { 40.0 } else { 48.0 };
/// Room for the traffic lights on the left.
pub const TITLEBAR_LEFT_INSET: f32 = if NATIVE_CONTROLS { 74.0 } else { 0.0 };
/// Room for our own window buttons on the right.
pub const TITLEBAR_RIGHT_INSET: f32 = if NATIVE_CONTROLS { 8.0 } else { 115.0 };
pub const SIDEBAR_W: f32 = 184.0;
pub const HEADER_H: f32 = 110.0;
#[allow(dead_code)]
pub const DRAWER_WIDTH: f32 = 324.0;

pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 10;
pub const RADIUS_MODAL: u8 = 12;
