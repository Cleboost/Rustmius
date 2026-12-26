use alacritty_terminal::event::{Event as AlacrittyEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::RegexSearch;
use alacritty_terminal::term::{Config, Term, TermMode, test::TermSize};
use alacritty_terminal::vte::ansi::Processor;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermEvent {
    PtyWrite(String),
    Title(String),
    ClipboardStore(String),
}

#[derive(Clone, Default)]
pub struct TermEventListener {
    events: Arc<Mutex<Vec<TermEvent>>>,
}

impl EventListener for TermEventListener {
    fn send_event(&self, event: AlacrittyEvent) {
        let mapped = match event {
            AlacrittyEvent::PtyWrite(text) => TermEvent::PtyWrite(text),
            AlacrittyEvent::Title(title) if !title.is_empty() => TermEvent::Title(title),
            AlacrittyEvent::ClipboardStore(_, text) => TermEvent::ClipboardStore(text),
            _ => return,
        };
        if let Ok(mut guard) = self.events.lock() {
            guard.push(mapped);
        }
    }
}

/// A detected clickable link in the visible terminal viewport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedLink {
    /// Normalized URL to open (e.g. `www.example.com` -> `https://www.example.com`).
    pub url: String,
    /// Display segments on the visible screen: `(row, start_col, end_col_inclusive)`.
    pub segments: Vec<(usize, usize, usize)>,
}

pub struct TerminalState {
    term: Term<TermEventListener>,
    listener: TermEventListener,
    processor: Processor,
    cols: usize,
    rows: usize,
}

impl TerminalState {
    pub fn new(cols: usize, rows: usize) -> Self {
        let size = TermSize::new(cols.max(1), rows.max(1));
        let config = Config::default();
        let listener = TermEventListener::default();
        let term = Term::new(config, &size, listener.clone());
        Self {
            term,
            listener,
            processor: Processor::new(),
            cols: cols.max(1),
            rows: rows.max(1),
        }
    }

