//! Terminal contents as styled runs, and the bytes sent by special keys.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use rustmius_core::core::term_theme::{TERM_THEMES, TermTheme};
use rustmius_core::core::terminal::TerminalState;

/// A terminal colour scheme. Colours are ARGB.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ThemeItem {
    pub id: String,
    pub name: String,
    pub background: u32,
    pub foreground: u32,
    pub cursor: u32,
    pub selection: u32,
    /// The 16 ANSI colours.
    pub ansi: Vec<u32>,
}

/// Every terminal theme, starting with the default.
#[uniffi::export]
pub fn terminal_themes() -> Vec<ThemeItem> {
    let themes = TERM_THEMES.iter();
    themes
        .map(|t| ThemeItem {
            id: t.id.into(),
            name: t.name.into(),
            background: opaque(t.background),
            foreground: opaque(t.foreground),
            cursor: opaque(t.cursor),
            selection: opaque(t.selection),
            ansi: t.ansi.iter().copied().map(opaque).collect(),
        })
        .collect()
}

fn opaque(rgb: u32) -> u32 {
    0xFF00_0000 | rgb
}

/// Consecutive cells sharing one style. Colours are ARGB.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Run {
    pub row: u32,
    pub col: u32,
    /// Cells covered, which differs from the text length when wide characters are present.
    pub cells: u32,
    pub text: String,
    pub fg: u32,
    pub bg: u32,
    pub bold: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Screen {
    pub cols: u32,
    pub rows: u32,
    pub runs: Vec<Run>,
    pub cursor_row: u32,
    pub cursor_col: u32,
    pub cursor_visible: bool,
    /// Lines scrolled back from the bottom.
    pub scrolled: u32,
}

fn argb(color: Color, default: u32, theme: &TermTheme) -> u32 {
    match color {
        Color::Spec(c) => u32::from_be_bytes([0xFF, c.r, c.g, c.b]),
        Color::Indexed(i @ 0..=15) => opaque(theme.ansi[usize::from(i)]),
        Color::Indexed(i @ 16..=231) => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            let i = i - 16;
            u32::from_be_bytes([0xFF, level(i / 36), level(i / 6 % 6), level(i % 6)])
        }
        Color::Indexed(i) => {
            let v = 8 + 10 * (i - 232);
            u32::from_be_bytes([0xFF, v, v, v])
        }
        Color::Named(NamedColor::Foreground | NamedColor::BrightForeground) => {
            opaque(theme.foreground)
        }
        Color::Named(NamedColor::Background) => opaque(theme.background),
        Color::Named(name) => theme
            .ansi
            .get(name as usize)
            .map_or(default, |c| opaque(*c)),
    }
}

