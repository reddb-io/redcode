//! Stored session context uses UTF-16 offsets. Editors use UTF-8 byte ranges.
use serde_json::Value;
use std::ops::Range;

pub fn range(text: &str, mention: &Value) -> Option<Range<usize>> {
    let at = |target: usize| {
        let mut pos = 0;
        for (i, c) in text.char_indices() {
            if pos == target {
                return Some(i);
            }
            pos += c.len_utf16();
            if pos > target {
                return None;
            }
        }
        (pos == target).then_some(text.len())
    };
    let r = at(mention["start"].as_u64()? as usize)?..at(mention["end"].as_u64()? as usize)?;
    (r.start < r.end && text.get(r.clone()) == Some(mention["text"].as_str()?)).then_some(r)
}

pub fn display(payload: &Value) -> &str {
    payload["metadata"]["displayText"]
        .as_str()
        .unwrap_or_else(|| payload["text"].as_str().unwrap_or_default())
}

pub fn file_source(f: &Value) -> Option<&str> {
    f.pointer("/source/uri")
        .or_else(|| f.get("uri"))
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("file:///"))
}

pub fn local_range(uri: &str) -> Option<(String, u32, u32)> {
    let (path, query) = uri
        .strip_prefix("file://")?
        .split_once('?')
        .unwrap_or((&uri[7..], ""));
    if !path.starts_with('/') || path.starts_with("//") {
        return None;
    }
    let mut bytes = path.bytes();
    let mut decoded = Vec::new();
    while let Some(b) = bytes.next() {
        decoded.push(if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else {
            b
        })
    }
    let mut path = String::from_utf8(decoded).ok()?;
    if path.contains('\0') || path.starts_with("//") || path.starts_with("/\\") {
        return None;
    }
    if path.as_bytes().get(2) == Some(&b':') && path.as_bytes()[1].is_ascii_alphabetic() {
        path.remove(0);
    }
    let line = |key: &str| {
        query
            .split('&')
            .filter_map(|v| v.split_once('='))
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.parse::<u32>().ok())
    };
    let a = line("start").unwrap_or(0);
    Some((path, a, line("end").unwrap_or(a)))
}

pub fn comment_file(f: &Value, comments: &Value) -> bool {
    let Some((path, start, end)) = file_source(f).and_then(local_range) else {
        return false;
    };
    if !f["mention"].is_null() {
        return false;
    }
    comments.as_array().into_iter().flatten().any(|c| {
        let Some(name) = c["path"].as_str() else {
            return false;
        };
        let name = name.replace('\\', "/");
        let selection = &c["selection"];
        (path == name || (!name.starts_with('/') && path.ends_with(&format!("/{name}"))))
            && selection["startLine"].as_u64().unwrap_or(0) == start as u64
            && selection["endLine"].as_u64().unwrap_or(start as u64) == end as u64
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn emoji_and_windows_uris() {
        let s = "🧪 @main";
        assert_eq!(
            range(s, &json!({"text":"@main","start":3,"end":8})),
            Some(5..10)
        );
        assert_eq!(range(s, &json!({"text":"@main","start":1,"end":8})), None);
        assert_eq!(
            local_range("file:///D:/test%20file.rs?start=3&end=6"),
            Some(("D:/test file.rs".into(), 3, 6))
        );
        assert!(local_range("file://server/share").is_none());
        assert_eq!(
            display(&json!({"text":"generated","metadata":{"displayText":""}})),
            ""
        );
    }
}