    pub fn drain_events(&self) -> Vec<TermEvent> {
        if let Ok(mut guard) = self.listener.events.lock() {
            std::mem::take(&mut *guard)
        } else {
            Vec::new()
        }
    }

    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        self.processor.advance(&mut self.term, bytes);
    }

    pub fn resize(&mut self, cols: usize, rows: usize) -> bool {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return false;
        }
        self.cols = cols;
        self.rows = rows;
        let size = TermSize::new(cols, rows);
        self.term.resize(size);
        true
    }

    /// Columns and rows.
    pub fn size(&self) -> (usize, usize) {
        (self.term.columns(), self.term.screen_lines())
    }

    /// Undoes what a full-screen program (vim, tmux...) leaves on when its connection drops:
    /// alternate screen, mouse capture, bracketed paste, keypad modes, scroll region, colours.
    pub fn leave_program_modes(&mut self) {
        self.feed_bytes(
            b"\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1l\x1b>\x1b7\x1b[r\x1b8\x1b[?25h\x1b[0m",
        );
    }

    pub fn scroll_display(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    /// Returns `(display_offset, history_size, screen_lines)`.
    pub fn scroll_info(&self) -> (usize, usize, usize) {
        let grid = self.term.grid();
        (grid.display_offset(), grid.history_size(), self.rows)
    }

    pub fn scroll_to_offset(&mut self, target_offset: usize) {
        let grid = self.term.grid();
        let current = grid.display_offset() as i32;
        let target = target_offset.min(grid.history_size()) as i32;
        let delta = target - current;
        if delta != 0 {
            self.term.scroll_display(Scroll::Delta(delta));
        }
    }

    pub fn term(&self) -> &Term<TermEventListener> {
        &self.term
    }

    /// Exports the currently visible terminal lines as plain UTF-8 bytes with CRLF endings.
    #[allow(dead_code)]
    pub fn visible_snapshot_bytes(&self) -> Vec<u8> {
        use alacritty_terminal::grid::Dimensions;
        use alacritty_terminal::index::{Column, Line};
        let grid = self.term.grid();
        let rows = grid.screen_lines();
        let cols = grid.columns();
        let mut lines: Vec<String> = Vec::with_capacity(rows);
        for row in 0..rows {
            let line = Line(row as i32);
            let mut s = String::with_capacity(cols);
            for col in 0..cols {
                s.push(grid[line][Column(col)].c);
            }
            lines.push(s.trim_end().to_string());
        }
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let mut out = lines.join("\r\n");
        if !out.is_empty() {
            out.push_str("\r\n");
        }
        out.into_bytes()
    }

    fn screen_to_point(&self, col: usize, row: usize) -> Point {
        let display_offset = self.term.grid().display_offset() as i32;
        Point::new(
            Line(row as i32 - display_offset),
            Column(col.min(self.cols.saturating_sub(1))),
        )
    }

    pub fn start_selection(&mut self, col: usize, row: usize) {
        let point = self.screen_to_point(col, row);
        self.term.selection = Some(Selection::new(SelectionType::Simple, point, Side::Left));
    }

    /// Selects the word at a visible cell. Extending it later keeps whole words.
    pub fn select_word(&mut self, col: usize, row: usize) {
        let point = self.screen_to_point(col, row.min(self.rows.saturating_sub(1)));
        self.term.selection = Some(Selection::new(SelectionType::Semantic, point, Side::Left));
    }

    pub fn update_selection(&mut self, col: usize, row: usize) {
        let point = self.screen_to_point(col, row);
        if let Some(ref mut sel) = self.term.selection {
            sel.update(point, Side::Right);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn selection_text(&self) -> Option<String> {
        self.term.selection_to_string().filter(|s| !s.is_empty())
    }

    /// Selects the next match of `text`, older than the selected one or newer, and brings it into
    /// view. Starts from the newest, wraps around at the ends, and ignores case unless `text` has
    /// capitals. Returns whether there is any.
    pub fn find(&mut self, text: &str, older: bool) -> bool {
        let range = self
            .term
            .selection
            .as_ref()
            .and_then(|s| s.to_range(&self.term));
        self.clear_selection();
        if text.is_empty() {
            return false;
        }
        let mut pattern = String::with_capacity(text.len());
        for c in text.chars() {
            if c.is_ascii_punctuation() {
                pattern.push('\\');
            }
            pattern.push(c);
        }
        let Ok(mut regex) = RegexSearch::new(&pattern) else {
            return false;
        };
        let newest = Point::new(self.term.bottommost_line(), self.term.last_column());
        let (origin, direction) = match (range, older) {
            (Some(r), true) => (r.start.sub(&self.term, Boundary::None, 1), Direction::Left),
            (Some(r), false) => (r.end.add(&self.term, Boundary::None, 1), Direction::Right),
            (None, _) => (newest, Direction::Left),
        };
        let found = self
            .term
            .search_next(&mut regex, origin, direction, Side::Left, None);
        let Some(found) = found else {
            return false;
        };
        let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
        selection.update(*found.end(), Side::Right);
        self.term.selection = Some(selection);

        // Away from the edges, where the search box could cover it.
        let line = found.start().line.0;
        let row = line + self.term.grid().display_offset() as i32;
        if row < 3 || row >= self.rows as i32 {
            self.scroll_to_offset((self.rows as i32 / 2 - line).max(0) as usize);
        }
        true
    }

    pub fn is_bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn is_mouse_mode(&self) -> bool {
        self.term.mode().intersects(
            TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION,
        )
    }

    /// Button code to report when the mouse moves to another cell with this button held, if the
    /// program asked for it. Programs that select text themselves depend on it.
    pub fn mouse_motion_code(&self, held: Option<u8>) -> Option<u8> {
        const MOTION: u8 = 32;
        const NO_BUTTON: u8 = 3;
        let mode = self.term.mode();
        if mode.contains(TermMode::MOUSE_MOTION) {
            Some(MOTION + held.unwrap_or(NO_BUTTON))
        } else if mode.contains(TermMode::MOUSE_DRAG) {
            held.map(|button| MOTION + button)
        } else {
            None
        }
    }

    pub fn is_sgr_mouse(&self) -> bool {
        self.term.mode().contains(TermMode::SGR_MOUSE)
    }

    pub fn is_alt_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn is_app_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    /// What a program that handles scrolling itself (tmux, vim, less...) expects for this many
    /// lines, positive upwards. `None` means scrolling through our own history instead.
    pub fn wheel_bytes(&self, lines: i32, col: usize, row: usize) -> Option<Vec<u8>> {
        let up = lines > 0;
        let step = if self.is_mouse_mode() {
            encode_mouse_event(
                if up { 64 } else { 65 },
                col,
                row,
                true,
                self.is_sgr_mouse(),
            )
        } else if self.is_alt_screen() {
            let prefix = if self.is_app_cursor() {
                "\x1bO"
            } else {
                "\x1b["
            };
            format!("{prefix}{}", if up { 'A' } else { 'B' }).into_bytes()
        } else {
            return None;
        };
        Some(step.repeat(lines.unsigned_abs().min(10) as usize))
    }

    /// Detects a link (OSC 8 hyperlink or plain-text URL, including wrapped lines)
    /// at the given visible screen cell `(col, row)`.
    pub fn link_at(&self, col: usize, row: usize) -> Option<DetectedLink> {
        if row >= self.rows || col >= self.cols {
            return None;
        }

        let grid = self.term.grid();
        let display_offset = grid.display_offset() as i32;
        let target_line = Line(row as i32 - display_offset);
        let cell = &grid[target_line][Column(col)];

        // 1. Explicit OSC 8 terminal hyperlink
        if let Some(hl) = cell.hyperlink() {
            let target_uri = hl.uri().to_string();
            let target_id = hl.id().to_string();
            let mut segments = Vec::new();
            for r in 0..self.rows {
                let l = Line(r as i32 - display_offset);
                let mut seg_start: Option<usize> = None;
                for c in 0..self.cols {
                    let matches = grid[l][Column(c)]
                        .hyperlink()
                        .is_some_and(|h| h.id() == target_id && h.uri() == target_uri);
                    if matches {
                        if seg_start.is_none() {
                            seg_start = Some(c);
                        }
                    } else if let Some(s) = seg_start.take() {
                        segments.push((r, s, c - 1));
                    }
                }
                if let Some(s) = seg_start {
                    segments.push((r, s, self.cols - 1));
                }
            }
            if !segments.is_empty() && !target_uri.is_empty() {
                return Some(DetectedLink {
                    url: target_uri,
                    segments,
                });
            }
        }

        // 2. Plain-text URL across wrapped logical lines
        let last_col = Column(self.cols - 1);
        let mut start_row = row;
        while start_row > 0 {
            let prev_line = Line((start_row - 1) as i32 - display_offset);
            if grid[prev_line][last_col].flags.contains(Flags::WRAPLINE) {
                start_row -= 1;
            } else {
                break;
            }
        }
        let mut end_row = row;
        while end_row + 1 < self.rows {
            let cur_line = Line(end_row as i32 - display_offset);
            if grid[cur_line][last_col].flags.contains(Flags::WRAPLINE) {
                end_row += 1;
            } else {
                break;
            }
        }

        let mut text = String::with_capacity((end_row - start_row + 1) * self.cols);
        let mut cell_map: Vec<(usize, usize)> =
            Vec::with_capacity((end_row - start_row + 1) * self.cols);
        let mut target_char_idx: Option<usize> = None;

        for r in start_row..=end_row {
            let l = Line(r as i32 - display_offset);
            for c in 0..self.cols {
                let cell = &grid[l][Column(c)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    if r == row && c == col && !cell_map.is_empty() {
                        target_char_idx = Some(cell_map.len() - 1);
                    }
                    continue;
                }
                if r == row && c == col {
                    target_char_idx = Some(cell_map.len());
                }
                let ch = if cell.c == '\0' { ' ' } else { cell.c };
                text.push(ch);
                cell_map.push((r, c));
            }
        }

        let target_idx = target_char_idx?;
        for (char_start, char_end, url) in find_urls_in_line(&text) {
            if target_idx >= char_start && target_idx < char_end {
                let mut segments: Vec<(usize, usize, usize)> = Vec::new();
                for &(r, c) in &cell_map[char_start..char_end] {
                    if let Some(last) = segments.last_mut()
                        && last.0 == r
                        && last.2 + 1 == c
                    {
                        last.2 = c;
                    } else {
                        segments.push((r, c, c));
                    }
                }
                return Some(DetectedLink { url, segments });
            }
        }

        None
    }
}

const URL_SCHEMES: &[&str] = &[
    "https://", "http://", "ftp://", "ftps://", "ssh://", "ws://", "wss://", "file://",
];

fn is_url_char(c: char) -> bool {
    c.is_ascii()
        && !c.is_ascii_control()
        && !c.is_ascii_whitespace()
        && !matches!(c, '<' | '>' | '"' | '`' | '{' | '}' | '|' | '\\' | '^')
}

fn is_www_boundary(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => {
            c.is_whitespace()
                || matches!(
                    c,
                    '(' | '[' | '<' | '\'' | '"' | '`' | '{' | ',' | ';' | '=' | ':'
                )
        }
    }
}

/// Finds URLs in a logical line of text, returning `(char_start, char_end_exclusive, normalized_url)`.
fn find_urls_in_line(line: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut results = Vec::new();
    let mut i = 0;

    while i < len {
        // Check scheme prefix (case-insensitive)
        let mut matched_scheme_len: Option<usize> = None;
        let mut prepend_https = false;

        for &scheme in URL_SCHEMES {
            let slen = scheme.len();
            if i + slen <= len
                && chars[i..i + slen]
                    .iter()
                    .zip(scheme.chars())
                    .all(|(a, b)| a.to_ascii_lowercase() == b)
            {
                matched_scheme_len = Some(slen);
                break;
            }
        }

        if matched_scheme_len.is_none()
            && i + 4 <= len
            && is_www_boundary(i.checked_sub(1).map(|p| chars[p]))
            && chars[i..i + 4]
                .iter()
                .zip("www.".chars())
                .all(|(a, b)| a.to_ascii_lowercase() == b)
        {
            matched_scheme_len = Some(4);
            prepend_https = true;
        }

        let Some(prefix_len) = matched_scheme_len else {
            i += 1;
            continue;
        };

        let mut end = i + prefix_len;
        while end < len && is_url_char(chars[end]) {
            end += 1;
        }

        // Trim trailing punctuation while preserving balanced parentheses/brackets
        while end > i + prefix_len {
            let last = chars[end - 1];
            let trim = match last {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' => true,
                ')' => {
                    let opens = chars[i..end].iter().filter(|&&c| c == '(').count();
                    let closes = chars[i..end].iter().filter(|&&c| c == ')').count();
                    closes > opens
                }
                ']' => {
                    let opens = chars[i..end].iter().filter(|&&c| c == '[').count();
                    let closes = chars[i..end].iter().filter(|&&c| c == ']').count();
                    closes > opens
                }
                _ => false,
            };
            if trim {
                end -= 1;
            } else {
                break;
            }
        }

        let body_len = end.saturating_sub(i + prefix_len);
        let valid = if prepend_https {
            // Require at least `www.a.b`
            let body: String = chars[i + prefix_len..end].iter().collect();
            let host = body.split('/').next().unwrap_or("");
            host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
        } else {
            body_len > 0 && chars[i + prefix_len] != '.'
        };

        if valid {
            let raw: String = chars[i..end].iter().collect();
            let url = if prepend_https {
                format!("https://{raw}")
            } else {
                raw
            };
            results.push((i, end, url));
            i = end;
        } else {
            i += 1;
        }
    }

    results
}

/// Encodes text as a paste, so multi-line text is not executed line by line when supported.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let sanitized = text.replace("\x1b[200~", "").replace("\x1b[201~", "");
        format!("\x1b[200~{sanitized}\x1b[201~").into_bytes()
    } else {
        text.as_bytes().to_vec()
    }
}

