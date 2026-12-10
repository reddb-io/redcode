//! 1:1 port of `packages/gui-extensions/src/terminal/serialize.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferType {
    Normal,
    Alternate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BufferCell {
    pub chars: String,
    pub code: u32,
    pub width: usize,
    pub fg_color_mode: i32,
    pub bg_color_mode: i32,
    pub fg_color: u32,
    pub bg_color: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub blink: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub dim: bool,
}

impl BufferCell {
    pub fn null_cell() -> Self {
        Self {
            chars: String::new(),
            code: 0,
            width: 1,
            fg_color_mode: 0,
            bg_color_mode: 0,
            fg_color: 0,
            bg_color: 0,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            blink: false,
            inverse: false,
            invisible: false,
            dim: false,
        }
    }
}

pub trait BufferLine {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn is_wrapped(&self) -> bool;
    fn get_cell(&self, x: usize) -> Option<BufferCell>;
    fn translate_to_string(
        &self,
        trim_right: bool,
        start_column: Option<usize>,
        end_column: Option<usize>,
    ) -> String;
}

pub trait TerminalBuffer {
    fn buffer_type(&self) -> BufferType;
    fn cursor_x(&self) -> usize;
    fn cursor_y(&self) -> usize;
    fn viewport_y(&self) -> usize;
    fn base_y(&self) -> usize;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn get_line(&self, y: usize) -> Option<Box<dyn BufferLine + '_>>;
    fn get_null_cell(&self) -> BufferCell {
        BufferCell::null_cell()
    }
}

