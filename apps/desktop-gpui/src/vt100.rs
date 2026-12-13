//! Milestone 3 — Full Native 2D VT100 / xterm Terminal Emulator backed by Alacritty's `vte`
//! state machine (`vte = "0.14"`).
//!
//! Features:
//! - Full 2D character cell grid (`cols × rows`) with 2,000-line scrollback ring buffer
//! - Alternate screen buffer (`CSI ?1049h/l`, `?47h/l`, `?1047h/l`) for `vim`/`htop`/`less`
//! - Cursor movement (`CUP`, `CUU/CUD/CUF/CUB`, `CHA`, `VPA`, `DECSTBM` scroll margins, save/restore)
//! - Line/character edit ops (`ED`, `EL`, `IL`, `DL`, `ICH`, `DCH`, `ECH`, `SU`, `SD`, `RI`)
//! - 16-color, 256-color (`38;5;n`), and 24-bit TrueColor (`38;2;r;g;b`) mapped perceptually to
//!   `@reddb-io/design-system` semantic tones (zero hardcoded RGB colors in UI)
//! - Bold, italic, underline, dim, inverse attributes, OSC window title capture, cursor visibility
//! - Bounded `RwLock` screen cache so unrelated UI repaints are O(1).

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, RwLock};
use vte::{Params, Parser, Perform};

pub const DEFAULT_TERM_COLS: usize = 120;
pub const DEFAULT_TERM_ROWS: usize = 32;
pub const DEFAULT_SCROLLBACK_LIMIT: usize = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnsiTone {
    #[default]
    Normal,
    Bold,
    Muted,
    Success,
    Warning,
    Danger,
    Info,
    Accent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: AnsiTone,
    pub bg: Option<AnsiTone>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    ch: char,
    style: CellStyle,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: CellStyle::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub tone: AnsiTone,
    pub bg: Option<AnsiTone>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalLine {
    pub spans: Vec<StyledSpan>,
}

/// Complete rendered snapshot of a VT100/xterm terminal session (scrollback + active viewport).
#[derive(Clone, Debug, Default)]
pub struct TerminalScreen {
    pub lines: Vec<TerminalLine>,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub cursor_visible: bool,
    pub alt_screen: bool,
    pub title: Option<String>,
    pub plain_text: String,
}

/// Index the displayed screen, including scrollback, after decoding ANSI and redacting diagnostics.
pub fn matching_rows(text: &str, query: &str) -> Option<Vec<usize>> {
    if query.is_empty() {
        return None;
    }
    let needle = query.to_lowercase();
    Some(text.split('\n').enumerate().filter_map(|(i, line)| {
        line.to_lowercase().contains(&needle).then_some(i)
    }).collect())
}

#[test]
fn find_terminal_rows_preserves_offsets_and_matches_unicode() {
    let text = "OK\n\nΔ status\nok";
    assert_eq!(matching_rows(text, ""), None);
    assert_eq!(matching_rows(text, "ok"), Some(vec![0, 3]));
    assert_eq!(matching_rows(text, "δ"), Some(vec![2]));
    assert_eq!(matching_rows(text, "absent"), Some(vec![]));
}

struct GridBuffer {
    cols: usize,
    rows: usize,
    cells: Vec<Vec<Cell>>,
    scrollback: VecDeque<Vec<Cell>>,
    scrollback_limit: usize,
    cursor_row: usize,
    cursor_col: usize,
    saved_cursor: (usize, usize),
    scroll_top: usize,
    scroll_bottom: usize,
    pending_wrap: bool,
}

impl GridBuffer {
    fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            cells: vec![vec![Cell::default(); cols]; rows],
            scrollback: VecDeque::new(),
            scrollback_limit,
            cursor_row: 0,
            cursor_col: 0,
            saved_cursor: (0, 0),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
        }
    }

    fn blank_row(&self, style: CellStyle) -> Vec<Cell> {
        vec![Cell { ch: ' ', style }; self.cols]
    }

    fn scroll_up(&mut self, count: usize, record_scrollback: bool, style: CellStyle) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let region_len = bottom - top + 1;
        let n = count.min(region_len);
        for _ in 0..n {
            let removed = self.cells.remove(top);
            if record_scrollback && top == 0 && self.scrollback_limit > 0 {
                if self.scrollback.len() >= self.scrollback_limit {
                    self.scrollback.pop_front();
                }
                self.scrollback.push_back(removed);
            }
            self.cells.insert(bottom, self.blank_row(style));
        }
    }

    fn scroll_down(&mut self, count: usize, style: CellStyle) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        let region_len = bottom - top + 1;
        let n = count.min(region_len);
        for _ in 0..n {
            self.cells.remove(bottom);
            self.cells.insert(top, self.blank_row(style));
        }
    }

    fn line_feed(&mut self, record_scrollback: bool, style: CellStyle) {
        self.pending_wrap = false;
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up(1, record_scrollback, style);
        } else if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
        }
    }

    fn reverse_index(&mut self, style: CellStyle) {
        self.pending_wrap = false;
        if self.cursor_row == self.scroll_top {
            self.scroll_down(1, style);
        } else {
            self.cursor_row = self.cursor_row.saturating_sub(1);
        }
    }

    fn put_char(&mut self, ch: char, style: CellStyle, record_scrollback: bool) {
        if self.pending_wrap {
            self.cursor_col = 0;
            self.line_feed(record_scrollback, CellStyle::default());
        }
        let row = self.cursor_row.min(self.rows - 1);
        let col = self.cursor_col.min(self.cols - 1);
        self.cells[row][col] = Cell { ch, style };
        if self.cursor_col + 1 >= self.cols {
            self.pending_wrap = true;
        } else {
            self.cursor_col += 1;
        }
    }
}