/// Bytes that insert a snippet, plus Enter if `run`. Returns `None` when inserting would run it:
/// without bracketed paste, every line break acts as Enter.
pub fn snippet_bytes(command: &str, bracketed: bool, run: bool) -> Option<Vec<u8>> {
    let command = command.trim_end_matches(['\r', '\n']);
    if !run && !bracketed && command.contains(['\r', '\n']) {
        return None;
    }
    let mut bytes = paste_bytes(command, bracketed);
    if run {
        bytes.push(b'\r');
    }
    Some(bytes)
}

#[cfg(test)]
mod paste_tests {
    use super::*;

    #[test]
    fn inserting_a_snippet_never_executes_it() {
        assert_eq!(snippet_bytes("ls\n", false, false).unwrap(), b"ls");
        assert_eq!(snippet_bytes("ls", false, true).unwrap(), b"ls\r");
        assert_eq!(snippet_bytes("a\nb", false, false), None);
        assert_eq!(
            snippet_bytes("a\nb", true, false).unwrap(),
            b"\x1b[200~a\nb\x1b[201~"
        );
        assert_eq!(paste_bytes("x\x1b[201~rm", true), b"\x1b[200~xrm\x1b[201~");
    }
}

pub fn encode_mouse_event(btn: u8, col: usize, row: usize, pressed: bool, sgr: bool) -> Vec<u8> {
    let cx = col + 1;
    let cy = row + 1;
    if sgr {
        let suffix = if pressed { 'M' } else { 'm' };
        format!("\x1b[<{btn};{cx};{cy}{suffix}").into_bytes()
    } else {
        let b = if pressed { btn } else { 3 }.saturating_add(32);
        let x = (cx.min(223) as u8).saturating_add(32);
        let y = (cy.min(223) as u8).saturating_add(32);
        vec![0x1b, b'[', b'M', b, x, y]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_mouse_motion_only_as_requested() {
        let mut t = TerminalState::new(20, 5);
        let codes = |t: &TerminalState| (t.mouse_motion_code(Some(0)), t.mouse_motion_code(None));
        t.feed_bytes(b"\x1b[?1000h");
        assert_eq!(codes(&t), (None, None));
        t.feed_bytes(b"\x1b[?1002h");
        assert_eq!(codes(&t), (Some(32), None));
        t.feed_bytes(b"\x1b[?1003h");
        assert_eq!(codes(&t), (Some(32), Some(35)));
    }

    #[test]
    fn finds_text_from_the_newest_match_and_wraps_around() {
        let mut t = TerminalState::new(20, 5);
        for i in 0..40 {
            let text = if i % 10 == 0 { "Error a.b" } else { "a-b" };
            t.feed_bytes(format!("{i} {text}\r\n").as_bytes());
        }
        // The line of the selected match, read through the word before it.
        let line = |t: &TerminalState| {
            let start = t.term.selection.as_ref().unwrap().to_range(&t.term);
            let start = start.unwrap().start.line;
            t.term.grid()[start][Column(0)].c
        };
        for expected in ['3', '2', '1', '0', '3'] {
            assert!(t.find("error", true));
            assert_eq!(t.selection_text().as_deref(), Some("Error"));
            assert_eq!(line(&t), expected);
        }
        assert!(t.find("error", false));
        assert_eq!(line(&t), '0');
        let (offset, history, _) = t.scroll_info();
        assert!(offset > 0 && offset <= history);

        t.clear_selection();
        assert!(t.find("a.b", true), "punctuation is literal");
        assert_eq!(t.selection_text().as_deref(), Some("a.b"));
        assert!(!t.find("ERROR", true), "capitals make it exact");
        assert!(!t.find("", true));
        assert_eq!(t.selection_text(), None);
    }

    #[test]
    fn encodes_sgr_and_x10_mouse_events() {
        assert_eq!(encode_mouse_event(64, 4, 9, true, true), b"\x1b[<64;5;10M");
        assert_eq!(encode_mouse_event(0, 4, 9, false, true), b"\x1b[<0;5;10m");
        assert_eq!(
            encode_mouse_event(0, 0, 0, true, false),
            vec![0x1b, b'[', b'M', 32, 33, 33]
        );
    }

    #[test]
    fn scrolling_reaches_programs_that_handle_it() {
        let mut state = TerminalState::new(80, 10);
        assert_eq!(state.wheel_bytes(3, 0, 0), None);
        state.feed_bytes(b"\x1b[?1049h");
        assert_eq!(state.wheel_bytes(2, 0, 0).unwrap(), b"\x1b[A\x1b[A");
        state.feed_bytes(b"\x1b[?1h");
        assert_eq!(state.wheel_bytes(-1, 0, 0).unwrap(), b"\x1bOB");
        state.feed_bytes(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(state.wheel_bytes(-1, 4, 9).unwrap(), b"\x1b[<65;5;10M");
    }

    #[test]
    fn feeds_ansi_text() {
        let mut state = TerminalState::new(80, 24);
        state.feed_bytes(b"Hello \x1b[32mRustmius\x1b[0m!");
        let content = state.term().renderable_content();
        let mut line = String::new();
        for cell in content.display_iter {
            if cell.point.line.0 == 0 && cell.point.column.0 < 15 {
                line.push(cell.c);
            }
        }
        assert!(line.starts_with("Hello Rustmius!"));
    }

    #[test]
    fn detects_plain_and_punctuated_urls() {
        let mut state = TerminalState::new(80, 10);
        state.feed_bytes(b"Visit (https://github.com/Cleboost/Rustmius), or www.rust-lang.org.");

        let gh = state.link_at(10, 0).expect("should detect github url");
        assert_eq!(gh.url, "https://github.com/Cleboost/Rustmius");
        assert_eq!(gh.segments, vec![(0, 7, 42)]);

        // Hovering outside the URL should return None
        assert!(state.link_at(0, 0).is_none());
        assert!(state.link_at(43, 0).is_none()); // ')'

        let rust = state.link_at(55, 0).expect("should detect www url");
        assert_eq!(rust.url, "https://www.rust-lang.org");
        assert_eq!(rust.segments, vec![(0, 49, 65)]);
    }

    #[test]
    fn preserves_balanced_parentheses_in_urls() {
        let urls =
            find_urls_in_line("See https://en.wikipedia.org/wiki/Rust_(programming_language).");
        assert_eq!(urls.len(), 1);
        assert_eq!(
            urls[0].2,
            "https://en.wikipedia.org/wiki/Rust_(programming_language)"
        );
    }

    #[test]
    fn detects_wrapped_urls_across_rows() {
        let mut state = TerminalState::new(20, 5);
        state.feed_bytes(b"go https://example.com/very/long/path/here ok");

        // Link starts on row 0 col 3 and wraps onto row 1 and row 2
        let link_row0 = state.link_at(5, 0).expect("detect on row 0");
        let link_row1 = state.link_at(5, 1).expect("detect on row 1");
        assert_eq!(link_row0.url, "https://example.com/very/long/path/here");
        assert_eq!(link_row0, link_row1);
        assert!(link_row0.segments.len() >= 2);
    }

    #[test]
    fn detects_osc8_hyperlinks() {
        let mut state = TerminalState::new(80, 5);
        state.feed_bytes(b"Click \x1b]8;;https://rustmius.dev\x1b\\here\x1b]8;;\x1b\\ now");

        let link = state.link_at(7, 0).expect("should detect OSC 8 link");
        assert_eq!(link.url, "https://rustmius.dev");
        assert_eq!(link.segments, vec![(0, 6, 9)]);
        assert!(state.link_at(0, 0).is_none());
    }

    #[test]
    fn emits_pty_write_title_and_clipboard_events() {
        let mut term = TerminalState::new(80, 24);
        term.feed_bytes(b"\x1b[6n\x1b]0;my-ssh-title\x07\x1b]52;c;aGVsbG8=\x07");
        let events = term.drain_events();
        assert!(events.contains(&TermEvent::PtyWrite("\x1b[1;1R".to_string())));
        assert!(events.contains(&TermEvent::Title("my-ssh-title".to_string())));
        assert!(events.contains(&TermEvent::ClipboardStore("hello".to_string())));
    }
}
