//! 1:1 port of `packages/session-ui/src/components/message-file.ts`.

use crate::schema::prompt::{Attachment as PromptAttachment, FileSource};
use crate::util::path::get_filename;
use std::collections::BTreeMap;

pub const MIN_IMAGE_PLACEHOLDER_PX: u32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImagePlaceholderInput {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub loaded: bool,
}

pub fn image_attachment_placeholder_style(
    input: ImagePlaceholderInput,
) -> Option<BTreeMap<&'static str, String>> {
    if let (Some(w), Some(h)) = (input.width.filter(|&w| w > 0), input.height.filter(|&h| h > 0)) {
        let mut style = BTreeMap::new();
        style.insert("aspect-ratio", format!("{w} / {h}"));
        if !input.loaded {
            style.insert("min-width", format!("{}px", w.min(MIN_IMAGE_PLACEHOLDER_PX)));
            style.insert(
                "min-height",
                format!("{}px", h.min(MIN_IMAGE_PLACEHOLDER_PX)),
            );
        }
        return Some(style);
    }
    if input.loaded {
        None
    } else {
        Some(BTreeMap::from([
            ("min-width", format!("{MIN_IMAGE_PLACEHOLDER_PX}px")),
            ("min-height", format!("{MIN_IMAGE_PLACEHOLDER_PX}px")),
        ]))
    }
}

pub fn attached(file: &PromptAttachment) -> bool {
    let (mention, source) = match file {
        PromptAttachment::File(f) => (&f.mention, &f.source),
        PromptAttachment::MediaFile(f) => (&f.mention, &f.source),
    };
    if mention.is_some() {
        return false;
    }
    match source {
        FileSource::Inline => true,
        FileSource::Uri { uri } => uri.starts_with("data:") || uri.starts_with("blob:"),
    }
}

fn shiki_language_name(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "md" | "markdown" => "Markdown",
        "mdx" => "MDX",
        "ts" | "mts" | "cts" | "typescript" => "TypeScript",
        "tsx" => "TSX",
        "js" | "mjs" | "cjs" | "javascript" => "JavaScript",
        "jsx" => "JSX",
        "rs" | "rust" => "Rust",
        "py" | "python" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" | "kotlin" => "Kotlin",
        "swift" => "Swift",
        "c" => "C",
        "h" | "cc" | "cpp" | "cxx" | "hpp" | "hxx" => "C++",
        "cs" | "csharp" => "C#",
        "rb" | "ruby" => "Ruby",
        "php" => "PHP",
        "sh" | "bash" | "zsh" | "shell" => "Shell",
        "ps1" | "psm1" | "powershell" => "PowerShell",
        "bat" | "cmd" => "Batch File",
        "json" => "JSON",
        "jsonc" => "JSON with Comments",
        "json5" => "JSON5",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "xml" | "svg" => "XML",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "sass" => "Sass",
        "less" => "Less",
        "sql" => "SQL",
        "graphql" | "gql" => "GraphQL",
        "proto" => "Protocol Buffer 3",
        "dockerfile" => "Dockerfile",
        "tf" | "hcl" => "Terraform",
        "nix" => "Nix",
        "lua" => "Lua",
        "zig" => "Zig",
        "ex" | "exs" | "elixir" => "Elixir",
        "erl" | "hrl" => "Erlang",
        "hs" | "haskell" => "Haskell",
        "ml" | "mli" | "ocaml" => "OCaml",
        "scala" => "Scala",
        "clj" | "cljs" | "clojure" => "Clojure",
        "dart" => "Dart",
        "r" => "R",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "astro" => "Astro",
        "diff" | "patch" => "Diff",
        "ini" => "INI",
        "csv" => "CSV",
        "tex" | "latex" => "LaTeX",
        "prisma" => "Prisma",
        "sol" | "solidity" => "Solidity",
        "wgsl" => "WGSL",
        "glsl" => "GLSL",
        "wat" | "wasm" => "WebAssembly",
        _ => return None,
    })
}

/// Attachments carry `text/plain` for all text files, so the label comes from the extension;
/// filename may be an absolute path, so extract the basename before looking for one.
pub fn type_label(filename: &str, mime: &str, fallback: &str) -> String {
    if mime == "application/pdf" {
        return "PDF".to_string();
    }
    let base = get_filename(Some(filename));
    // idx 0 is a dotfile like .gitignore, not an extension
    let suffix = match base.rfind('.') {
        Some(idx) if idx > 0 => base[idx + 1..].to_ascii_lowercase(),
        _ => String::new(),
    };
    if suffix.is_empty() {
        return fallback.to_string();
    }
    shiki_language_name(&suffix)
        .map(str::to_string)
        .unwrap_or_else(|| suffix.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::prompt::{Base64, FileAttachment, MediaFileAttachment, MediaRef, PromptMention};

    fn file(source: FileSource, mention: bool) -> PromptAttachment {
        PromptAttachment::File(FileAttachment {
            data: Base64::parse("").unwrap(),
            mime: "text/plain".into(),
            source,
            name: None,
            description: None,
            mention: mention.then(|| PromptMention {
                text: "@README.md".into(),
                start: 0.0,
                end: 10.0,
            }),
        })
    }

    #[test]
    fn only_treats_data_backed_files_without_mentions_as_attachments() {
        assert!(attached(&file(FileSource::Inline, false)));
        assert!(attached(&file(
            FileSource::Uri {
                uri: "data:text/plain;base64,SGVsbG8=".into()
            },
            false
        )));
        assert!(!attached(&file(
            FileSource::Uri {
                uri: "file:///repo/README.md".into()
            },
            false
        )));
        assert!(!attached(&file(FileSource::Inline, true)));
        assert!(attached(&PromptAttachment::MediaFile(MediaFileAttachment {
            uri: MediaRef::parse(format!("media:{}", "a".repeat(64))).unwrap(),
            mime: "image/png".into(),
            source: FileSource::Inline,
            name: None,
            description: None,
            mention: None,
            bytes: None,
            width: None,
            height: None,
        })));
    }

    #[test]
    fn labels_attachment_types_from_the_basename_extension() {
        assert_eq!(type_label("list.md", "text/plain", "File"), "Markdown");
        assert_eq!(type_label("/repo/src/main.ts", "text/plain", "File"), "TypeScript");
        assert_eq!(type_label("/tmp/report.pdf", "application/pdf", "File"), "PDF");
        assert_eq!(type_label("notes.xyz", "text/plain", "File"), "XYZ");
        assert_eq!(
            type_label("/home/user/my.project/Makefile", "text/plain", "File"),
            "File"
        );
        assert_eq!(type_label(".gitignore", "text/plain", "File"), "File");
        assert_eq!(type_label("/repo/.env", "text/plain", "File"), "File");
    }
}