struct TerminalEmulator {
    primary: GridBuffer,
    alternate: GridBuffer,
    using_alt: bool,
    style: CellStyle,
    cursor_visible: bool,
    title: Option<String>,
}

impl TerminalEmulator {
    fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        Self {
            primary: GridBuffer::new(cols, rows, scrollback_limit),
            alternate: GridBuffer::new(cols, rows, 0),
            using_alt: false,
            style: CellStyle::default(),
            cursor_visible: true,
            title: None,
        }
    }

    fn active(&mut self) -> &mut GridBuffer {
        if self.using_alt {
            &mut self.alternate
        } else {
            &mut self.primary
        }
    }

    fn enter_alt_screen(&mut self, clear: bool) {
        if !self.using_alt {
            self.primary.saved_cursor = (self.primary.cursor_row, self.primary.cursor_col);
            self.using_alt = true;
            if clear {
                let cols = self.alternate.cols;
                let rows = self.alternate.rows;
                self.alternate = GridBuffer::new(cols, rows, 0);
            }
        }
    }

    fn exit_alt_screen(&mut self) {
        if self.using_alt {
            self.using_alt = false;
            let (r, c) = self.primary.saved_cursor;
            self.primary.cursor_row = r.min(self.primary.rows - 1);
            self.primary.cursor_col = c.min(self.primary.cols - 1);
            self.primary.pending_wrap = false;
        }
    }

    fn into_screen(self, max_lines: usize) -> TerminalScreen {
        let using_alt = self.using_alt;
        let grid = if using_alt {
            self.alternate
        } else {
            self.primary
        };

        // Determine the last non-empty row in the active grid (keeping at least up to cursor_row)
        let mut last_active_row = grid.cursor_row;
        for (r, row) in grid.cells.iter().enumerate() {
            if row.iter().any(|c| c.ch != ' ' || c.style.bg.is_some() || c.style.inverse) {
                last_active_row = last_active_row.max(r);
            }
        }
        let active_count = if using_alt {
            grid.rows
        } else {
            (last_active_row + 1).min(grid.rows)
        };

        let total_raw = grid.scrollback.len() + active_count;
        let skip = total_raw.saturating_sub(max_lines.max(1));

        let mut lines = Vec::with_capacity(total_raw.saturating_sub(skip));
        let mut plain_lines = Vec::with_capacity(total_raw.saturating_sub(skip));

        let all_rows = grid
            .scrollback
            .iter()
            .chain(grid.cells.iter().take(active_count))
            .skip(skip);

        for row in all_rows {
            let (tline, plain) = cells_to_terminal_line(row);
            lines.push(tline);
            plain_lines.push(plain);
        }

        let abs_cursor_line = grid.scrollback.len() + grid.cursor_row;
        let cursor_line = abs_cursor_line.saturating_sub(skip);

        TerminalScreen {
            lines,
            cursor_line,
            cursor_col: grid.cursor_col,
            cursor_visible: self.cursor_visible,
            alt_screen: using_alt,
            title: self.title,
            plain_text: plain_lines.join("\n"),
        }
    }
}

