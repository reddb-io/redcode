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
        assert_eq!(second, "ready     ");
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
