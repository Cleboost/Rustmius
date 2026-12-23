//! Font loading and typography helpers (Inter + Tabler Icons + monospace fallbacks).

use egui::{FontData, FontDefinitions, FontFamily, FontId};

const INTER_REGULAR: &str = "inter-regular";
const INTER_MEDIUM: &str = "inter-medium";
const INTER_SEMIBOLD: &str = "inter-semibold";
pub const TI_REGULAR: &str = "ti-regular";
pub const TI_FILLED: &str = "ti-filled";

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(INTER_MEDIUM.into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(INTER_SEMIBOLD.into()))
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

    let defaults = fonts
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
    let noto_emoji_vec = "noto-emoji-vector";
    add(
        noto_emoji_vec,
        FontData::from_static(include_bytes!(
            "../../../assets/fonts/NotoEmoji-Regular.ttf"
        )),
    );
    mono.push(noto_emoji_vec.to_owned());
    for fallback in ["NotoEmoji-Regular", "emoji-icon-font"] {
        if fonts.font_data.contains_key(fallback) && !mono.iter().any(|f| f == fallback) {
            mono.push(fallback.to_owned());
        }
    }
    for (idx, path) in discover_system_mono_fallbacks().into_iter().enumerate() {
        if let Ok(bytes) = std::fs::read(&path) {
            let name = format!("system-mono-fallback-{idx}");
            fonts
                .font_data
                .insert(name.clone(), FontData::from_owned(bytes).into());
            mono.push(name);
        }
    }
    fonts.families.insert(FontFamily::Monospace, mono);

    ctx.set_fonts(fonts);
}

fn discover_system_mono_fallbacks() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let patterns = [
        "Noto Sans Mono CJK JP",
        "Noto Sans CJK JP",
        "DejaVu Sans Mono",
        "Noto Sans Symbols 2",
    ];
    for pattern in patterns {
        let Ok(output) = std::process::Command::new("fc-match")
            .args(["-f", "%{file}\n", pattern])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = std::path::PathBuf::from(trimmed);
        if path.is_file() && !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}