fn cells_to_terminal_line(row: &[Cell]) -> (TerminalLine, String) {
    // Trim trailing unstyled spaces while preserving spaces that carry explicit background/inverse.
    let mut end = row.len();
    while end > 0 {
        let cell = row[end - 1];
        if cell.ch == ' ' && cell.style.bg.is_none() && !cell.style.inverse {
            end -= 1;
        } else {
            break;
        }
    }
    let slice = &row[..end];
    let mut spans: Vec<StyledSpan> = Vec::new();
    let mut plain = String::with_capacity(slice.len());

    for cell in slice {
        plain.push(cell.ch);
        let tone = if cell.style.bold && cell.style.fg == AnsiTone::Normal {
            AnsiTone::Bold
        } else {
            cell.style.fg
        };
        if let Some(last) = spans.last_mut()
            && last.tone == tone
            && last.bg == cell.style.bg
            && last.bold == cell.style.bold
            && last.italic == cell.style.italic
            && last.underline == cell.style.underline
            && last.inverse == cell.style.inverse
        {
            last.text.push(cell.ch);
        } else {
            spans.push(StyledSpan {
                text: cell.ch.to_string(),
                tone,
                bg: cell.style.bg,
                bold: cell.style.bold,
                italic: cell.style.italic,
                underline: cell.style.underline,
                inverse: cell.style.inverse,
            });
        }
    }

    (TerminalLine { spans }, plain)
}

impl Perform for TerminalEmulator {
    fn print(&mut self, c: char) {
        let style = self.style;
        let record_scrollback = !self.using_alt;
        self.active().put_char(c, style, record_scrollback);
    }

