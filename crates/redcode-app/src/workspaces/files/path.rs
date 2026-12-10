//! 1:1 port of `packages/app/src/workspaces/files/path.ts`.

pub fn strip_file_protocol(input: &str) -> &str {
    input.strip_prefix("file://").unwrap_or(input)
}

pub fn strip_query_and_hash(input: &str) -> &str {
    let hash_index = input.find('#');
    let query_index = input.find('?');
    match (hash_index, query_index) {
        (Some(h), Some(q)) => &input[..h.min(q)],
        (Some(h), None) => &input[..h],
        (None, Some(q)) => &input[..q],
        (None, None) => input,
    }
}

pub fn unquote_git_path(input: &str) -> String {
    let Some(inner) = input.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return input.to_string();
    };
    let chars: Vec<char> = inner.chars().collect();
    let mut bytes: Vec<u8> = Vec::with_capacity(inner.len());
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch != '\\' {
            let mut buf = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            i += 1;
            continue;
        }
        let Some(&next) = chars.get(i + 1) else {
            bytes.push(b'\\');
            i += 1;
            continue;
        };

        if ('0'..='7').contains(&next) {
            let mut oct = String::with_capacity(3);
            let mut j = i + 1;
            while j < chars.len() && oct.len() < 3 && ('0'..='7').contains(&chars[j]) {
                oct.push(chars[j]);
                j += 1;
            }
            if let Ok(val) = u8::from_str_radix(&oct, 8) {
                bytes.push(val);
            } else {
                bytes.push(next as u8);
            }
            i += 1 + oct.len();
            continue;
        }

        let escaped = match next {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'b' => '\x08',
            'f' => '\x0c',
            'v' => '\x0b',
            '\\' | '"' => next,
            other => other,
        };
        let mut buf = [0u8; 4];
        bytes.extend_from_slice(escaped.encode_utf8(&mut buf).as_bytes());
        i += 2;
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn decode_file_path(input: &str) -> String {
    let raw = input.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            if i + 2 >= raw.len() {
                return input.to_string();
            }
            let (Some(hi), Some(lo)) = (
                (raw[i + 1] as char).to_digit(16),
                (raw[i + 2] as char).to_digit(16),
            ) else {
                return input.to_string();
            };
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn is_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn is_drive_abs(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
}

fn strip_leading_slash_before_drive(path: String) -> String {
    let b = path.as_bytes();
    if b.len() >= 3 && matches!(b[0], b'/' | b'\\') && b[1].is_ascii_alphabetic() && b[2] == b':' {
        path[1..].to_string()
    } else {
        path
    }
}

pub struct PathHelpers<F> {
    scope: F,
}

impl<F: Fn() -> String> PathHelpers<F> {
    pub fn normalize(&self, input: &str) -> String {
        let root = (self.scope)();
        let stripped = strip_query_and_hash(strip_file_protocol(input));
        let mut path = strip_leading_slash_before_drive(unquote_git_path(&decode_file_path(stripped)));

        let windows = is_drive_prefix(&root) || root.starts_with("\\\\");
        let canon_root = if windows {
            root.replace('\\', "/").to_lowercase()
        } else {
            root.replace('\\', "/")
        };
        let canon_path = if windows {
            path.replace('\\', "/").to_lowercase()
        } else {
            path.replace('\\', "/")
        };

        if !canon_root.is_empty()
            && canon_path.starts_with(&canon_root)
            && (canon_root.ends_with('/')
                || canon_path == canon_root
                || canon_path.as_bytes().get(canon_root.len()) == Some(&b'/'))
        {
            let root_chars = root.chars().count();
            let rest: String = path.chars().skip(root_chars).collect();
            path = rest
                .strip_prefix('/')
                .or_else(|| rest.strip_prefix('\\'))
                .unwrap_or(&rest)
                .to_string();
        }

        if let Some(rest) = path.strip_prefix("./").or_else(|| path.strip_prefix(".\\")) {
            path = rest.to_string();
        }

        path
    }

    /// Whether a normalized path points outside the workspace root.
    pub fn absolute(&self, path: &str) -> bool {
        path.starts_with("skill://")
            || is_drive_abs(path)
            || path.starts_with('/')
            || path.starts_with("\\\\")
    }

    pub fn normalize_dir(&self, input: &str) -> String {
        let path = self.normalize(input);
        let root = (self.scope)();
        let windows = is_drive_prefix(&root) || root.starts_with("\\\\");
        let normalized = if windows {
            path.replace('\\', "/")
        } else {
            path
        };
        normalized.trim_end_matches('/').to_string()
    }
}

pub fn create_path_helpers<F: Fn() -> String>(scope: F) -> PathHelpers<F> {
    PathHelpers { scope }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths_against_workspace_root() {
        let cases = [
            ("/repo", "file:///repo/src/app.ts?x=1#h", "src/app.ts"),
            ("/repo", "/repo/src/app.ts", "src/app.ts"),
            ("/repo", "./src/app.ts", "src/app.ts"),
            ("/repo", "file://src/app.ts", "src/app.ts"),
            ("C:\\repo", "C:\\repo\\src\\app.ts", "src\\app.ts"),
            ("C:\\repo", "C:/repo/src/app.ts", "src/app.ts"),
            ("C:\\repo", "file://C:/repo/src/app.ts", "src/app.ts"),
            ("C:\\repo", "c:\\repo\\src\\app.ts", "src\\app.ts"),
        ];
        for (root, input, expected) in cases {
            let root_owned = root.to_string();
            assert_eq!(
                create_path_helpers(move || root_owned.clone()).normalize(input),
                expected,
                "root={root} input={input}"
            );
        }
    }

    #[test]
    fn keeps_files_outside_workspace_absolute() {
        let posix = create_path_helpers(|| "/repo".to_string());
        assert_eq!(posix.normalize("/tmp/out/report.pdf"), "/tmp/out/report.pdf");
        assert!(posix.absolute("/tmp/out/report.pdf"));
        assert!(!posix.absolute("src/app.ts"));
        assert_eq!(
            posix.normalize("file:///tmp/out/report.pdf"),
            "/tmp/out/report.pdf"
        );
        assert_eq!(posix.normalize("/repository/x.ts"), "/repository/x.ts");

        let windows = create_path_helpers(|| "C:\\repo".to_string());
        assert_eq!(windows.normalize("C:\\tmp\\font.ttf"), "C:\\tmp\\font.ttf");
        assert_eq!(
            windows.normalize("file:///C:/tmp/font.ttf"),
            "C:/tmp/font.ttf"
        );
        assert!(windows.absolute("C:/tmp/font.ttf"));
        assert_eq!(
            windows.normalize("file:///C:/repo/src/app.ts"),
            "src/app.ts"
        );
    }

    #[test]
    fn keeps_virtual_skill_uris_absolute() {
        let path = create_path_helpers(|| "/repo".to_string());
        assert_eq!(
            path.normalize("skill://review/references/style.md"),
            "skill://review/references/style.md"
        );
        assert!(path.absolute("skill://review/references/style.md"));
    }

    #[test]
    fn normalizes_directories_against_workspace_root() {
        let cases = [
            ("/repo", "src/components///", "src/components"),
            ("C:\\repo", "frontend\\", "frontend"),
            ("C:\\repo", "frontend\\src\\", "frontend/src"),
            ("C:\\repo", "C:\\repo\\frontend\\", "frontend"),
            ("C:/repo", "frontend\\src\\", "frontend/src"),
            ("\\\\server\\share", "\\\\server\\share\\frontend\\", "frontend"),
            ("/repo", "literal\\name\\", "literal\\name\\"),
            ("/repo", "literal\\name/", "literal\\name"),
        ];
        for (root, input, expected) in cases {
            let root_owned = root.to_string();
            assert_eq!(
                create_path_helpers(move || root_owned.clone()).normalize_dir(input),
                expected,
                "root={root} input={input}"
            );
        }
    }

    #[test]
    fn strips_query_hash_and_unquotes_git_paths() {
        assert_eq!(strip_query_and_hash("a/b.ts#L12?x=1"), "a/b.ts");
        assert_eq!(strip_query_and_hash("a/b.ts?x=1#L12"), "a/b.ts");
        assert_eq!(strip_query_and_hash("a/b.ts"), "a/b.ts");
        assert_eq!(unquote_git_path("\"a/\\303\\251.txt\""), "a/\u{00e9}.txt");
        assert_eq!(unquote_git_path("\"plain\\nname\""), "plain\nname");
        assert_eq!(unquote_git_path("a/b/c.ts"), "a/b/c.ts");
    }
}
