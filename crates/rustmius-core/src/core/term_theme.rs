//! Terminal colour schemes, independent of any user interface toolkit.
//!
//! Palettes other than the default come from <https://github.com/mbadolato/iTerm2-Color-Schemes>.

/// Colours are `0xRRGGBB`.
#[derive(Debug, PartialEq, Eq)]
pub struct TermTheme {
    /// Stored in the settings file: never rename.
    pub id: &'static str,
    pub name: &'static str,
    pub background: u32,
    pub foreground: u32,
    pub cursor: u32,
    pub selection: u32,
    /// ANSI colours 0-7 followed by their bright variants.
    pub ansi: [u32; 16],
}

pub const DEFAULT_ID: &str = "rustmius";

/// Falls back to the default theme when `id` is unknown, e.g. written by a newer version.
pub fn by_id(id: &str) -> &'static TermTheme {
    TERM_THEMES
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&TERM_THEMES[0])
}

pub static TERM_THEMES: [TermTheme; 24] = [
    TermTheme {
        id: "rustmius",
        name: "Rustmius",
        background: 0x14171F,
        foreground: 0xE6EAF2,
        cursor: 0x00C48C,
        selection: 0x1A4A72,
        ansi: [
            0x14171F, 0xEF4444, 0x00C48C, 0xF59E0B, 0x3B82F6, 0xA855F7, 0x06B6D4, 0xE6EAF2,
            0x64748B, 0xF87171, 0x34D399, 0xFBBF24, 0x60A5FA, 0xC084FC, 0x22D3EE, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "dracula",
        name: "Dracula",
        background: 0x282A36,
        foreground: 0xF8F8F2,
        cursor: 0xF8F8F2,
        selection: 0x44475A,
        ansi: [
            0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2,
            0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "tokyo-night",
        name: "Tokyo Night",
        background: 0x1A1B26,
        foreground: 0xC0CAF5,
        cursor: 0xC0CAF5,
        selection: 0x283457,
        ansi: [
            0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6,
            0x414868, 0xFF899D, 0x9FE044, 0xFABA4A, 0x8DB0FF, 0xC7A9FF, 0xA4DAFF, 0xC0CAF5,
        ],
    },
    TermTheme {
        id: "tokyo-night-storm",
        name: "Tokyo Night Storm",
        background: 0x24283B,
        foreground: 0xC0CAF5,
        cursor: 0xC0CAF5,
        selection: 0x364A82,
        ansi: [
            0x1D202F, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6,
            0x4E5575, 0xFF899D, 0x9FE044, 0xFABA4A, 0x8DB0FF, 0xC7A9FF, 0xA4DAFF, 0xC0CAF5,
        ],
    },
    TermTheme {
        id: "tokyo-night-moon",
        name: "Tokyo Night Moon",
        background: 0x222436,
        foreground: 0xC8D3F5,
        cursor: 0xC8D3F5,
        selection: 0x2D3F76,
        ansi: [
            0x1B1D2B, 0xFF757F, 0xC3E88D, 0xFFC777, 0x82AAFF, 0xC099FF, 0x86E1FC, 0x828BB8,
            0x444A73, 0xFF8D94, 0xC7FB6D, 0xFFD8AB, 0x9AB8FF, 0xCAABFF, 0xB2EBFF, 0xC8D3F5,
        ],
    },
    TermTheme {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        background: 0x1E1E2E,
        foreground: 0xCDD6F4,
        cursor: 0xF5E0DC,
        selection: 0xF5E0DC,
        ansi: [
            0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE,
            0x585B70, 0xF7AEC2, 0xC2ECBF, 0xFCD682, 0xAECCFC, 0xF398DA, 0xB1EAE1, 0xA6ADC8,
        ],
    },
    TermTheme {
        id: "one-dark",
        name: "One Dark",
        background: 0x21252B,
        foreground: 0xABB2BF,
        cursor: 0x528BFF,
        selection: 0x323844,
        ansi: [
            0x21252B, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF,
            0x767676, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF,
        ],
    },
    TermTheme {
        id: "nord",
        name: "Nord",
        background: 0x2E3440,
        foreground: 0xD8DEE9,
        cursor: 0xECEFF4,
        selection: 0xECEFF4,
        ansi: [
            0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0,
            0x596377, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x8FBCBB, 0xECEFF4,
        ],
    },
    TermTheme {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        background: 0x282828,
        foreground: 0xEBDBB2,
        cursor: 0xEBDBB2,
        selection: 0x665C54,
        ansi: [
            0x282828, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984,
            0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2,
        ],
    },
    TermTheme {
        id: "monokai-pro",
        name: "Monokai Pro",
        background: 0x2D2A2E,
        foreground: 0xFCFCFA,
        cursor: 0xC1C0C0,
        selection: 0x5B595C,
        ansi: [
            0x2D2A2E, 0xFF6188, 0xA9DC76, 0xFFD866, 0xFC9867, 0xAB9DF2, 0x78DCE8, 0xFCFCFA,
            0x727072, 0xFF6188, 0xA9DC76, 0xFFD866, 0xFC9867, 0xAB9DF2, 0x78DCE8, 0xFCFCFA,
        ],
    },
    TermTheme {
        id: "rose-pine",
        name: "Rosé Pine",
        background: 0x191724,
        foreground: 0xE0DEF4,
        cursor: 0xE0DEF4,
        selection: 0x403D52,
        ansi: [
            0x26233A, 0xEB6F92, 0x31748F, 0xF6C177, 0x9CCFD8, 0xC4A7E7, 0xEBBCBA, 0xE0DEF4,
            0x6E6A86, 0xEB6F92, 0x31748F, 0xF6C177, 0x9CCFD8, 0xC4A7E7, 0xEBBCBA, 0xE0DEF4,
        ],
    },
    TermTheme {
        id: "kanagawa",
        name: "Kanagawa",
        background: 0x1F1F28,
        foreground: 0xDCD7BA,
        cursor: 0xDCD7BA,
        selection: 0xDCD7BA,
        ansi: [
            0x090618, 0xC34043, 0x76946A, 0xC0A36E, 0x7E9CD8, 0x957FB8, 0x6A9589, 0xC8C093,
            0x727169, 0xE82424, 0x98BB6C, 0xE6C384, 0x7FB4CA, 0x938AA9, 0x7AA89F, 0xDCD7BA,
        ],
    },
    TermTheme {
        id: "everforest",
        name: "Everforest",
        background: 0x1E2326,
        foreground: 0xD3C6AA,
        cursor: 0xE69875,
        selection: 0x4C3743,
        ansi: [
            0x7A8478, 0xE67E80, 0xA7C080, 0xDBBC7F, 0x7FBBB3, 0xD699B6, 0x83C092, 0xF2EFDF,
            0xA6B0A0, 0xF85552, 0x8DA101, 0xDFA000, 0x3A94C5, 0xDF69BA, 0x35A77C, 0xFFFBEF,
        ],
    },
    TermTheme {
        id: "night-owl",
        name: "Night Owl",
        background: 0x011627,
        foreground: 0xD6DEEB,
        cursor: 0x7E57C2,
        selection: 0x5F7E97,
        ansi: [
            0x011627, 0xEF5350, 0x22DA6E, 0xADDB67, 0x82AAFF, 0xC792EA, 0x21C7A8, 0xFFFFFF,
            0x575656, 0xEF5350, 0x22DA6E, 0xFFEB95, 0x82AAFF, 0xC792EA, 0x7FDBCA, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "ayu-dark",
        name: "Ayu Dark",
        background: 0x0B0E14,
        foreground: 0xBFBDB6,
        cursor: 0xE6B450,
        selection: 0x409FFF,
        ansi: [
            0x11151C, 0xEA6C73, 0x7FD962, 0xF9AF4F, 0x53BDFA, 0xCDA1FA, 0x90E1C6, 0xC7C7C7,
            0x686868, 0xF07178, 0xAAD94C, 0xFFB454, 0x59C2FF, 0xD2A6FF, 0x95E6CB, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "synthwave",
        name: "Synthwave",
        background: 0x000000,
        foreground: 0xDAD9C7,
        cursor: 0x19CDE6,
        selection: 0x19CDE6,
        ansi: [
            0x000000, 0xF6188F, 0x1EBB2B, 0xFDF834, 0x2186EC, 0xF85A21, 0x12C3E2, 0xFFFFFF,
            0x7F7094, 0xF841A0, 0x25C141, 0xFDF454, 0x2F9DED, 0xF97137, 0x19CDE6, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "github-dark",
        name: "GitHub Dark",
        background: 0x101216,
        foreground: 0x8B949E,
        cursor: 0xC9D1D9,
        selection: 0x3B5070,
        ansi: [
            0x000000, 0xF78166, 0x56D364, 0xE3B341, 0x6CA4F8, 0xDB61A2, 0x2B7489, 0xFFFFFF,
            0x4D4D4D, 0xF78166, 0x56D364, 0xE3B341, 0x6CA4F8, 0xDB61A2, 0x2B7489, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "solarized-dark",
        name: "Solarized Dark",
        background: 0x002B36,
        foreground: 0x839496,
        cursor: 0x839496,
        selection: 0x073642,
        ansi: [
            0x073642, 0xDC322F, 0x859900, 0xB58900, 0x268BD2, 0xD33682, 0x2AA198, 0xEEE8D5,
            0x335E69, 0xCB4B16, 0x586E75, 0x657B83, 0x839496, 0x6C71C4, 0x93A1A1, 0xFDF6E3,
        ],
    },
    TermTheme {
        id: "solarized-light",
        name: "Solarized Light",
        background: 0xFDF6E3,
        foreground: 0x657B83,
        cursor: 0x657B83,
        selection: 0xEEE8D5,
        ansi: [
            0x073642, 0xDC322F, 0x859900, 0xB58900, 0x268BD2, 0xD33682, 0x2AA198, 0xBBB5A2,
            0x002B36, 0xCB4B16, 0x586E75, 0x657B83, 0x839496, 0x6C71C4, 0x93A1A1, 0xFDF6E3,
        ],
    },
    TermTheme {
        id: "github-light",
        name: "GitHub Light",
        background: 0xFFFFFF,
        foreground: 0x1F2328,
        cursor: 0x0969DA,
        selection: 0x1F2328,
        ansi: [
            0x1F2328, 0xCF222E, 0x116329, 0x4D2D00, 0x0969DA, 0x8250DF, 0x1B7C83, 0x59636E,
            0x393F46, 0xA40E26, 0x1A7F37, 0x633C01, 0x218BFF, 0xA475F9, 0x3192AA, 0x818B98,
        ],
    },
    TermTheme {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        background: 0xEFF1F5,
        foreground: 0x4C4F69,
        cursor: 0xDC8A78,
        selection: 0xDC8A78,
        ansi: [
            0xBCC0CC, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0x5C5F77,
            0xACB0BE, 0xE7103F, 0x46B02F, 0xE49931, 0x3878F6, 0xEF95D7, 0x19A1A8, 0x6C6F85,
        ],
    },
    TermTheme {
        id: "tokyo-night-day",
        name: "Tokyo Night Day",
        background: 0xE1E2E7,
        foreground: 0x3760BF,
        cursor: 0x3760BF,
        selection: 0x99A7DF,
        ansi: [
            0xE9E9ED, 0xF52A65, 0x587539, 0x8C6C3E, 0x2E7DE9, 0x9854F1, 0x007197, 0x6172B0,
            0xA1A6C5, 0xFF4774, 0x5C8524, 0xA27629, 0x358AFF, 0xA463FF, 0x007EA8, 0x3760BF,
        ],
    },
    TermTheme {
        id: "one-light",
        name: "One Light",
        background: 0xFAFAFA,
        foreground: 0x383A42,
        cursor: 0x526FFF,
        selection: 0xD0DFFC,
        ansi: [
            0x000000, 0xDE3E35, 0x3F953A, 0xD2B67C, 0x2F5AF3, 0x950095, 0x0184BC, 0xBBBBBB,
            0x000000, 0xDE3E35, 0x3F953A, 0xD2B67C, 0x2F5AF3, 0xA00095, 0x0184BC, 0xFFFFFF,
        ],
    },
    TermTheme {
        id: "gruvbox-light",
        name: "Gruvbox Light",
        background: 0xFBF1C7,
        foreground: 0x3C3836,
        cursor: 0x3C3836,
        selection: 0x3C3836,
        ansi: [
            0xFBF1C7, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0x7C6F64,
            0x928374, 0x9D0006, 0x79740E, 0xB57614, 0x076678, 0x8F3F71, 0x427B58, 0x3C3836,
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_unknown_ids_fall_back() {
        for (i, theme) in TERM_THEMES.iter().enumerate() {
            assert_eq!(by_id(theme.id), theme);
            assert!(TERM_THEMES[i + 1..].iter().all(|t| t.id != theme.id));
        }
        assert_eq!(by_id("from-the-future").id, DEFAULT_ID);
    }
}
