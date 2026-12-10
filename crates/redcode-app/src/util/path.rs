//! 1:1 port of `packages/util/src/path.ts`.

pub const DEFAULT_TRUNCATE_MAX_LENGTH: usize = 20;
const MAX_LINE_NUMBER: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineRange {
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedPathLineSuffix {
    pub path: String,
    pub selection: Option<LineRange>,
}

pub fn get_filename(path: Option<&str>) -> String {
    let Some(path) = path else {
        return String::new();
    };
    if path.is_empty() {
        return String::new();
    }
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(idx) => trimmed[idx + 1..].to_owned(),
        None => trimmed.to_owned(),
    }
}

pub fn get_directory(path: Option<&str>) -> String {
    let Some(path) = path else {
        return String::new();
    };
    if path.is_empty() {
        return String::new();
    }
    let trimmed = path.trim_end_matches(['/', '\\']);
    let parts: Vec<&str> = trimmed.split(['/', '\\']).collect();
    let parent = parts[..parts.len().saturating_sub(1)].join("/");
    format!("{parent}/")
}

pub fn get_filename_truncated(path: Option<&str>, max_length: usize) -> String {
    let filename = get_filename(path);
    let chars: Vec<char> = filename.chars().collect();
    if chars.len() <= max_length {
        return filename;
    }
    let last_dot = chars.iter().rposition(|&c| c == '.');
    let extension: &[char] = match last_dot {
        Some(pos) if pos > 0 => &chars[pos..],
        _ => &[],
    };
    let available = max_length as isize - extension.len() as isize - 1;
    if available <= 0 {
        let prefix: String = chars.iter().take(max_length.saturating_sub(1)).collect();
        return format!("{prefix}…");
    }
    let prefix: String = chars.iter().take(available as usize).collect();
    let ext: String = extension.iter().collect();
    format!("{prefix}…{ext}")
}

pub fn truncate_middle(text: &str, max_length: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_length {
        return text.to_owned();
    }
    let available = max_length.saturating_sub(1);
    let start = available.div_ceil(2);
    let end = available / 2;
    let head: String = chars.iter().take(start).collect();
    let tail: String = if end == 0 {
        String::new()
    } else {
        chars[chars.len().saturating_sub(end)..].iter().collect()
    };
    format!("{head}…{tail}")
}

fn is_drive(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn trim_trailing_slashes(value: &str) -> &str {
    value.trim_end_matches('/')
}

fn is_windows_path(value: &str) -> bool {
    let b = value.as_bytes();
    (b.len() >= 2 && b[1] == b':') || value.starts_with("\\\\")
}

/// A comparable form of a directory path: forward slashes for Windows paths, no trailing slash except on roots.
pub fn comparable_path(path: &str) -> String {
    let value = if is_windows_path(path) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let trimmed = trim_trailing_slashes(&value);
    if trimmed.is_empty() && value.starts_with('/') {
        return "/".to_owned();
    }
    if is_drive(trimmed) {
        return format!("{trimmed}/");
    }
    trimmed.to_owned()
}

/// `child` is `parent` or inside it. Windows drive and UNC paths compare case-insensitively.
pub fn contains_directory(parent: &str, child: &str) -> bool {
    let normalize = |value: &str| {
        let key = comparable_path(value);
        let b = key.as_bytes();
        let is_win_drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/';
        if is_win_drive || key.starts_with("//") {
            key.to_lowercase()
        } else {
            key
        }
    };
    let root = normalize(parent);
    let target = normalize(child);
    let prefix = if root.ends_with('/') {
        root.clone()
    } else {
        format!("{root}/")
    };
    target == root || target.starts_with(&prefix)
}

/// The deepest registered checkout containing the session, including nested worktrees.
pub fn owning_worktree<'a>(directory: &str, roots: &'a [impl AsRef<str>]) -> Option<&'a str> {
    let mut owner: Option<&'a str> = None;
    for root in roots {
        let r = root.as_ref();
        if contains_directory(r, directory) && owner.is_none_or(|o| contains_directory(o, r)) {
            owner = Some(r);
        }
    }
    owner
}

pub fn same_directory(a: &str, b: &str) -> bool {
    contains_directory(a, b) && contains_directory(b, a)
}