pub fn capture(terminal: &TerminalState, theme: &TermTheme) -> Screen {
    let (foreground, background) = (opaque(theme.foreground), opaque(theme.background));
    let term = terminal.term();
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines());
    let offset = grid.display_offset();
    let selection = term.selection.as_ref().and_then(|s| s.to_range(term));
    let mut runs: Vec<Run> = Vec::new();
    for row in 0..rows {
        let line_index = Line(row as i32 - offset as i32);
        let line = &grid[line_index];
        let row_start = runs.len();
        for col in 0..cols {
            let cell = &line[Column(col)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                if let Some(run) = runs[row_start..].last_mut() {
                    run.cells += 1;
                }
                continue;
            }
            let (mut fg, mut bg) = (
                argb(cell.fg, foreground, theme),
                argb(cell.bg, background, theme),
            );
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if selection.is_some_and(|s| s.contains(Point::new(line_index, Column(col)))) {
                bg = opaque(theme.selection);
            }
            let hidden = cell.flags.contains(Flags::HIDDEN);
            let bold = cell.flags.contains(Flags::BOLD);
            let underline = cell.flags.intersects(Flags::ALL_UNDERLINES);
            let wide = cell.flags.contains(Flags::WIDE_CHAR);
            let same = runs[row_start..].last().is_some_and(|r| {
                (r.fg, r.bg, r.bold, r.underline) == (fg, bg, bold, underline)
                    && !wide
                    && r.text.is_ascii() == cell.c.is_ascii()
            });
            if !same {
                runs.push(Run {
                    row: row as u32,
                    col: col as u32,
                    cells: 0,
                    text: String::new(),
                    fg,
                    bg,
                    bold,
                    underline,
                });
            }
            if let Some(run) = runs.last_mut() {
                run.text
                    .push(if hidden || cell.c < ' ' { ' ' } else { cell.c });
                run.text.extend(cell.zerowidth().into_iter().flatten());
                run.cells += 1;
            }
        }
        // Blank tails are the common case and need no drawing.
        if runs.len() > row_start
            && runs
                .last()
                .is_some_and(|r| r.bg == background && !r.underline && r.text.trim().is_empty())
        {
            runs.pop();
        }
    }
    let cursor = grid.cursor.point;
    let cursor_row = cursor.line.0 + offset as i32;
    Screen {
        cols: cols as u32,
        rows: rows as u32,
        runs,
        cursor_row: cursor_row.max(0) as u32,
        cursor_col: cursor.column.0 as u32,
        cursor_visible: term.mode().contains(TermMode::SHOW_CURSOR)
            && (0..rows as i32).contains(&cursor_row),
        scrolled: offset as u32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Key {
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
}

pub fn key_bytes(key: Key, app_cursor: bool) -> Vec<u8> {
    let cursor = |c: char| {
        let prefix = if app_cursor { "\x1bO" } else { "\x1b[" };
        format!("{prefix}{c}").into_bytes()
    };
    match key {
        Key::Enter => b"\r".to_vec(),
        Key::Backspace => b"\x7f".to_vec(),
        Key::Tab => b"\t".to_vec(),
        Key::Escape => b"\x1b".to_vec(),
        Key::Up => cursor('A'),
        Key::Down => cursor('B'),
        Key::Right => cursor('C'),
        Key::Left => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::PageUp => b"\x1b[5~".to_vec(),
        Key::PageDown => b"\x1b[6~".to_vec(),
        Key::Delete => b"\x1b[3~".to_vec(),
    }
}

/// Encodes typed text, applying the on-screen Ctrl and Alt keys to its first character.
pub fn text_bytes(text: &str, ctrl: bool, alt: bool) -> Vec<u8> {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if alt {
        out.push(0x1b);
    }
    let control = match first.to_ascii_uppercase() {
        ' ' => Some(0),
        c @ '@'..='_' => Some(c as u8 & 0x1f),
        '?' => Some(0x7f),
        _ => None,
    };
    match control {
        Some(byte) if ctrl => out.push(byte),
        _ => out.extend_from_slice(first.to_string().as_bytes()),
    }
    // Soft keyboards send line breaks as text.
    out.extend_from_slice(chars.as_str().as_bytes());
    out.iter_mut().for_each(|b| {
        if *b == b'\n' {
            *b = b'\r';
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &TermTheme = &TERM_THEMES[0];

    fn screen(cols: usize, rows: usize, bytes: &str) -> Screen {
        let mut terminal = TerminalState::new(cols, rows);
        terminal.feed_bytes(bytes.as_bytes());
        capture(&terminal, THEME)
    }

    #[test]
    fn groups_cells_by_style() {
        let s = screen(10, 2, "ab\x1b[1;31mcd\x1b[0m");
        assert_eq!(s.runs.len(), 2);
        assert_eq!((s.runs[0].text.as_str(), s.runs[0].bold), ("ab", false));
        assert_eq!((s.runs[1].text.as_str(), s.runs[1].col), ("cd", 2));
        assert_eq!(s.runs[1].fg, opaque(THEME.ansi[1]));
        assert_eq!((s.cursor_row, s.cursor_col, s.cursor_visible), (0, 4, true));
    }

    #[test]
    fn wide_characters_cover_two_cells() {
        let s = screen(10, 1, "日x");
        assert_eq!((s.runs[0].text.as_str(), s.runs[0].cells), ("日", 2));
        assert_eq!((s.runs[1].text.trim_end(), s.runs[1].col), ("x", 2));
    }

    #[test]
    fn colours_cover_the_whole_palette() {
        assert_eq!(argb(Color::Indexed(196), 0, THEME), 0xFFFF0000);
        assert_eq!(argb(Color::Indexed(255), 0, THEME), 0xFFEEEEEE);
        for i in 0..=255 {
            assert_eq!(argb(Color::Indexed(i), 0, THEME) >> 24, 0xFF);
        }
    }

    #[test]
    fn encodes_keys_and_modifiers() {
        assert_eq!(key_bytes(Key::Up, false), b"\x1b[A");
        assert_eq!(key_bytes(Key::Up, true), b"\x1bOA");
        assert_eq!(text_bytes("c", true, false), [3]);
        assert_eq!(text_bytes("x", false, true), b"\x1bx");
        assert_eq!(text_bytes("ñ\n", true, false), "ñ\r".as_bytes());
        assert!(text_bytes("", true, true).is_empty());
    }

    #[test]
    fn selected_words_are_highlighted_and_can_be_copied() {
        let mut terminal = TerminalState::new(20, 2);
        terminal.feed_bytes(b"one two three");
        terminal.select_word(5, 0);
        assert_eq!(terminal.selection_text().as_deref(), Some("two"));
        let selected: Vec<_> = capture(&terminal, THEME)
            .runs
            .into_iter()
            .filter(|r| r.bg == opaque(THEME.selection))
            .collect();
        assert_eq!((selected.len(), selected[0].text.as_str()), (1, "two"));
        // Extending in either direction keeps the word it started on.
        terminal.update_selection(9, 0);
        assert_eq!(terminal.selection_text().as_deref(), Some("two three"));
        terminal.update_selection(1, 0);
        assert_eq!(terminal.selection_text().as_deref(), Some("one two"));
    }

    #[test]
    fn colours_come_from_the_chosen_theme() {
        let mut terminal = TerminalState::new(10, 1);
        terminal.feed_bytes(b"\x1b[31mred");
        let dracula = rustmius_core::core::term_theme::by_id("dracula");
        assert_eq!(capture(&terminal, dracula).runs[0].fg, 0xFFFF5555);
        assert_eq!(capture(&terminal, dracula).runs[0].bg, 0xFF282A36);
        assert!(terminal_themes().iter().any(|t| t.id == "dracula"));
    }
}