    fn execute(&mut self, byte: u8) {
        let record_scrollback = !self.using_alt;
        match byte {
            b'\r' => {
                let g = self.active();
                g.cursor_col = 0;
                g.pending_wrap = false;
            }
            b'\n' | 0x0b | 0x0c => {
                let g = self.active();
                g.line_feed(record_scrollback, CellStyle::default());
                g.cursor_col = 0;
            }
            0x08 => {
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_col = g.cursor_col.saturating_sub(1);
            }
            b'\t' => {
                let style = self.style;
                let g = self.active();
                let next_tab = (((g.cursor_col / 8) + 1) * 8).min(g.cols - 1);
                while g.cursor_col < next_tab {
                    g.put_char(' ', style, record_scrollback);
                }
            }
            _ => {}
        }
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {}
    fn put(&mut self, _byte: u8) {}
    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if params.len() >= 2
            && (params[0] == b"0" || params[0] == b"2")
            && let Ok(title) = std::str::from_utf8(params[1])
        {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                self.title = Some(trimmed.to_owned());
            }
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let is_private = intermediates.contains(&b'?');
        let flat: Vec<u16> = params
            .iter()
            .map(|sub| sub.first().copied().unwrap_or(0))
            .collect();
        let p0 = flat.first().copied().unwrap_or(0);
        let p1 = flat.get(1).copied().unwrap_or(0);

        if is_private {
            match action {
                'h' => {
                    for &mode in &flat {
                        match mode {
                            25 => self.cursor_visible = true,
                            47 | 1047 => self.enter_alt_screen(false),
                            1049 => self.enter_alt_screen(true),
                            _ => {}
                        }
                    }
                }
                'l' => {
                    for &mode in &flat {
                        match mode {
                            25 => self.cursor_visible = false,
                            47 | 1047 | 1049 => self.exit_alt_screen(),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        match action {
            'm' => apply_sgr_vte(params, &mut self.style),
            'A' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = g.cursor_row.saturating_sub(n);
            }
            'B' | 'e' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = (g.cursor_row + n).min(g.rows - 1);
            }
            'C' | 'a' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_col = (g.cursor_col + n).min(g.cols - 1);
            }
            'D' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_col = g.cursor_col.saturating_sub(n);
            }
            'E' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = (g.cursor_row + n).min(g.rows - 1);
                g.cursor_col = 0;
            }
            'F' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = g.cursor_row.saturating_sub(n);
                g.cursor_col = 0;
            }
            'G' | '`' => {
                let target = (p0 as usize).saturating_sub(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_col = target.min(g.cols - 1);
            }
            'd' => {
                let target = (p0 as usize).saturating_sub(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = target.min(g.rows - 1);
            }
            'H' | 'f' => {
                let row = (p0 as usize).saturating_sub(1);
                let col = (p1 as usize).saturating_sub(1);
                let g = self.active();
                g.pending_wrap = false;
                g.cursor_row = row.min(g.rows - 1);
                g.cursor_col = col.min(g.cols - 1);
            }
            'J' => {
                let g = self.active();
                let blank = Cell::default();
                match p0 {
                    0 => {
                        for c in g.cursor_col..g.cols {
                            g.cells[g.cursor_row][c] = blank;
                        }
                        for r in (g.cursor_row + 1)..g.rows {
                            g.cells[r].fill(blank);
                        }
                    }
                    1 => {
                        for r in 0..g.cursor_row {
                            g.cells[r].fill(blank);
                        }
                        for c in 0..=g.cursor_col.min(g.cols - 1) {
                            g.cells[g.cursor_row][c] = blank;
                        }
                    }
                    2 | 3 => {
                        for r in 0..g.rows {
                            g.cells[r].fill(blank);
                        }
                        if p0 == 3 {
                            g.scrollback.clear();
                        }
                        g.cursor_row = 0;
                        g.cursor_col = 0;
                        g.pending_wrap = false;
                    }
                    _ => {}
                }
            }
            'K' => {
                let g = self.active();
                let blank = Cell::default();
                let row = &mut g.cells[g.cursor_row];
                match p0 {
                    0 => {
                        for cell in row.iter_mut().skip(g.cursor_col) {
                            *cell = blank;
                        }
                    }
                    1 => {
                        let end = (g.cursor_col + 1).min(g.cols);
                        for cell in row.iter_mut().take(end) {
                            *cell = blank;
                        }
                    }
                    2 => row.fill(blank),
                    _ => {}
                }
            }
            'L' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                let old_top = g.scroll_top;
                g.scroll_top = g.cursor_row;
                g.scroll_down(n, CellStyle::default());
                g.scroll_top = old_top;
            }
            'M' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                let old_top = g.scroll_top;
                g.scroll_top = g.cursor_row;
                g.scroll_up(n, false, CellStyle::default());
                g.scroll_top = old_top;
            }
            'S' => {
                let n = (p0 as usize).max(1);
                let record = !self.using_alt;
                self.active().scroll_up(n, record, CellStyle::default());
            }
            'T' => {
                let n = (p0 as usize).max(1);
                self.active().scroll_down(n, CellStyle::default());
            }
            '@' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                let row = &mut g.cells[g.cursor_row];
                let col = g.cursor_col.min(g.cols - 1);
                let shift = n.min(g.cols - col);
                row.copy_within(col..(g.cols - shift), col + shift);
                for cell in &mut row[col..(col + shift)] {
                    *cell = Cell::default();
                }
            }
            'P' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                let row = &mut g.cells[g.cursor_row];
                let col = g.cursor_col.min(g.cols - 1);
                let del = n.min(g.cols - col);
                row.copy_within((col + del)..g.cols, col);
                for cell in &mut row[(g.cols - del)..g.cols] {
                    *cell = Cell::default();
                }
            }
            'X' => {
                let n = (p0 as usize).max(1);
                let g = self.active();
                let end = (g.cursor_col + n).min(g.cols);
                for cell in &mut g.cells[g.cursor_row][g.cursor_col..end] {
                    *cell = Cell::default();
                }
            }
            'r' => {
                let g = self.active();
                let top = (p0 as usize).saturating_sub(1).min(g.rows - 1);
                let bottom = if p1 == 0 {
                    g.rows - 1
                } else {
                    (p1 as usize).saturating_sub(1).min(g.rows - 1)
                };
                if top < bottom {
                    g.scroll_top = top;
                    g.scroll_bottom = bottom;
                    g.cursor_row = 0;
                    g.cursor_col = 0;
                    g.pending_wrap = false;
                }
            }
            's' => {
                let g = self.active();
                g.saved_cursor = (g.cursor_row, g.cursor_col);
            }
            'u' => {
                let g = self.active();
                let (r, c) = g.saved_cursor;
                g.cursor_row = r.min(g.rows - 1);
                g.cursor_col = c.min(g.cols - 1);
                g.pending_wrap = false;
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        let record_scrollback = !self.using_alt;
        match byte {
            b'7' => {
                let g = self.active();
                g.saved_cursor = (g.cursor_row, g.cursor_col);
            }
            b'8' => {
                let g = self.active();
                let (r, c) = g.saved_cursor;
                g.cursor_row = r.min(g.rows - 1);
                g.cursor_col = c.min(g.cols - 1);
                g.pending_wrap = false;
            }
            b'D' => self.active().line_feed(record_scrollback, CellStyle::default()),
            b'E' => {
                let g = self.active();
                g.line_feed(record_scrollback, CellStyle::default());
                g.cursor_col = 0;
            }
            b'M' => self.active().reverse_index(CellStyle::default()),
            b'c' => {
                let cols = self.primary.cols;
                let rows = self.primary.rows;
                let limit = self.primary.scrollback_limit;
                *self = TerminalEmulator::new(cols, rows, limit);
            }
            _ => {}
        }
    }
}