/// Exact JS `encodeURIComponent` for UTF-8 strings.
fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        let unescaped = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unescaped {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn encode_file_path(filepath: &str) -> String {
    let normalized = filepath.replace('\\', "/");
    let b = normalized.as_bytes();
    let rooted = if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        format!("/{normalized}")
    } else {
        normalized
    };
    rooted
        .split('/')
        .enumerate()
        .map(|(index, segment)| {
            if index == 1 && is_drive(segment) {
                segment.to_owned()
            } else {
                encode_uri_component(segment)
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn to_line_range(first: u64, second: u64) -> Option<LineRange> {
    if first < 1 || second < 1 || first > MAX_LINE_NUMBER || second > MAX_LINE_NUMBER {
        return None;
    }
    Some(LineRange {
        start: first.min(second),
        end: first.max(second),
    })
}

fn parse_line_hash_body(body: &str) -> Option<(u64, u64)> {
    // Matches `L(\d+)(?:C\d+)?(?:-L?(\d+)(?:C\d+)?)?` case-insensitively.
    let bytes = body.as_bytes();
    if bytes.is_empty() || !matches!(bytes[0], b'L' | b'l') {
        return None;
    }
    let mut i = 1;
    let first_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == first_start {
        return None;
    }
    let first: u64 = body[first_start..i].parse().ok()?;
    if i < bytes.len() && matches!(bytes[i], b'C' | b'c') {
        i += 1;
        let col_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == col_start {
            return None;
        }
    }
    if i == bytes.len() {
        return Some((first, first));
    }
    if bytes[i] != b'-' {
        return None;
    }
    i += 1;
    if i < bytes.len() && matches!(bytes[i], b'L' | b'l') {
        i += 1;
    }
    let second_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == second_start {
        return None;
    }
    let second: u64 = body[second_start..i].parse().ok()?;
    if i < bytes.len() && matches!(bytes[i], b'C' | b'c') {
        i += 1;
        let col_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == col_start {
            return None;
        }
    }
    if i == bytes.len() {
        Some((first, second))
    } else {
        None
    }
}

pub fn is_line_range_hash(hash: &str) -> bool {
    hash.strip_prefix('#')
        .and_then(parse_line_hash_body)
        .is_some()
}

fn parse_colon_suffix(input: &str) -> Option<(&str, u64, u64)> {
    // Matches `^(.*?):(\d+)(?::\d+)?(?:-(\d+)(?::\d+)?)?:?$` (non-greedy prefix).
    let trimmed = input.strip_suffix(':').unwrap_or(input);
    for (colon_idx, _) in trimmed.match_indices(':') {
        let prefix = &trimmed[..colon_idx];
        let rest = &trimmed[colon_idx + 1..];
        let b = rest.as_bytes();
        let mut i = 0;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 {
            continue;
        }
        let Ok(first) = rest[..i].parse::<u64>() else {
            continue;
        };
        if i < b.len() && b[i] == b':' {
            i += 1;
            let col_start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == col_start {
                continue;
            }
        }
        if i == b.len() {
            return Some((prefix, first, first));
        }
        if b[i] != b'-' {
            continue;
        }
        i += 1;
        let second_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == second_start {
            continue;
        }
        let Ok(second) = rest[second_start..i].parse::<u64>() else {
            continue;
        };
        if i < b.len() && b[i] == b':' {
            i += 1;
            let col_start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == col_start {
                continue;
            }
        }
        if i == b.len() {
            return Some((prefix, first, second));
        }
    }
    None
}

pub fn parse_path_line_suffix(input: &str) -> ParsedPathLineSuffix {
    for (hash_idx, _) in input.match_indices('#') {
        if let Some((first, second)) = parse_line_hash_body(&input[hash_idx + 1..]) {
            return ParsedPathLineSuffix {
                path: input[..hash_idx].to_owned(),
                selection: to_line_range(first, second),
            };
        }
    }

    if let Some((prefix, first, second)) = parse_colon_suffix(input) {
        let pb = prefix.as_bytes();
        let is_bare_drive = (pb.len() == 1 && pb[0].is_ascii_alphabetic())
            || (pb.len() == 2 && pb[0].is_ascii_alphabetic() && pb[1] == b':');
        if !is_bare_drive {
            return ParsedPathLineSuffix {
                path: prefix.to_owned(),
                selection: to_line_range(first, second),
            };
        }
    }

    ParsedPathLineSuffix {
        path: input.to_owned(),
        selection: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_a_session_to_the_deepest_checkout_on_its_host() {
        let roots = ["C:/Repo/trees/ui", "C:/Repo", "C:/Repo/trees/ui-old"];
        assert_eq!(
            owning_worktree("c:\\REPO\\trees\\UI\\src", &roots),
            Some(roots[0])
        );
        assert_eq!(
            owning_worktree("C:/Repo/trees/ui-old/pkg", &roots),
            Some(roots[2])
        );
        assert_eq!(owning_worktree("C:/Repo2", &roots), None);
        assert_eq!(owning_worktree("/Repo/app", &["/repo"]), None);
        assert_eq!(
            owning_worktree("/repo/pkg/src", &["/repo/pkg/", "/repo"]),
            Some("/repo/pkg/")
        );
    }

    #[test]
    fn reads_posix_and_windows_paths_with_the_same_rules() {
        assert_eq!(get_filename(Some("/repo/src/index.ts")), "index.ts");
        assert_eq!(get_filename(Some("C:\\repo\\src\\index.ts\\")), "index.ts");
        assert_eq!(get_directory(Some("/repo/src/index.ts")), "/repo/src/");
        assert_eq!(get_directory(Some("C:\\repo\\src\\index.ts")), "C:/repo/src/");
    }

    #[test]
    fn preserves_root_unc_mixed_and_single_segment_behavior() {
        assert_eq!(get_filename(Some("\\\\server\\share\\file")), "file");
        assert_eq!(
            get_directory(Some("\\\\server\\share\\file")),
            "//server/share/"
        );
        assert_eq!(get_directory(Some("C:\\repo/src\\file")), "C:/repo/src/");
        assert_eq!(get_directory(Some("file")), "/");
        assert_eq!(get_filename(None), "");
        assert_eq!(get_directory(Some("")), "");
    }

    #[test]
    fn reads_the_filename_from_edge_cases() {
        let cases = [
            ("/repo/src/index.ts///", "index.ts"),
            ("C:\\repo\\src\\index.ts", "index.ts"),
            ("C:\\repo/src\\file", "file"),
            ("C:/repo\\src/file/\\", "file"),
            ("/", ""),
            ("\\", ""),
            ("/\\/\\", ""),
            ("C:\\", "C:"),
            ("file", "file"),
            ("", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(get_filename(Some(input)), expected, "input={input:?}");
        }
    }

    #[test]
    fn keeps_filename_truncation_stable() {
        assert_eq!(
            get_filename_truncated(Some("/repo/long-component-name.tsx"), 16),
            "long-compon….tsx"
        );
        assert_eq!(truncate_middle("abcdefghijklmnop", 9), "abcd…mnop");
    }

    #[test]
    fn encodes_file_paths_identically_to_js() {
        let rows = [
            ("/home/user/project/README.md", "/home/user/project/README.md"),
            (
                "/home/user/file#name with spaces.txt",
                "/home/user/file%23name%20with%20spaces.txt",
            ),
            (
                "/path/to/file#with?special%chars&more.txt",
                "/path/to/file%23with%3Fspecial%25chars%26more.txt",
            ),
            ("/path/to/file?name.txt", "/path/to/file%3Fname.txt"),
            ("/path/to/file%name.txt", "/path/to/file%25name.txt"),
            (
                "/home/user/文档/README.md",
                "/home/user/%E6%96%87%E6%A1%A3/README.md",
            ),
            ("/", "/"),
            ("", ""),
            ("//path//to///file.txt", "//path//to///file.txt"),
            ("src/components/App.tsx", "src/components/App.tsx"),
            ("src\\components\\App.tsx", "src/components/App.tsx"),
            (
                "D:\\dev\\projects\\opencode\\README.bs.md",
                "/D:/dev/projects/opencode/README.bs.md",
            ),
            (
                "D:\\dev\\projects\\opencode/README.bs.md",
                "/D:/dev/projects/opencode/README.bs.md",
            ),
            (
                "C:\\Program Files\\MyApp\\file with spaces.txt",
                "/C:/Program%20Files/MyApp/file%20with%20spaces.txt",
            ),
            (
                "D:\\projects\\file#name with ?marks.txt",
                "/D:/projects/file%23name%20with%20%3Fmarks.txt",
            ),
            ("C:\\", "/C:/"),
            ("c:\\users\\test\\file.txt", "/c:/users/test/file.txt"),
            ("D:", "/D:"),
            ("C:\\Users\\test\\", "/C:/Users/test/"),
            (
                "C:\\Users\\..\\test\\.\\file.txt",
                "/C:/Users/../test/./file.txt",
            ),
            ("/D:/path/file.txt", "/D:/path/file.txt"),
        ];
        for (input, expected) in rows {
            assert_eq!(encode_file_path(input), expected, "input={input:?}");
        }
    }
}
