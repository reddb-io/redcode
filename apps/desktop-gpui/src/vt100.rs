//! Wave 3 — Native Zero-Dependency VT100 / ANSI Terminal Screen Buffer Emulator for GPUI.
//! Parses CSI cursor/erase/SGR sequences (`\x1b[...m`, `\x1b[2J`, `\x1b[K`, `\r`, `\n`, `\x08`,
//! OSC titles) into styled lines mapped strictly to `@reddb-io/design-system` semantic tones
//! (zero hardcoded RGB colors).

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub tone: AnsiTone,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalLine {
    pub spans: Vec<StyledSpan>,
}

/// Parses a raw PTY output stream containing ANSI/VT100 escape sequences into styled
/// terminal lines while respecting `\r` overwrite, `\x08` backspace, `\x1b[2J` clear screen,
/// `\x1b[K` erase-to-end-of-line, and SGR foreground color/style codes.
pub fn parse_vt100_lines(raw: &str, max_lines: usize) -> Vec<TerminalLine> {
    let mut lines: Vec<Vec<(char, AnsiTone)>> = vec![Vec::new()];
    let mut col: usize = 0;
    let mut tone = AnsiTone::Normal;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    let mut params = String::new();
                    let mut final_byte = '\0';
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            final_byte = c;
                            break;
                        }
                        params.push(c);
                    }
                    match final_byte {
                        'm' => {
                            tone = apply_sgr_params(&params, tone);
                        }
                        'J' => {
                            if params == "2" || params == "3" {
                                lines.clear();
                                lines.push(Vec::new());
                                col = 0;
                            }
                        }
                        'K' => {
                            if let Some(cur) = lines.last_mut()
                                && col < cur.len()
                            {
                                cur.truncate(col);
                            }
                        }
                        'G' => {
                            let target = params.parse::<usize>().unwrap_or(1).saturating_sub(1);
                            col = target;
                        }
                        'D' => {
                            let n = params.parse::<usize>().unwrap_or(1);
                            col = col.saturating_sub(n);
                        }
                        'C' => {
                            let n = params.parse::<usize>().unwrap_or(1);
                            col = col.saturating_add(n);
                        }
                        _ => {}
                    }
                }
                Some(']') => {
                    // OSC sequence terminated by BEL (\x07) or ST (\x1b\\)
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {
                col = 0;
            }
            '\n' => {
                lines.push(Vec::new());
                col = 0;
                if lines.len() > max_lines {
                    let excess = lines.len() - max_lines;
                    lines.drain(0..excess);
                }
            }
            '\x08' => {
                col = col.saturating_sub(1);
            }
            '\t' => {
                let next_tab = ((col / 4) + 1) * 4;
                if let Some(cur) = lines.last_mut() {
                    while col < next_tab {
                        put_cell(cur, col, ' ', tone);
                        col += 1;
                    }
                }
            }
            c if c.is_control() => {}
            c => {
                if let Some(cur) = lines.last_mut() {
                    put_cell(cur, col, c, tone);
                    col += 1;
                }
            }
        }
    }

    lines
        .into_iter()
        .map(|cells| {
            let mut spans: Vec<StyledSpan> = Vec::new();
            for (c, t) in cells {
                if let Some(last) = spans.last_mut()
                    && last.tone == t
                {
                    last.text.push(c);
                } else {
                    spans.push(StyledSpan {
                        text: c.to_string(),
                        tone: t,
                    });
                }
            }
            TerminalLine { spans }
        })
        .collect()
}

fn put_cell(row: &mut Vec<(char, AnsiTone)>, col: usize, ch: char, tone: AnsiTone) {
    if col < row.len() {
        row[col] = (ch, tone);
    } else {
        while row.len() < col {
            row.push((' ', AnsiTone::Normal));
        }
        row.push((ch, tone));
    }
}

fn apply_sgr_params(params: &str, mut current: AnsiTone) -> AnsiTone {
    if params.is_empty() {
        return AnsiTone::Normal;
    }
    for part in params.split(';') {
        match part.parse::<u16>().unwrap_or(0) {
            0 => current = AnsiTone::Normal,
            1 => {
                if current == AnsiTone::Normal {
                    current = AnsiTone::Bold;
                }
            }
            2 | 90 => current = AnsiTone::Muted,
            31 | 91 => current = AnsiTone::Danger,
            32 | 92 => current = AnsiTone::Success,
            33 | 93 => current = AnsiTone::Warning,
            34 | 36 | 94 | 96 => current = AnsiTone::Info,
            35 | 95 => current = AnsiTone::Accent,
            37 | 39 | 97 => current = AnsiTone::Normal,
            _ => {}
        }
    }
    current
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
        assert_eq!(second, "ready     ");
    }
}