/// Maps an 8-bit xterm-256 color index perceptually to a DS semantic tone (zero hardcoded RGB).
fn ansi_256_to_tone(idx: u16) -> AnsiTone {
    match idx {
        0 | 8 => AnsiTone::Muted,
        1 | 9 => AnsiTone::Danger,
        2 | 10 => AnsiTone::Success,
        3 | 11 => AnsiTone::Warning,
        4 | 6 | 12 | 14 => AnsiTone::Info,
        5 | 13 => AnsiTone::Accent,
        7 | 15 => AnsiTone::Normal,
        16..=231 => {
            let n = idx - 16;
            let r = ((n / 36) % 6) as u8 * 51;
            let g = ((n / 6) % 6) as u8 * 51;
            let b = (n % 6) as u8 * 51;
            rgb_to_semantic_tone(r, g, b)
        }
        232..=244 => AnsiTone::Muted,
        _ => AnsiTone::Normal,
    }
}

/// Maps 24-bit TrueColor `(r, g, b)` to the nearest `@reddb-io/design-system` semantic tone.
fn rgb_to_semantic_tone(r: u8, g: u8, b: u8) -> AnsiTone {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max.saturating_sub(min) < 28 {
        return if max < 140 {
            AnsiTone::Muted
        } else {
            AnsiTone::Normal
        };
    }
    if r >= g && r >= b {
        if g as u16 * 5 >= r as u16 * 3 && b < g {
            AnsiTone::Warning
        } else if b as u16 * 5 >= r as u16 * 3 {
            AnsiTone::Accent
        } else {
            AnsiTone::Danger
        }
    } else if g >= r && g >= b {
        if b as u16 * 5 >= g as u16 * 4 {
            AnsiTone::Info
        } else {
            AnsiTone::Success
        }
    } else if r as u16 * 5 >= b as u16 * 3 {
        AnsiTone::Accent
    } else {
        AnsiTone::Info
    }
}

