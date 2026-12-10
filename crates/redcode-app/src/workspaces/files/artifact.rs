//! 1:1 port of `packages/app/src/workspaces/files/artifact.ts`.

use crate::runtime::server::types::{FileContent, FileContentType};
use crate::util::artifact::{ArtifactKind, artifact_kind, artifact_mime};
use crate::util::base64::bytes_to_base64;

/// Kinds whose bytes are kept as base64 so media elements can play them without a text round trip.
fn is_binary_kind(kind: ArtifactKind) -> bool {
    matches!(
        kind,
        ArtifactKind::Image
            | ArtifactKind::Audio
            | ArtifactKind::Video
            | ArtifactKind::Pdf
            | ArtifactKind::Font
            | ArtifactKind::Document
            | ArtifactKind::Spreadsheet
            | ArtifactKind::Presentation
    )
}

/// Text files never contain NUL; a NUL in the first 8 KiB marks an unknown binary.
fn is_binary_bytes(bytes: &[u8]) -> bool {
    let prefix = &bytes[..bytes.len().min(8192)];
    prefix.contains(&0)
}

/// Media above this stays a placeholder: base64 encoding on the main thread and the LRU budget both suffer.
pub const MAX_MEDIA_BYTES: usize = 25 * 1024 * 1024;

pub fn file_content_from_bytes(path: &str, bytes: &[u8]) -> FileContent {
    let kind = artifact_kind(path);
    let mime_type = artifact_mime(path).map(str::to_string);

    if is_binary_kind(kind) {
        if bytes.len() > MAX_MEDIA_BYTES {
            return FileContent {
                kind: FileContentType::Binary,
                content: String::new(),
                diff: None,
                patch: None,
                encoding: None,
                mime_type: None,
                size: Some(bytes.len() as u64),
            };
        }

        return FileContent {
            kind: FileContentType::Binary,
            content: bytes_to_base64(bytes),
            diff: None,
            patch: None,
            encoding: Some("base64".to_string()),
            mime_type,
            size: None,
        };
    }

    // Unknown binaries keep no bytes: the viewer only shows a placeholder for them.
    if kind == ArtifactKind::Text && is_binary_bytes(bytes) {
        return FileContent {
            kind: FileContentType::Binary,
            content: String::new(),
            diff: None,
            patch: None,
            encoding: None,
            mime_type: None,
            size: Some(bytes.len() as u64),
        };
    }

    FileContent {
        kind: FileContentType::Text,
        content: String::from_utf8_lossy(bytes).into_owned(),
        diff: None,
        patch: None,
        encoding: None,
        mime_type,
        size: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_media_as_base64_with_a_mime_type() {
        let content = file_content_from_bytes("a.png", &[137, 80, 78, 71]);
        assert_eq!(
            content,
            FileContent {
                kind: FileContentType::Binary,
                content: "iVBORw==".to_string(),
                diff: None,
                patch: None,
                encoding: Some("base64".to_string()),
                mime_type: Some("image/png".to_string()),
                size: None,
            }
        );
    }

    #[test]
    fn decodes_text_and_svg_with_a_mime_type() {
        assert_eq!(
            file_content_from_bytes("a.svg", b"<svg/>"),
            FileContent {
                kind: FileContentType::Text,
                content: "<svg/>".to_string(),
                diff: None,
                patch: None,
                encoding: None,
                mime_type: Some("image/svg+xml".to_string()),
                size: None,
            }
        );
        assert_eq!(
            file_content_from_bytes("a.ts", b"const a = 1"),
            FileContent {
                kind: FileContentType::Text,
                content: "const a = 1".to_string(),
                diff: None,
                patch: None,
                encoding: None,
                mime_type: None,
                size: None,
            }
        );
    }

    #[test]
    fn keeps_only_the_size_of_media_above_the_cap() {
        let oversized = vec![0u8; MAX_MEDIA_BYTES + 1];
        let content = file_content_from_bytes("big.mp4", &oversized);
        assert_eq!(
            content,
            FileContent {
                kind: FileContentType::Binary,
                content: String::new(),
                diff: None,
                patch: None,
                encoding: None,
                mime_type: None,
                size: Some((MAX_MEDIA_BYTES + 1) as u64),
            }
        );
    }

    #[test]
    fn marks_unknown_binaries_without_keeping_bytes() {
        assert_eq!(
            file_content_from_bytes("a.bin", &[1, 0, 2]),
            FileContent {
                kind: FileContentType::Binary,
                content: String::new(),
                diff: None,
                patch: None,
                encoding: None,
                mime_type: None,
                size: Some(3),
            }
        );
    }
}
