#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod i18n;
mod ui;

use rustmius_core::storage;

rust_i18n::i18n!("locales", fallback = "en");

use app::RustmiusApp;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../packages/rustmius.png");
    eframe::icon_data::from_png_bytes(bytes).ok()
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // If another Rustmius instance is already running, forward any deep-link URI to it.
    for arg in std::env::args().skip(1) {
        if core::multiplayer::parse_join_uri(&arg).is_some() && core::ipc::try_forward_uri(&arg) {
            return Ok(());
        }
    }

    let make_options = |renderer| {
        let mut viewport = egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([480.0, 240.0])
            .with_decorations(cfg!(target_os = "macos"))
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_title("Rustmius")
            .with_app_id("org.rustmius.Rustmius");
        if let Some(icon) = load_app_icon() {
            viewport = viewport.with_icon(icon);
        }
        eframe::NativeOptions {
            renderer,
            viewport,
            ..Default::default()
        }
    };

    #[cfg(target_os = "macos")]
    let renderer = eframe::Renderer::Wgpu;
    #[cfg(not(target_os = "macos"))]
    let renderer = eframe::Renderer::Glow;

    eframe::run_native(
        "Rustmius",
        make_options(renderer),
        Box::new(|cc| {
            Ok(Box::new(
                RustmiusApp::new(cc).map_err(|e| format!("{e:#}"))?,
            ))
        }),
    )
}
