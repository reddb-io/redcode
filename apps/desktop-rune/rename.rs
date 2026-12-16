//! The service owns language semantics and saving. The window owns draft snapshots.
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_FILE: usize = 512 * 1024;

pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && !path
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
}

pub fn normalized(raw: &str) -> Option<String> {
    if raw.len() > MAX_FILE || raw.contains('\0') {
        return None;
    }
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let rest = raw.replace("\r\n", "");
    if rest.contains('\r') || (raw.contains("\r\n") && rest.contains('\n')) {
        return None;
    }
    Some(raw.replace("\r\n", "\n"))
}

pub struct Source {
    pub path: String,
    pub raw: String,
    pub text: String,
    pub lines: Option<(u32, u32)>,
}

impl Source {
    // Only offer actual text in the chosen file. The language server resolves the
    // identifier at the selected occurrence, including shadowing and imports.
    pub fn occurrences(&self, query: &str) -> Vec<(u32, usize, String)> {
        let mut matches = Vec::new();
        let word = |c: char| {
            c.is_alphanumeric() || c == '_' || c == '$' || (c as u32 >= 0x300 && c as u32 <= 0x36f)
        };
        for (n, line) in self.text.lines().enumerate() {
            let number = n as u32 + 1;
            if query.is_empty()
                && !self
                    .lines
                    .is_some_and(|(lo, hi)| number >= lo && number <= hi)
            {
                continue;
            }
            let mut chars = line.char_indices().peekable();
            let mut units = 0;
            while let Some((begin, c)) = chars.next() {
                let column = units;
                units += c.len_utf16();
                if !word(c) {
                    continue;
                }
                while chars.peek().is_some_and(|(_, ch)| word(*ch)) {
                    units += chars.next().unwrap().1.len_utf16();
                }
                let end = chars.peek().map_or(line.len(), |(pos, _)| *pos);
                let name = &line[begin..end];
                if c.is_numeric() || name.len() > 512 || !name.contains(query) {
                    continue;
                }
                matches.push((number, column, name.into()));
                if matches.len() == 101 {
                    return matches;
                }
            }
        }
        matches
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub path: String,
    pub original: String,
    pub text: String,
    pub count: usize,
}

impl Draft {
    pub fn changes(&self) -> Vec<(usize, String, String)> {
        let old = normalized(&self.original).unwrap_or_default();
        old.split('\n')
            .zip(self.text.split('\n'))
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| (i + 1, a.into(), b.into()))
            .collect()
    }
}

pub fn preview(data: &Value, source: &Source) -> Result<Vec<Draft>, &'static str> {
    const BLOCKED: &str = "Cannot safely preview this rename.";
    match data["status"].as_str() {
        Some("no-server") => return Err("No language server is available for this file."),
        Some("ready") if data["truncated"] == false => {}
        _ => return Err(BLOCKED),
    }
    let edits = data["edits"].as_array().ok_or(BLOCKED)?;
    if edits.is_empty() {
        return Err("No changes were returned for this symbol.");
    }
    if edits.len() > 32 {
        return Err(BLOCKED);
    }
    let mut seen = BTreeSet::new();
    let mut bytes = 0;
    let mut total = 0;
    let mut drafts = Vec::new();
    for edit in edits {
        let path = edit["path"].as_str().ok_or(BLOCKED)?;
        let baseline = edit["original"].as_str().ok_or(BLOCKED)?;
        let text = edit["text"].as_str().ok_or(BLOCKED)?;
        let count = edit["count"]
            .as_u64()
            .filter(|c| (1..=2000).contains(c))
            .ok_or(BLOCKED)? as usize;
        if !valid_path(path)
            || !seen.insert(path.to_lowercase())
            || text.len() > MAX_FILE
            || text.contains(['\0', '\r'])
        {
            return Err(BLOCKED);
        }
        // The active document sent to the LSP was normalized. Restore the byte-exact
        // baseline for compare-and-save, including its BOM and original CRLFs.
        let original = if path == source.path {
            if baseline != source.text {
                return Err("The active source changed. Preview again.");
            }
            source.raw.as_str()
        } else {
            baseline
        };
        let old = normalized(original).ok_or(BLOCKED)?;
        bytes += original.len() + text.len();
        total += count;
        if bytes > 2 * 1024 * 1024 + MAX_FILE
            || total > 2000
            || old == text
            || old.split('\n').count() != text.split('\n').count()
        {
            return Err(BLOCKED);
        }
        drafts.push(Draft {
            path: path.into(),
            original: original.into(),
            text: text.into(),
            count,
        });
    }
    Ok(drafts)
}