fn apply_sgr_vte(params: &Params, style: &mut CellStyle) {
    let values: Vec<u16> = params
        .iter()
        .map(|sub| sub.first().copied().unwrap_or(0))
        .collect();
    if values.is_empty() {
        *style = CellStyle::default();
        return;
    }

    let mut i = 0;
    while i < values.len() {
        match values[i] {
            0 => *style = CellStyle::default(),
            1 => style.bold = true,
            2 => style.fg = AnsiTone::Muted,
            3 => style.italic = true,
            4 => style.underline = true,
            7 => style.inverse = true,
            22 => style.bold = false,
            23 => style.italic = false,
            24 => style.underline = false,
            27 => style.inverse = false,
            30 | 90 => style.fg = AnsiTone::Muted,
            31 | 91 => style.fg = AnsiTone::Danger,
            32 | 92 => style.fg = AnsiTone::Success,
            33 | 93 => style.fg = AnsiTone::Warning,
            34 | 36 | 94 | 96 => style.fg = AnsiTone::Info,
            35 | 95 => style.fg = AnsiTone::Accent,
            37 | 39 | 97 => style.fg = AnsiTone::Normal,
            40 | 100 => style.bg = Some(AnsiTone::Muted),
            41 | 101 => style.bg = Some(AnsiTone::Danger),
            42 | 102 => style.bg = Some(AnsiTone::Success),
            43 | 103 => style.bg = Some(AnsiTone::Warning),
            44 | 46 | 104 | 106 => style.bg = Some(AnsiTone::Info),
            45 | 105 => style.bg = Some(AnsiTone::Accent),
            47 | 107 => style.bg = Some(AnsiTone::Normal),
            49 => style.bg = None,
            38 => {
                if i + 2 < values.len() && values[i + 1] == 5 {
                    style.fg = ansi_256_to_tone(values[i + 2]);
                    i += 2;
                } else if i + 4 < values.len() && values[i + 1] == 2 {
                    style.fg = rgb_to_semantic_tone(
                        values[i + 2] as u8,
                        values[i + 3] as u8,
                        values[i + 4] as u8,
                    );
                    i += 4;
                }
            }
            48 => {
                if i + 2 < values.len() && values[i + 1] == 5 {
                    style.bg = Some(ansi_256_to_tone(values[i + 2]));
                    i += 2;
                } else if i + 4 < values.len() && values[i + 1] == 2 {
                    style.bg = Some(rgb_to_semantic_tone(
                        values[i + 2] as u8,
                        values[i + 3] as u8,
                        values[i + 4] as u8,
                    ));
                    i += 4;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

type ScreenCacheMap = HashMap<(u64, usize, usize, usize), Arc<TerminalScreen>>;

static VT100_SCREEN_CACHE: LazyLock<RwLock<ScreenCacheMap>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Parses a raw PTY stream into a full 2D `TerminalScreen` (cached in a bounded `RwLock`).
pub fn parse_vt100_screen_cached(
    raw: &str,
    cols: usize,
    rows: usize,
    max_lines: usize,
) -> Arc<TerminalScreen> {
    let mut h = DefaultHasher::new();
    raw.hash(&mut h);
    let key = (h.finish(), raw.len(), cols, rows);
    if let Ok(map) = VT100_SCREEN_CACHE.read()
        && let Some(cached) = map.get(&key)
    {
        return Arc::clone(cached);
    }

    let screen = Arc::new(parse_vt100_screen(raw, cols, rows, max_lines));
    if let Ok(mut map) = VT100_SCREEN_CACHE.write() {
        if map.len() >= 8 {
            map.clear();
        }
        map.insert(key, Arc::clone(&screen));
    }
    screen
}

/// Clears cached terminal screen grids when switching sessions.
pub fn clear_vt100_cache() {
    if let Ok(mut map) = VT100_SCREEN_CACHE.write() {
        map.clear();
        map.shrink_to_fit();
    }
}

/// Parses a raw PTY stream through `vte::Parser` into a full 2D `TerminalScreen`.
pub fn parse_vt100_screen(
    raw: &str,
    cols: usize,
    rows: usize,
    max_lines: usize,
) -> TerminalScreen {
    let mut parser = Parser::new();
    let mut emu = TerminalEmulator::new(cols, rows, max_lines);
    parser.advance(&mut emu, raw.as_bytes());
    emu.into_screen(max_lines)
}

/// Convenience projection returning rendered `TerminalLine` rows (kept compatible with unit tests).
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_vt100_lines(raw: &str, max_lines: usize) -> Vec<TerminalLine> {
    parse_vt100_screen(raw, DEFAULT_TERM_COLS, DEFAULT_TERM_ROWS, max_lines).lines
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

/// Encodes a GPUI keystroke into a VT100/ANSI byte sequence for interactive PTY stdin.
/// Returns `None` for OS/platform shortcuts (`platform == true`) or non-transmittable keys.
pub fn encode_key_to_pty(
    key: &str,
    key_char: Option<&str>,
    mods: KeyModifiers,
) -> Option<String> {
    if mods.platform {
        return None;
    }

    let key_lower = key.to_ascii_lowercase();

    // Ctrl+<key> control bytes (0x01..=0x1a, Ctrl+[, Ctrl+], Ctrl+\)
    if mods.control && !mods.alt {
        if key_lower.len() == 1 {
            let byte = key_lower.as_bytes()[0];
            if byte.is_ascii_lowercase() {
                let ctrl = (byte - b'a') + 1;
                return Some((ctrl as char).to_string());
            }
            return match byte {
                b'[' => Some("\x1b".to_owned()),
                b'\\' => Some("\x1c".to_owned()),
                b']' => Some("\x1d".to_owned()),
                _ => None,
            };
        }
        return None;
    }

    // Alt+<char> Meta escape prefix (\x1b<char>)
    if mods.alt && !mods.control {
        if key_lower == "backspace" {
            return Some("\x1b\x7f".to_owned());
        }
        if key_lower == "space" {
            return Some("\x1b ".to_owned());
        }
        if let Some(ch) = key_char
            && !ch.is_empty()
            && !ch.chars().all(char::is_control)
        {
            return Some(format!("\x1b{ch}"));
        }
        let mut chars = key.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && !c.is_control()
        {
            let out = if mods.shift && c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c
            };
            return Some(format!("\x1b{out}"));
        }
        return None;
    }

    if mods.control && mods.alt {
        return None;
    }

    // Named special & navigation keys
    let special = match key_lower.as_str() {
        "enter" => Some("\r"),
        "backspace" => Some("\x7f"),
        "tab" => Some(if mods.shift { "\x1b[Z" } else { "\t" }),
        "escape" => Some("\x1b"),
        "space" => Some(" "),
        "up" => Some("\x1b[A"),
        "down" => Some("\x1b[B"),
        "right" => Some("\x1b[C"),
        "left" => Some("\x1b[D"),
        "home" => Some("\x1b[H"),
        "end" => Some("\x1b[F"),
        "pageup" => Some("\x1b[5~"),
        "pagedown" => Some("\x1b[6~"),
        "delete" => Some("\x1b[3~"),
        "f1" => Some("\x1bOP"),
        "f2" => Some("\x1bOQ"),
        "f3" => Some("\x1bOR"),
        "f4" => Some("\x1bOS"),
        "f5" => Some("\x1b[15~"),
        "f6" => Some("\x1b[17~"),
        "f7" => Some("\x1b[18~"),
        "f8" => Some("\x1b[19~"),
        "f9" => Some("\x1b[20~"),
        "f10" => Some("\x1b[21~"),
        "f11" => Some("\x1b[23~"),
        "f12" => Some("\x1b[24~"),
        _ => None,
    };
    if let Some(seq) = special {
        return Some(seq.to_owned());
    }

    // Printable character via `key_char` (or single-character `key`)
    if let Some(ch) = key_char
        && !ch.is_empty()
        && !ch.chars().all(char::is_control)
    {
        return Some(ch.to_owned());
    }

    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && !c.is_control()
    {
        let out = if mods.shift && c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c
        };
        return Some(out.to_string());
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sgr_colors_carriage_return_and_clear_screen() {
        let raw = "old\x1b[2J\x1b[32mPASS\x1b[0m \x1b[31mFAIL\x1b[0m\nloading...\rready     ";
        let lines = parse_vt100_lines(raw, 50);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans[0].text, "PASS");
        assert_eq!(lines[0].spans[0].tone, AnsiTone::Success);
        assert_eq!(lines[0].spans[2].text, "FAIL");
        assert_eq!(lines[0].spans[2].tone, AnsiTone::Danger);
        let second: String = lines[1].spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(second, "ready");
    }

    #[test]
    fn supports_2d_cursor_positioning_alt_screen_256_truecolor_and_osc_title() {
        // Test OSC title + 2D CUP + 256-color + TrueColor
        let raw = "\x1b]0;cargo test\x07\x1b[2;5H\x1b[38;5;46mOK\x1b[0m \x1b[38;2;240;40;40mERR\x1b[0m";
        let screen = parse_vt100_screen(raw, 80, 10, 500);
        assert_eq!(screen.title.as_deref(), Some("cargo test"));
        assert!(!screen.alt_screen);
        assert_eq!(screen.cursor_line, 1);
        assert!(screen.plain_text.contains("    OK ERR"));
        assert!(screen.lines[1]
            .spans
            .iter()
            .any(|s| s.text == "OK" && s.tone == AnsiTone::Success));
        assert!(screen.lines[1]
            .spans
            .iter()
            .any(|s| s.text == "ERR" && s.tone == AnsiTone::Danger));

        // Alternate screen buffer isolates TUI and restores primary screen on exit
        let alt_active = "primary line\x1b[?1049h\x1b[1;1Hvim buffer";
        let s_alt = parse_vt100_screen(alt_active, 80, 10, 500);
        assert!(s_alt.alt_screen);
        assert!(s_alt.plain_text.contains("vim buffer"));
        assert!(!s_alt.plain_text.contains("primary line"));

        let alt_restored = "primary line\x1b[?1049h\x1b[1;1Hvim buffer\x1b[?1049l";
        let s_restored = parse_vt100_screen(alt_restored, 80, 10, 500);
        assert!(!s_restored.alt_screen);
        assert!(s_restored.plain_text.contains("primary line"));
        assert!(!s_restored.plain_text.contains("vim buffer"));
    }

    #[test]
    fn encodes_control_keys_to_vt100_control_bytes() {
        let ctrl = KeyModifiers {
            control: true,
            ..Default::default()
        };
        assert_eq!(encode_key_to_pty("a", None, ctrl).as_deref(), Some("\x01"));
        assert_eq!(
            encode_key_to_pty("c", Some("c"), ctrl).as_deref(),
            Some("\x03")
        );
        assert_eq!(encode_key_to_pty("d", None, ctrl).as_deref(), Some("\x04"));
        assert_eq!(encode_key_to_pty("l", None, ctrl).as_deref(), Some("\x0c"));
        assert_eq!(encode_key_to_pty("z", None, ctrl).as_deref(), Some("\x1a"));
        assert_eq!(encode_key_to_pty("[", None, ctrl).as_deref(), Some("\x1b"));
        assert_eq!(encode_key_to_pty("]", None, ctrl).as_deref(), Some("\x1d"));
    }

    #[test]
    fn encodes_arrows_navigation_and_special_keys() {
        let none = KeyModifiers::default();
        let shift = KeyModifiers {
            shift: true,
            ..Default::default()
        };
        assert_eq!(encode_key_to_pty("up", None, none).as_deref(), Some("\x1b[A"));
        assert_eq!(encode_key_to_pty("down", None, none).as_deref(), Some("\x1b[B"));
        assert_eq!(encode_key_to_pty("right", None, none).as_deref(), Some("\x1b[C"));
        assert_eq!(encode_key_to_pty("left", None, none).as_deref(), Some("\x1b[D"));
        assert_eq!(encode_key_to_pty("home", None, none).as_deref(), Some("\x1b[H"));
        assert_eq!(encode_key_to_pty("end", None, none).as_deref(), Some("\x1b[F"));
        assert_eq!(encode_key_to_pty("pageup", None, none).as_deref(), Some("\x1b[5~"));
        assert_eq!(encode_key_to_pty("pagedown", None, none).as_deref(), Some("\x1b[6~"));
        assert_eq!(encode_key_to_pty("delete", None, none).as_deref(), Some("\x1b[3~"));
        assert_eq!(encode_key_to_pty("enter", None, none).as_deref(), Some("\r"));
        assert_eq!(encode_key_to_pty("backspace", None, none).as_deref(), Some("\x7f"));
        assert_eq!(encode_key_to_pty("escape", None, none).as_deref(), Some("\x1b"));
        assert_eq!(encode_key_to_pty("space", None, none).as_deref(), Some(" "));
        assert_eq!(encode_key_to_pty("tab", None, none).as_deref(), Some("\t"));
        assert_eq!(encode_key_to_pty("tab", None, shift).as_deref(), Some("\x1b[Z"));
    }

    #[test]
    fn encodes_alt_chords_and_printable_text() {
        let none = KeyModifiers::default();
        let shift = KeyModifiers {
            shift: true,
            ..Default::default()
        };
        let alt = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        let platform = KeyModifiers {
            platform: true,
            ..Default::default()
        };

        assert_eq!(
            encode_key_to_pty("f", Some("f"), alt).as_deref(),
            Some("\x1bf")
        );
        assert_eq!(encode_key_to_pty("b", None, alt).as_deref(), Some("\x1bb"));
        assert_eq!(
            encode_key_to_pty("a", Some("a"), none).as_deref(),
            Some("a")
        );
        assert_eq!(
            encode_key_to_pty("a", Some("A"), shift).as_deref(),
            Some("A")
        );
        assert_eq!(encode_key_to_pty("x", None, none).as_deref(), Some("x"));
        assert_eq!(encode_key_to_pty("x", None, shift).as_deref(), Some("X"));
        assert_eq!(encode_key_to_pty("c", Some("c"), platform), None);
        assert_eq!(encode_key_to_pty("shift", None, shift), None);
    }
}
