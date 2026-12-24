//! Font loading and typography helpers (Inter + Tabler Icons + monospace fallbacks).

use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static FONT_DEFS: OnceLock<Mutex<FontDefinitions>> = OnceLock::new();
static CJK_REQUESTED: AtomicBool = AtomicBool::new(false);
static FONTS_GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn fonts_generation() -> u64 {
    FONTS_GENERATION.load(Ordering::Relaxed)
}

const MAX_LIGHTWEIGHT_FALLBACK_BYTES: u64 = 4 * 1024 * 1024;

const INTER_REGULAR: &str = "inter-regular";
const INTER_MEDIUM: &str = "inter-medium";
const INTER_SEMIBOLD: &str = "inter-semibold";
pub const TI_REGULAR: &str = "ti-regular";
pub const TI_FILLED: &str = "ti-filled";

static INTER_MEDIUM_FAMILY: std::sync::LazyLock<FontFamily> =
    std::sync::LazyLock::new(|| FontFamily::Name(INTER_MEDIUM.into()));
static INTER_SEMIBOLD_FAMILY: std::sync::LazyLock<FontFamily> =
    std::sync::LazyLock::new(|| FontFamily::Name(INTER_SEMIBOLD.into()));

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, INTER_MEDIUM_FAMILY.clone())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, INTER_SEMIBOLD_FAMILY.clone())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.to_owned(), data.into());
    };
    add(
        INTER_REGULAR,
        FontData::from_static(include_bytes!("../../../assets/fonts/Inter-Regular.ttf")),
    );
    add(
        INTER_MEDIUM,
        FontData::from_static(include_bytes!("../../../assets/fonts/Inter-Medium.ttf")),
    );
    add(
        INTER_SEMIBOLD,
        FontData::from_static(include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    );
    add(
        TI_REGULAR,
        FontData::from_static(include_bytes!("../../../assets/fonts/tabler-icons.ttf")),
    );
    add(
        TI_FILLED,
        FontData::from_static(include_bytes!(
            "../../../assets/fonts/tabler-icons-filled.ttf"
        )),
    );

    // Drop unused default proportional font (`Ubuntu-Light`) from all families
    // (including Monospace) since Inter is used everywhere for proportional text.
    fonts.font_data.remove("Ubuntu-Light");
    for family_fonts in fonts.families.values_mut() {
        family_fonts.retain(|name| name != "Ubuntu-Light");
    }
    let defaults: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let family = |primary: &str| {
        let mut v = vec![primary.to_owned(), TI_REGULAR.to_owned()];
        v.extend(defaults.iter().cloned());
        v
    };

    fonts
        .families
        .insert(FontFamily::Proportional, family(INTER_REGULAR));
    fonts
        .families
        .insert(FontFamily::Name(INTER_MEDIUM.into()), family(INTER_MEDIUM));
    fonts.families.insert(
        FontFamily::Name(INTER_SEMIBOLD.into()),
        family(INTER_SEMIBOLD),
    );
    for ti in [TI_REGULAR, TI_FILLED] {
        fonts.families.insert(
            FontFamily::Name(ti.into()),
            vec![
                ti.to_owned(),
                TI_REGULAR.to_owned(),
                INTER_REGULAR.to_owned(),
            ],
        );
    }

    let mut mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    // Reuse `default_fonts`'s built-in NotoEmoji-Regular and emoji-icon-font
    // instead of embedding a duplicate 1.9 MB copy of NotoEmoji-Regular.ttf.
    for fallback in ["NotoEmoji-Regular", "emoji-icon-font"] {
        if fonts.font_data.contains_key(fallback) && !mono.iter().any(|f| f == fallback) {
            mono.push(fallback.to_owned());
        }
    }
    fonts.families.insert(FontFamily::Monospace, mono);

    let store = FONT_DEFS.get_or_init(|| Mutex::new(fonts.clone()));
    if let Ok(mut guard) = store.lock() {
        *guard = fonts.clone();
    }
    ctx.set_fonts(fonts);

    // Load lightweight symbol/mono system fallbacks off the UI thread so startup
    // never blocks on `fc-match` subprocesses or disk reads.
    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("font-fallbacks".to_string())
        .spawn(move || {
            let paths = discover_system_fonts(&["DejaVu Sans Mono", "Noto Sans Symbols 2"]);
            let mut loaded = Vec::new();
            for (idx, path) in paths.into_iter().enumerate() {
                if std::fs::metadata(&path)
                    .map(|m| m.len() <= MAX_LIGHTWEIGHT_FALLBACK_BYTES)
                    .unwrap_or(false)
                    && let Ok(bytes) = std::fs::read(&path)
                {
                    loaded.push((format!("system-mono-fallback-{idx}"), bytes));
                }
            }
            if !loaded.is_empty() {
                append_mono_fallbacks(&ctx_bg, loaded);
            }
        })
        .ok();
}

/// Lazily loads a single system CJK monospace fallback font the first time a
/// terminal renders a CJK/Hangul/Kana/Fullwidth character, avoiding ~64 MB of
/// eager CJK `.ttc` font allocations at startup when no CJK text is displayed.
pub fn ensure_cjk_fonts_loaded(ctx: &egui::Context) {
    if CJK_REQUESTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("font-cjk-fallback".to_string())
        .spawn(move || {
            // Load at most ONE CJK font (prefer mono, fall back to proportional only if absent).
            let path = match_system_font("Noto Sans Mono CJK JP")
                .or_else(|| match_system_font("Noto Sans CJK JP"));
            if let Some(path) = path
                && let Ok(bytes) = std::fs::read(&path)
            {
                append_mono_fallbacks(&ctx_bg, vec![("system-mono-cjk".to_string(), bytes)]);
            }
        })
        .ok();
}

fn append_mono_fallbacks(ctx: &egui::Context, fonts_to_add: Vec<(String, Vec<u8>)>) {
    let Some(store) = FONT_DEFS.get() else {
        return;
    };
    let updated = {
        let Ok(mut guard) = store.lock() else {
            return;
        };
        for (name, bytes) in fonts_to_add {
            guard
                .font_data
                .insert(name.clone(), FontData::from_owned(bytes).into());
            let mono = guard.families.entry(FontFamily::Monospace).or_default();
            if !mono.iter().any(|f| f == &name) {
                mono.push(name);
            }
        }
        guard.clone()
    };
    ctx.set_fonts(updated);
    FONTS_GENERATION.fetch_add(1, Ordering::Relaxed);
    ctx.request_repaint();
}

fn match_system_font(pattern: &str) -> Option<PathBuf> {
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{file}\n", pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_file().then_some(path)
}

fn discover_system_fonts(patterns: &[&str]) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for pattern in patterns {
        if let Some(path) = match_system_font(pattern)
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }
    paths
}
