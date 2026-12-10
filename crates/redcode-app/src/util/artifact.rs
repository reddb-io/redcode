//! 1:1 port of `packages/util/src/artifact.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtifactKind {
    Image,
    Svg,
    Audio,
    Video,
    Pdf,
    Html,
    Markdown,
    Mermaid,
    Table,
    Font,
    Document,
    Spreadsheet,
    Presentation,
    Text,
}

impl ArtifactKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Svg => "svg",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Pdf => "pdf",
            Self::Html => "html",
            Self::Markdown => "markdown",
            Self::Mermaid => "mermaid",
            Self::Table => "table",
            Self::Font => "font",
            Self::Document => "document",
            Self::Spreadsheet => "spreadsheet",
            Self::Presentation => "presentation",
            Self::Text => "text",
        }
    }
}

fn artifact_extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    match name.rfind('.') {
        Some(idx) if idx > 0 => name[idx + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub fn artifact_mime(path: &str) -> Option<&'static str> {
    let ext = artifact_extension(path);
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "avif" => Some("image/avif"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "tif" | "tiff" => Some("image/tiff"),
        "heic" => Some("image/heic"),
        "svg" => Some("image/svg+xml"),
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "ogg" | "oga" | "opus" => Some("audio/ogg"),
        "m4a" => Some("audio/mp4"),
        "aac" => Some("audio/aac"),
        "flac" => Some("audio/flac"),
        "weba" => Some("audio/webm"),
        "mp4" | "m4v" => Some("video/mp4"),
        "webm" => Some("video/webm"),
        "mov" => Some("video/quicktime"),
        "ogv" => Some("video/ogg"),
        "mkv" => Some("video/x-matroska"),
        "pdf" => Some("application/pdf"),
        "html" | "htm" => Some("text/html"),
        "md" | "markdown" | "mdx" => Some("text/markdown"),
        "mmd" | "mermaid" => Some("text/vnd.mermaid"),
        "csv" => Some("text/csv"),
        "tsv" => Some("text/tab-separated-values"),
        "ttf" => Some("font/ttf"),
        "otf" => Some("font/otf"),
        "woff" => Some("font/woff"),
        "woff2" => Some("font/woff2"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "pptx" => Some("application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        _ => None,
    }
}

pub fn artifact_kind(path: &str) -> ArtifactKind {
    let Some(mime) = artifact_mime(path) else {
        return ArtifactKind::Text;
    };
    match mime {
        "image/svg+xml" => ArtifactKind::Svg,
        "application/pdf" => ArtifactKind::Pdf,
        "text/html" => ArtifactKind::Html,
        "text/markdown" => ArtifactKind::Markdown,
        "text/vnd.mermaid" => ArtifactKind::Mermaid,
        "text/csv" | "text/tab-separated-values" => ArtifactKind::Table,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
            ArtifactKind::Document
        }
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => {
            ArtifactKind::Spreadsheet
        }
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
            ArtifactKind::Presentation
        }
        m if m.starts_with("image/") => ArtifactKind::Image,
        m if m.starts_with("audio/") => ArtifactKind::Audio,
        m if m.starts_with("font/") => ArtifactKind::Font,
        _ => ArtifactKind::Video,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_artifact_kinds_identically_to_ts() {
        let cases = [
            ("shot.PNG", "image"),
            ("logo.svg", "svg"),
            ("song.mp3", "audio"),
            ("demo.mp4", "video"),
            ("clip.webm", "video"),
            ("paper.pdf", "pdf"),
            ("out/index.html", "html"),
            ("README.md", "markdown"),
            ("flow.mmd", "mermaid"),
            ("data.csv", "table"),
            ("data.tsv", "table"),
            ("Inter.woff2", "font"),
            ("report.docx", "document"),
            ("budget.XLSX", "spreadsheet"),
            ("deck.pptx", "presentation"),
            ("legacy.doc", "text"),
            ("src/app.ts", "text"),
            ("Makefile", "text"),
            (".env", "text"),
            ("archive.tar.gz", "text"),
        ];
        for (path, expected) in cases {
            assert_eq!(artifact_kind(path).as_str(), expected, "path={path}");
        }
    }
}