pub trait TerminalCore {
    fn cols(&self) -> usize;
    fn rows(&self) -> usize;
    fn active_buffer(&self) -> Option<&dyn TerminalBuffer>;
    fn normal_buffer(&self) -> Option<&dyn TerminalBuffer>;
    fn alternate_buffer(&self) -> Option<&dyn TerminalBuffer>;
    fn get_mode(&self, mode: u32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ISerializeRange {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ISerializeOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<ISerializeRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrollback: Option<usize>,
    #[serde(default)]
    pub exclude_modes: bool,
    #[serde(default)]
    pub exclude_alt_buffer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IHTMLSerializeRange {
    pub start_line: usize,
    pub end_line: usize,
    pub start_col: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IHTMLSerializeOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrollback: Option<usize>,
    #[serde(default)]
    pub only_selection: bool,
    #[serde(default)]
    pub include_global_background: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<IHTMLSerializeRange>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SerializeAsTextOptions {
    pub scrollback: Option<usize>,
    pub trim_whitespace: Option<bool>,
}

fn constrain(value: usize, low: usize, high: usize) -> usize {
    value.clamp(low, high)
}

fn equal_fg(a: &BufferCell, b: &BufferCell) -> bool {
    a.fg_color_mode == b.fg_color_mode && a.fg_color == b.fg_color
}

fn equal_bg(a: &BufferCell, b: &BufferCell) -> bool {
    a.bg_color_mode == b.bg_color_mode && a.bg_color == b.bg_color
}

fn equal_flags(a: &BufferCell, b: &BufferCell) -> bool {
    a.inverse == b.inverse
        && a.bold == b.bold
        && a.underline == b.underline
        && a.blink == b.blink
        && a.invisible == b.invisible
        && a.italic == b.italic
        && a.dim == b.dim
        && a.strikethrough == b.strikethrough
}

struct StringSerializeHandler<'a> {
    buffer: &'a dyn TerminalBuffer,
    terminal_rows: usize,
    all_rows: Vec<String>,
    all_row_separators: Vec<String>,
    current_row: String,
    null_cell_count: usize,
    cursor_style: BufferCell,
    first_row: usize,
    last_content_cursor_row: usize,
}

impl<'a> StringSerializeHandler<'a> {
    fn new(buffer: &'a dyn TerminalBuffer, terminal_rows: usize) -> Self {
        let null_cell = buffer.get_null_cell();
        Self {
            buffer,
            terminal_rows,
            all_rows: Vec::new(),
            all_row_separators: Vec::new(),
            current_row: String::new(),
            null_cell_count: 0,
            cursor_style: null_cell,
            first_row: 0,
            last_content_cursor_row: 0,
        }
    }

    fn is_attribute_default(&self, cell: &BufferCell) -> bool {
        let no_flags = !cell.bold
            && !cell.italic
            && !cell.underline
            && !cell.blink
            && !cell.inverse
            && !cell.invisible
            && !cell.dim
            && !cell.strikethrough;
        if !no_flags {
            return false;
        }
        if cell.fg_color_mode == 0 && cell.bg_color_mode == 0 {
            return true;
        }
        let null_cell = self.buffer.get_null_cell();
        cell.fg_color == null_cell.fg_color && cell.bg_color == null_cell.bg_color
    }

    fn diff_style(&self, cell: &BufferCell, old_cell: &BufferCell) -> Vec<u32> {
        let mut sgr = Vec::new();
        let fg_changed = !equal_fg(cell, old_cell);
        let bg_changed = !equal_bg(cell, old_cell);
        let flags_changed = !equal_flags(cell, old_cell);

        if !(fg_changed || bg_changed || flags_changed) {
            return sgr;
        }

        if self.is_attribute_default(cell) {
            if !self.is_attribute_default(old_cell) {
                sgr.push(0);
            }
            return sgr;
        }

        if flags_changed {
            if cell.inverse != old_cell.inverse {
                sgr.push(if cell.inverse { 7 } else { 27 });
            }
            if cell.bold != old_cell.bold {
                sgr.push(if cell.bold { 1 } else { 22 });
            }
            if cell.underline != old_cell.underline {
                sgr.push(if cell.underline { 4 } else { 24 });
            }
            if cell.blink != old_cell.blink {
                sgr.push(if cell.blink { 5 } else { 25 });
            }
            if cell.invisible != old_cell.invisible {
                sgr.push(if cell.invisible { 8 } else { 28 });
            }
            if cell.italic != old_cell.italic {
                sgr.push(if cell.italic { 3 } else { 23 });
            }
            if cell.dim != old_cell.dim {
                sgr.push(if cell.dim { 2 } else { 22 });
            }
            if cell.strikethrough != old_cell.strikethrough {
                sgr.push(if cell.strikethrough { 9 } else { 29 });
            }
        }

        if fg_changed {
            let color = cell.fg_color;
            let mode = cell.fg_color_mode;
            if mode == 2 || mode == 3 || mode == -1 {
                sgr.extend_from_slice(&[
                    38,
                    2,
                    (color >> 16) & 0xff,
                    (color >> 8) & 0xff,
                    color & 0xff,
                ]);
            } else if mode == 1 {
                if color >= 16 {
                    sgr.extend_from_slice(&[38, 5, color]);
                } else if color & 8 != 0 {
                    sgr.push(90 + (color & 7));
                } else {
                    sgr.push(30 + (color & 7));
                }
            } else {
                sgr.push(39);
            }
        }

        if bg_changed {
            let color = cell.bg_color;
            let mode = cell.bg_color_mode;
            if mode == 2 || mode == 3 || mode == -1 {
                sgr.extend_from_slice(&[
                    48,
                    2,
                    (color >> 16) & 0xff,
                    (color >> 8) & 0xff,
                    color & 0xff,
                ]);
            } else if mode == 1 {
                if color >= 16 {
                    sgr.extend_from_slice(&[48, 5, color]);
                } else if color & 8 != 0 {
                    sgr.push(100 + (color & 7));
                } else {
                    sgr.push(40 + (color & 7));
                }
            } else {
                sgr.push(49);
            }
        }

        sgr
    }

    fn next_cell(&mut self, cell: BufferCell, row: usize) {
        if cell.width == 0 {
            return;
        }

        let codepoint = cell.code;
        let is_invalid_codepoint =
            codepoint > 0x10ffff || (0xd800..=0xdfff).contains(&codepoint);
        let is_garbage = is_invalid_codepoint || (codepoint >= 0xf000 && cell.width == 1);
        let is_empty_cell = codepoint == 0 || cell.chars.is_empty() || is_garbage;

        let sgr = self.diff_style(&cell, &self.cursor_style);
        if !sgr.is_empty() {
            if self.null_cell_count > 0 {
                self.current_row.push_str(&" ".repeat(self.null_cell_count));
                self.null_cell_count = 0;
            }
            self.last_content_cursor_row = row;
            self.current_row.push_str("\u{001b}[");
            for (idx, code) in sgr.iter().enumerate() {
                if idx > 0 {
                    self.current_row.push(';');
                }
                self.current_row.push_str(&code.to_string());
            }
            self.current_row.push('m');
            self.cursor_style = cell.clone();
        }

        if is_empty_cell {
            self.null_cell_count += cell.width;
        } else {
            if self.null_cell_count > 0 {
                self.current_row.push_str(&" ".repeat(self.null_cell_count));
                self.null_cell_count = 0;
            }
            self.current_row.push_str(&cell.chars);
            self.last_content_cursor_row = row;
        }
    }

    fn row_end(&mut self, row: usize, is_last_row: bool) {
        let wrapped = if is_last_row {
            false
        } else {
            self.buffer
                .get_line(row + 1)
                .is_some_and(|next| next.is_wrapped())
        };

        if self.null_cell_count > 0 && wrapped {
            self.current_row.push_str(&" ".repeat(self.null_cell_count));
        }
        self.null_cell_count = 0;

        let separator = if !is_last_row && !wrapped {
            "\r\n".to_string()
        } else {
            String::new()
        };

        self.all_rows.push(std::mem::take(&mut self.current_row));
        self.all_row_separators.push(separator);
    }

    fn serialize(
        mut self,
        start_row: usize,
        end_row: usize,
        start_col: usize,
        end_col: usize,
        exclude_final_cursor_position: bool,
    ) -> String {
        if end_row < start_row || self.buffer.is_empty() {
            return String::new();
        }

        self.first_row = start_row;
        self.last_content_cursor_row = start_row;

        for row in start_row..=end_row {
            if let Some(line) = self.buffer.get_line(row) {
                let start_line_col = if row == start_row { start_col } else { 0 };
                let end_line_col = end_col.min(line.len());
                for col in start_line_col..end_line_col {
                    if let Some(cell) = line.get_cell(col) {
                        self.next_cell(cell, row);
                    }
                }
            }
            self.row_end(row, row == end_row);
        }

        let mut row_end = self.all_rows.len();
        if self.buffer.len().saturating_sub(self.first_row) <= self.terminal_rows {
            row_end = (self.last_content_cursor_row + 1)
                .saturating_sub(self.first_row)
                .min(self.all_rows.len());
        }

        let mut content = String::new();
        for i in 0..row_end {
            content.push_str(&self.all_rows[i]);
            if i + 1 < row_end {
                content.push_str(&self.all_row_separators[i]);
            }
        }

        if exclude_final_cursor_position {
            return content;
        }

        content.push_str(&format!(
            "\u{001b}[{};{}H",
            self.buffer.cursor_y() + 1,
            self.buffer.cursor_x() + 1
        ));

        let cursor_abs_row = self
            .buffer
            .len()
            .saturating_sub(self.terminal_rows)
            + self.buffer.cursor_y();
        let style = self
            .buffer
            .get_line(cursor_abs_row)
            .and_then(|line| {
                let cell = line.get_cell(self.buffer.cursor_x())?;
                if cell.width != 0 {
                    Some(cell)
                } else if self.buffer.cursor_x() > 0 {
                    line.get_cell(self.buffer.cursor_x() - 1).or(Some(cell))
                } else {
                    Some(cell)
                }
            })
            .unwrap_or_else(|| self.buffer.get_null_cell());

        let sgr = self.diff_style(&style, &self.cursor_style);
        if !sgr.is_empty() {
            content.push_str("\u{001b}[");
            for (idx, code) in sgr.iter().enumerate() {
                if idx > 0 {
                    content.push(';');
                }
                content.push_str(&code.to_string());
            }
            content.push('m');
        }

        content
    }
}

#[derive(Default)]
pub struct SerializeAddon<'a> {
    terminal: Option<&'a dyn TerminalCore>,
}

impl<'a> SerializeAddon<'a> {
    pub fn new() -> Self {
        Self { terminal: None }
    }

    pub fn activate(&mut self, terminal: &'a dyn TerminalCore) {
        self.terminal = Some(terminal);
    }

    pub fn dispose(&mut self) {
        self.terminal = None;
    }

    pub fn serialize(&self, options: Option<ISerializeOptions>) -> Result<String, String> {
        let terminal = self
            .terminal
            .ok_or_else(|| "Cannot use addon until it has been loaded".to_string())?;
        let opts = options.unwrap_or_default();

        let normal_buffer = terminal.normal_buffer().or_else(|| terminal.active_buffer());
        let Some(normal_buffer) = normal_buffer else {
            return Ok(String::new());
        };

        let mut content = if !opts.exclude_modes && terminal.get_mode(2031) {
            "\u{001b}[?2031h".to_string()
        } else {
            String::new()
        };

        if let Some(range) = opts.range {
            content.push_str(&self.serialize_buffer_by_range(terminal, normal_buffer, range, true));
        } else {
            content.push_str(&self.serialize_buffer_by_scrollback(
                terminal,
                normal_buffer,
                opts.scrollback,
            ));
        }

        if !opts.exclude_alt_buffer
            && terminal
                .active_buffer()
                .is_some_and(|b| b.buffer_type() == BufferType::Alternate)
            && let Some(alt_buffer) = terminal.alternate_buffer()
        {
            let alternate_content =
                self.serialize_buffer_by_scrollback(terminal, alt_buffer, None);
            content.push_str("\u{001b}[?1049h\u{001b}[H");
            content.push_str(&alternate_content);
        }

        Ok(content)
    }

    pub fn serialize_as_text(
        &self,
        options: Option<SerializeAsTextOptions>,
    ) -> Result<String, String> {
        let terminal = self
            .terminal
            .ok_or_else(|| "Cannot use addon until it has been loaded".to_string())?;
        let opts = options.unwrap_or_default();

        let Some(active_buffer) = terminal.active_buffer().or_else(|| terminal.normal_buffer())
        else {
            return Ok(String::new());
        };

        let max_rows = active_buffer.len();
        if max_rows == 0 {
            return Ok(String::new());
        }
        let correct_rows = match opts.scrollback {
            None => max_rows,
            Some(sb) => constrain(sb + terminal.rows(), 0, max_rows),
        };
        let start_row = max_rows - correct_rows;
        let end_row = max_rows - 1;
        let trim = opts.trim_whitespace.unwrap_or(true);

        let mut lines = Vec::new();
        for row in start_row..=end_row {
            if let Some(line) = active_buffer.get_line(row) {
                lines.push(line.translate_to_string(trim, None, None));
            }
        }

        if opts.trim_whitespace == Some(true) {
            while lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
        }

        Ok(lines.join("\n"))
    }

    fn serialize_buffer_by_scrollback(
        &self,
        terminal: &dyn TerminalCore,
        buffer: &dyn TerminalBuffer,
        scrollback: Option<usize>,
    ) -> String {
        let max_rows = buffer.len();
        if max_rows == 0 {
            return String::new();
        }
        let rows = terminal.rows();
        let correct_rows = match scrollback {
            None => max_rows,
            Some(sb) => constrain(sb + rows, 0, max_rows),
        };
        self.serialize_buffer_by_range(
            terminal,
            buffer,
            ISerializeRange {
                start: max_rows - correct_rows,
                end: max_rows - 1,
            },
            false,
        )
    }

    fn serialize_buffer_by_range(
        &self,
        terminal: &dyn TerminalCore,
        buffer: &dyn TerminalBuffer,
        range: ISerializeRange,
        exclude_final_cursor_position: bool,
    ) -> String {
        let handler = StringSerializeHandler::new(buffer, terminal.rows());
        handler.serialize(
            range.start,
            range.end,
            0,
            terminal.cols(),
            exclude_final_cursor_position,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;

    #[derive(Clone)]
    struct MockLine {
        cells: Vec<BufferCell>,
        wrapped: bool,
    }

    impl MockLine {
        fn empty(cols: usize) -> Self {
            Self {
                cells: vec![BufferCell::null_cell(); cols],
                wrapped: false,
            }
        }
    }

    impl BufferLine for MockLine {
        fn len(&self) -> usize {
            self.cells.len()
        }

        fn is_wrapped(&self) -> bool {
            self.wrapped
        }

        fn get_cell(&self, x: usize) -> Option<BufferCell> {
            self.cells.get(x).cloned()
        }

        fn translate_to_string(
            &self,
            trim_right: bool,
            start_column: Option<usize>,
            end_column: Option<usize>,
        ) -> String {
            let start = start_column.unwrap_or(0);
            let end = end_column.unwrap_or(self.cells.len()).min(self.cells.len());
            let mut s = String::new();
            for cell in &self.cells[start..end] {
                if cell.width == 0 {
                    continue;
                }
                if cell.code == 0 || cell.chars.is_empty() {
                    s.push(' ');
                } else {
                    s.push_str(&cell.chars);
                }
            }
            if trim_right {
                s.trim_end_matches(' ').to_string()
            } else {
                s
            }
        }
    }

    struct MockBuffer {
        kind: BufferType,
        cols: usize,
        rows: usize,
        lines: Vec<MockLine>,
        cursor_x: usize,
        cursor_y: usize,
        reads: RefCell<Vec<usize>>,
    }

    impl MockBuffer {
        fn new(kind: BufferType, cols: usize, rows: usize) -> Self {
            Self {
                kind,
                cols,
                rows,
                lines: (0..rows).map(|_| MockLine::empty(cols)).collect(),
                cursor_x: 0,
                cursor_y: 0,
                reads: RefCell::new(Vec::new()),
            }
        }

        fn scrollback_len(&self) -> usize {
            self.lines.len().saturating_sub(self.rows)
        }

        fn ensure_screen_row(&mut self, y: usize) -> usize {
            let base = self.lines.len().saturating_sub(self.rows);
            base + y
        }

        fn put_char(&mut self, ch: char, style: &BufferCell) {
            if self.cursor_x >= self.cols {
                self.newline(true);
            }
            let row_idx = self.ensure_screen_row(self.cursor_y);
            let mut cell = style.clone();
            cell.chars = ch.to_string();
            cell.code = ch as u32;
            cell.width = 1;
            self.lines[row_idx].cells[self.cursor_x] = cell;
            self.cursor_x += 1;
        }

        fn newline(&mut self, wrapped: bool) {
            self.cursor_x = 0;
            if self.cursor_y + 1 < self.rows {
                self.cursor_y += 1;
                let row_idx = self.ensure_screen_row(self.cursor_y);
                self.lines[row_idx].wrapped = wrapped;
            } else {
                let mut line = MockLine::empty(self.cols);
                line.wrapped = wrapped;
                self.lines.push(line);
            }
        }
    }

    impl TerminalBuffer for MockBuffer {
        fn buffer_type(&self) -> BufferType {
            self.kind
        }

        fn cursor_x(&self) -> usize {
            self.cursor_x
        }

        fn cursor_y(&self) -> usize {
            self.cursor_y
        }

        fn viewport_y(&self) -> usize {
            self.scrollback_len()
        }

        fn base_y(&self) -> usize {
            self.scrollback_len()
        }

        fn len(&self) -> usize {
            self.lines.len()
        }

        fn get_line(&self, y: usize) -> Option<Box<dyn BufferLine + '_>> {
            self.reads.borrow_mut().push(y);
            self.lines
                .get(y)
                .map(|l| Box::new(l.clone()) as Box<dyn BufferLine>)
        }
    }

    struct MiniTerminal {
        cols: usize,
        rows: usize,
        normal: MockBuffer,
        alternate: MockBuffer,
        use_alternate: bool,
        modes: HashSet<u32>,
        style: BufferCell,
    }

    impl MiniTerminal {
        fn new(cols: usize, rows: usize) -> Self {
            Self {
                cols,
                rows,
                normal: MockBuffer::new(BufferType::Normal, cols, rows),
                alternate: MockBuffer::new(BufferType::Alternate, cols, rows),
                use_alternate: false,
                modes: HashSet::new(),
                style: BufferCell::null_cell(),
            }
        }

        fn active_mut(&mut self) -> &mut MockBuffer {
            if self.use_alternate {
                &mut self.alternate
            } else {
                &mut self.normal
            }
        }

        fn write(&mut self, data: &str) {
            let chars: Vec<char> = data.chars().collect();
            let mut i = 0usize;
            while i < chars.len() {
                match chars[i] {
                    '\r' => {
                        self.active_mut().cursor_x = 0;
                        i += 1;
                    }
                    '\n' => {
                        self.active_mut().newline(false);
                        i += 1;
                    }
                    '\u{001b}' if i + 1 < chars.len() && chars[i + 1] == '[' => {
                        i += 2;
                        let private = i < chars.len() && chars[i] == '?';
                        if private {
                            i += 1;
                        }
                        let start = i;
                        while i < chars.len()
                            && (chars[i].is_ascii_digit() || chars[i] == ';')
                        {
                            i += 1;
                        }
                        let param_str: String = chars[start..i].iter().collect();
                        let final_ch = chars.get(i).copied().unwrap_or('\0');
                        if i < chars.len() {
                            i += 1;
                        }
                        let params: Vec<u32> = if param_str.is_empty() {
                            Vec::new()
                        } else {
                            param_str
                                .split(';')
                                .map(|s| s.parse::<u32>().unwrap_or(0))
                                .collect()
                        };

                        if private {
                            let mode = params.first().copied().unwrap_or(0);
                            if final_ch == 'h' {
                                self.modes.insert(mode);
                                if mode == 1049 {
                                    self.use_alternate = true;
                                    self.alternate =
                                        MockBuffer::new(BufferType::Alternate, self.cols, self.rows);
                                }
                            } else if final_ch == 'l' {
                                self.modes.remove(&mode);
                                if mode == 1049 {
                                    self.use_alternate = false;
                                }
                            }
                            continue;
                        }

                        match final_ch {
                            'A' => {
                                let n = params.first().copied().unwrap_or(1).max(1) as usize;
                                let buf = self.active_mut();
                                buf.cursor_y = buf.cursor_y.saturating_sub(n);
                            }
                            'G' => {
                                let col = params.first().copied().unwrap_or(1).max(1) as usize - 1;
                                let max_col = self.cols.saturating_sub(1);
                                self.active_mut().cursor_x = col.min(max_col);
                            }
                            'H' => {
                                let row = params.first().copied().unwrap_or(1).max(1) as usize - 1;
                                let col = params.get(1).copied().unwrap_or(1).max(1) as usize - 1;
                                let max_row = self.rows.saturating_sub(1);
                                let max_col = self.cols.saturating_sub(1);
                                let buf = self.active_mut();
                                buf.cursor_y = row.min(max_row);
                                buf.cursor_x = col.min(max_col);
                            }
                            'm' => self.apply_sgr(&params),
                            _ => {}
                        }
                    }
                    ch => {
                        let style = self.style.clone();
                        self.active_mut().put_char(ch, &style);
                        i += 1;
                    }
                }
            }
        }

        fn apply_sgr(&mut self, params: &[u32]) {
            if params.is_empty() {
                self.style = BufferCell::null_cell();
                return;
            }
            let mut idx = 0usize;
            while idx < params.len() {
                match params[idx] {
                    0 => self.style = BufferCell::null_cell(),
                    1 => self.style.bold = true,
                    2 => self.style.dim = true,
                    3 => self.style.italic = true,
                    4 => self.style.underline = true,
                    5 => self.style.blink = true,
                    7 => self.style.inverse = true,
                    8 => self.style.invisible = true,
                    9 => self.style.strikethrough = true,
                    22 => {
                        self.style.bold = false;
                        self.style.dim = false;
                    }
                    23 => self.style.italic = false,
                    24 => self.style.underline = false,
                    25 => self.style.blink = false,
                    27 => self.style.inverse = false,
                    28 => self.style.invisible = false,
                    29 => self.style.strikethrough = false,
                    c @ 30..=37 => {
                        self.style.fg_color_mode = 1;
                        self.style.fg_color = c - 30;
                    }
                    38 if params.get(idx + 1) == Some(&2) && idx + 4 < params.len() => {
                        let r = params[idx + 2];
                        let g = params[idx + 3];
                        let b = params[idx + 4];
                        self.style.fg_color_mode = 2;
                        self.style.fg_color = (r << 16) | (g << 8) | b;
                        idx += 4;
                    }
                    38 if params.get(idx + 1) == Some(&5) && idx + 2 < params.len() => {
                        self.style.fg_color_mode = 1;
                        self.style.fg_color = params[idx + 2];
                        idx += 2;
                    }
                    39 => {
                        self.style.fg_color_mode = 0;
                        self.style.fg_color = 0;
                    }
                    c @ 40..=47 => {
                        self.style.bg_color_mode = 1;
                        self.style.bg_color = c - 40;
                    }
                    48 if params.get(idx + 1) == Some(&2) && idx + 4 < params.len() => {
                        let r = params[idx + 2];
                        let g = params[idx + 3];
                        let b = params[idx + 4];
                        self.style.bg_color_mode = 2;
                        self.style.bg_color = (r << 16) | (g << 8) | b;
                        idx += 4;
                    }
                    48 if params.get(idx + 1) == Some(&5) && idx + 2 < params.len() => {
                        self.style.bg_color_mode = 1;
                        self.style.bg_color = params[idx + 2];
                        idx += 2;
                    }
                    49 => {
                        self.style.bg_color_mode = 0;
                        self.style.bg_color = 0;
                    }
                    c @ 90..=97 => {
                        self.style.fg_color_mode = 1;
                        self.style.fg_color = 8 + (c - 90);
                    }
                    c @ 100..=107 => {
                        self.style.bg_color_mode = 1;
                        self.style.bg_color = 8 + (c - 100);
                    }
                    _ => {}
                }
                idx += 1;
            }
        }
    }

    impl TerminalCore for MiniTerminal {
        fn cols(&self) -> usize {
            self.cols
        }

        fn rows(&self) -> usize {
            self.rows
        }

        fn active_buffer(&self) -> Option<&dyn TerminalBuffer> {
            if self.use_alternate {
                Some(&self.alternate)
            } else {
                Some(&self.normal)
            }
        }

        fn normal_buffer(&self) -> Option<&dyn TerminalBuffer> {
            Some(&self.normal)
        }

        fn alternate_buffer(&self) -> Option<&dyn TerminalBuffer> {
            Some(&self.alternate)
        }

        fn get_mode(&self, mode: u32) -> bool {
            self.modes.contains(&mode)
        }
    }

    fn round_trip(
        source: &MiniTerminal,
        options: Option<ISerializeOptions>,
    ) -> (String, MiniTerminal) {
        let mut addon = SerializeAddon::new();
        addon.activate(source);
        let serialized = addon.serialize(options).unwrap();
        let mut restored = MiniTerminal::new(source.cols, source.rows);
        restored.write(&serialized);
        (serialized, restored)
    }

    #[test]
    fn scrollback_reads_only_the_requested_tail_and_restores_the_cursor_on_its_screen_row() {
        let mut term = MiniTerminal::new(20, 5);
        let lines: Vec<String> = (0..30).map(|i| format!("line {i}")).collect();
        term.write(&lines.join("\r\n"));
        term.write("\u{001b}[2A\u{001b}[3G");

        assert_eq!(term.normal.len(), 30);
        assert_eq!((term.normal.cursor_x(), term.normal.cursor_y()), (2, 2));

        term.normal.reads.borrow_mut().clear();
        let mut addon = SerializeAddon::new();
        addon.activate(&term);
        let serialized = addon
            .serialize(Some(ISerializeOptions {
                scrollback: Some(3),
                ..Default::default()
            }))
            .unwrap();
        let read_rows: HashSet<usize> = term.normal.reads.borrow().iter().copied().collect();
        let expected_reads: HashSet<usize> = (22..=29).collect();
        assert_eq!(read_rows, expected_reads);

        let mut restored = MiniTerminal::new(20, 5);
        restored.write(&serialized);
        assert_eq!(restored.normal.scrollback_len(), 3);
        for row in 0..8 {
            assert_eq!(
                restored
                    .normal
                    .get_line(row)
                    .unwrap()
                    .translate_to_string(true, None, None),
                format!("line {}", 22 + row)
            );
        }
        assert_eq!(
            (restored.normal.cursor_x(), restored.normal.cursor_y()),
            (2, 2)
        );
    }

    #[test]
    fn preserves_color_scheme_reporting_mode() {
        let mut term = MiniTerminal::new(80, 24);
        term.write("\u{001b}[?2031h");

        let mut addon = SerializeAddon::new();
        addon.activate(&term);
        assert!(addon.serialize(None).unwrap().starts_with("\u{001b}[?2031h"));
        assert!(
            !addon
                .serialize(Some(ISerializeOptions {
                    exclude_modes: true,
                    ..Default::default()
                }))
                .unwrap()
                .starts_with("\u{001b}[?2031h")
        );
    }

    #[test]
    fn round_trip_keeps_text_alternate_screen_and_colors() {
        let mut prompt = MiniTerminal::new(80, 24);
        prompt.write(
            &[
                "\u{001b}[1;32m❯\u{001b}[0m \u{001b}[34mcd\u{001b}[0m /some/path",
                "\u{001b}[1;32m❯\u{001b}[0m \u{001b}[34mls\u{001b}[0m -la",
                "total 42",
            ]
            .join("\r\n"),
        );
        let (serialized, restored) = round_trip(&prompt, None);
        assert!(!serialized.contains('X') || !serialized.contains("\u{001b}["));
        let rows: Vec<String> = (0..3)
            .map(|r| {
                restored
                    .active_buffer()
                    .unwrap()
                    .get_line(r)
                    .unwrap()
                    .translate_to_string(true, None, None)
            })
            .collect();
        assert_eq!(rows, vec!["❯ cd /some/path", "❯ ls -la", "total 42"]);

        let mut alternate = MiniTerminal::new(20, 5);
        alternate.write("normal\r\n");
        alternate.write("\u{001b}[?1049h\u{001b}[HALT");
        assert_eq!(
            alternate.active_buffer().unwrap().buffer_type(),
            BufferType::Alternate
        );
        let (_, restored_alt) = round_trip(&alternate, None);
        let screen = restored_alt.active_buffer().unwrap();
        assert_eq!(screen.buffer_type(), BufferType::Alternate);
        assert_eq!(
            screen
                .get_line(0)
                .unwrap()
                .translate_to_string(true, None, None),
            "ALT"
        );
        let blank_code = screen.get_line(0).unwrap().get_cell(10).unwrap().code;
        assert!(blank_code == 0 || blank_code == 32);

        let mut colors = MiniTerminal::new(40, 5);
        colors.write("\u{001b}[38;2;255;0;0mHello\u{001b}[0m \u{001b}[38;2;0;255;0mWorld\u{001b}[0m!                            ");
        let original = colors.active_buffer().unwrap().get_line(0).unwrap();
        let (_, restored_colors) = round_trip(
            &colors,
            Some(ISerializeOptions {
                range: Some(ISerializeRange { start: 0, end: 0 }),
                ..Default::default()
            }),
        );
        let line = restored_colors.active_buffer().unwrap().get_line(0).unwrap();
        let chars: Vec<String> = [0, 6, 11]
            .into_iter()
            .map(|c| line.get_cell(c).unwrap().chars)
            .collect();
        assert_eq!(chars, vec!["H", "W", "!"]);
        let fgs: Vec<u32> = [0, 6]
            .into_iter()
            .map(|c| line.get_cell(c).unwrap().fg_color)
            .collect();
        let orig_fgs: Vec<u32> = [0, 6]
            .into_iter()
            .map(|c| original.get_cell(c).unwrap().fg_color)
            .collect();
        assert_eq!(fgs, orig_fgs);
        assert_eq!(fgs, vec![0x00ff_0000, 0x0000_ff00]);
    }
}
