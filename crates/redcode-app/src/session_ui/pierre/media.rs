//! 1:1 port of `packages/session-ui/src/pierre/media.ts`.

use crate::util::base64::base64_to_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Audio,
    Svg,
}

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "tif", "tiff", "heic",
];
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "m4a", "aac", "flac", "opus"];

pub fn normalize_mime_type(mime_type: Option<&str>) -> Option<String> {
    let raw = mime_type?;
    let mime = raw.split(';').next()?.trim().to_ascii_lowercase();
    if mime.is_empty() {
        return None;
    }
    if mime == "audio/x-aac" {
        return Some("audio/aac".to_owned());
    }
    if mime == "audio/x-m4a" {
        return Some("audio/mp4".to_owned());
    }
    Some(mime)
}

pub fn file_extension(path: Option<&str>) -> String {
    let Some(path) = path else {
        return String::new();
    };
    match path.rfind('.') {
        Some(idx) => path[idx + 1..].to_ascii_lowercase(),
        None => String::new(),
    }
}

pub fn media_kind_from_path(path: Option<&str>) -> Option<MediaKind> {
    let ext = file_extension(path);
    if ext == "svg" {
        return Some(MediaKind::Svg);
    }
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return Some(MediaKind::Image);
    }
    if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        return Some(MediaKind::Audio);
    }
    None
}

pub fn is_binary_content(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|obj| obj.get("type"))
        .and_then(Value::as_str)
        == Some("binary")
}

fn valid_data_url(value: &str, kind: MediaKind) -> Option<String> {
    match kind {
        MediaKind::Svg => value
            .starts_with("data:image/svg+xml")
            .then(|| value.to_owned()),
        MediaKind::Image => value.starts_with("data:image/").then(|| value.to_owned()),
        MediaKind::Audio => {
            if let Some(rest) = value.strip_prefix("data:audio/x-aac;") {
                Some(format!("data:audio/aac;{rest}"))
            } else if let Some(rest) = value.strip_prefix("data:audio/x-m4a;") {
                Some(format!("data:audio/mp4;{rest}"))
            } else if value.starts_with("data:audio/") {
                Some(value.to_owned())
            } else {
                None
            }
        }
    }
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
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

pub fn data_url_from_media_value(value: &Value, kind: MediaKind) -> Option<String> {
    if value.is_null() {
        return None;
    }
    if let Some(s) = value.as_str() {
        if s.is_empty() {
            return None;
        }
        return valid_data_url(s, kind);
    }

    let obj = value.as_object()?;
    let content = obj.get("content")?.as_str()?;
    let mime = normalize_mime_type(obj.get("mimeType").and_then(Value::as_str))?;
    let encoding = obj.get("encoding").and_then(Value::as_str);

    if kind == MediaKind::Svg {
        if mime != "image/svg+xml" {
            return None;
        }
        if encoding == Some("base64") {
            return Some(format!("data:image/svg+xml;base64,{content}"));
        }
        return Some(format!(
            "data:image/svg+xml;charset=utf-8,{}",
            encode_uri_component(content)
        ));
    }

    if kind == MediaKind::Image && !mime.starts_with("image/") {
        return None;
    }
    if kind == MediaKind::Audio && !mime.starts_with("audio/") {
        return None;
    }
    if encoding != Some("base64") {
        return None;
    }

    Some(format!("data:{mime};base64,{content}"))
}

pub fn svg_text_from_value(value: &Value) -> Option<String> {
    let obj = value.as_object()?;
    let content = obj.get("content")?.as_str()?;
    let mime = normalize_mime_type(obj.get("mimeType").and_then(Value::as_str))?;
    if mime != "image/svg+xml" {
        return None;
    }
    if obj.get("encoding").and_then(Value::as_str) == Some("base64") {
        let bytes = base64_to_bytes(content).ok()?;
        return String::from_utf8(bytes).ok();
    }
    Some(content.to_owned())
}

pub fn has_media_value(value: &Value) -> bool {
    if let Some(s) = value.as_str() {
        return !s.is_empty();
    }
    value
        .as_object()
        .and_then(|obj| obj.get("content"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_mime_types_and_detects_media_kinds() {
        assert_eq!(
            normalize_mime_type(Some("AUDIO/X-M4A; charset=utf-8")).as_deref(),
            Some("audio/mp4")
        );
        assert_eq!(
            normalize_mime_type(Some("audio/x-aac")).as_deref(),
            Some("audio/aac")
        );
        assert_eq!(media_kind_from_path(Some("logo.SVG")), Some(MediaKind::Svg));
        assert_eq!(media_kind_from_path(Some("pic.webp")), Some(MediaKind::Image));
        assert_eq!(media_kind_from_path(Some("clip.opus")), Some(MediaKind::Audio));
        assert_eq!(media_kind_from_path(Some("main.rs")), None);
    }

    #[test]
    fn builds_data_urls_and_decodes_svg_text() {
        let svg = json!({
            "content": "<svg/>",
            "mimeType": "image/svg+xml"
        });
        assert_eq!(
            data_url_from_media_value(&svg, MediaKind::Svg).as_deref(),
            Some("data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E")
        );
        assert_eq!(svg_text_from_value(&svg).as_deref(), Some("<svg/>"));

        let svg_b64 = json!({
            "content": "PHN2Zy8+",
            "mimeType": "image/svg+xml",
            "encoding": "base64"
        });
        assert_eq!(svg_text_from_value(&svg_b64).as_deref(), Some("<svg/>"));
        assert!(has_media_value(&svg_b64));
        assert!(!is_binary_content(&svg_b64));
    }
}
