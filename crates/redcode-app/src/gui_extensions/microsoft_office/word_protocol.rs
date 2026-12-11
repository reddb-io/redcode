//! 1:1 port of `packages/gui-extensions/src/microsoft-office/word-protocol.ts`.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// The layer's line height, in ems: the height a painted line's glyph box takes, descenders included.
pub const LINE_HEIGHT: f64 = 1.2;

/// The family the text layer measures and sets its text in; it stays transparent, so only its widths matter.
pub const LAYER_FONT: &str = "sans-serif";

/// Where a link in the document leads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WordLink {
    /// A bookmark in the same document, such as a table of contents entry's heading.
    Internal { bookmark: String },
    /// A web or mail address the system browser opens.
    External { url: String },
}

/// Text reading direction for a [`WordSpan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordTextDir {
    Ltr,
    Rtl,
}

/// Separator inserted after a [`WordSpan`] in copied text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordSpanAfter {
    Br,
    Tab,
}

/// One transparent piece of the text layer, in units that scale with the page: positions are fractions of the page and
/// lengths are ems of `size`, so the layer follows any page width without being rebuilt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordSpan {
    pub text: String,
    /// Left and top edges, as fractions of the page's width and height.
    pub left: f64,
    pub top: f64,
    /// The font size, as a fraction of the page's width.
    pub size: f64,
    /// Stretches the layer font's natural width to the painted glyphs' width, about the left edge.
    pub transform: String,
    pub dir: WordTextDir,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<WordLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What separates it from the next span in copied text: a line break between paragraphs, table cells and regions,
    /// or a tab across a gap with no painted space, such as a tab stop or after a list number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<WordSpanAfter>,
}

/// What the page column needs to lay a page out before its content is built.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordPageSize {
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

/// One step of the rest of the layout.
#[derive(Clone, Debug, PartialEq)]
pub enum WordLayoutStep {
    /// More of the document is left to lay out (`{ done: false }`).
    Pending,
    /// The whole document is laid out (`{ done: true, pages, kept }`).
    Complete {
        pages: Vec<WordPageSize>,
        kept: Vec<bool>,
    },
}

#[derive(Serialize, Deserialize)]
struct WordLayoutStepWire {
    done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pages: Option<Vec<WordPageSize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kept: Option<Vec<bool>>,
}

impl Serialize for WordLayoutStep {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let wire = match self {
            Self::Pending => WordLayoutStepWire {
                done: false,
                pages: None,
                kept: None,
            },
            Self::Complete { pages, kept } => WordLayoutStepWire {
                done: true,
                pages: Some(pages.clone()),
                kept: Some(kept.clone()),
            },
        };
        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for WordLayoutStep {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = WordLayoutStepWire::deserialize(deserializer)?;
        if !wire.done {
            return Ok(Self::Pending);
        }
        let pages = wire
            .pages
            .ok_or_else(|| de::Error::missing_field("pages"))?;
        let kept = wire.kept.ok_or_else(|| de::Error::missing_field("kept"))?;
        Ok(Self::Complete { pages, kept })
    }
}

/// Rasterized page bitmap returned by `WordMethods::PAINT`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordBitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Input payload for `WordMethods::OPEN`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordOpenRequest {
    pub bytes: Vec<u8>,
}

/// Response payload for `WordMethods::OPEN`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordOpenResponse {
    pub pages: Vec<WordPageSize>,
    pub loading: bool,
}

/// Input payload for `WordMethods::PAINT`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordPaintRequest {
    pub index: usize,
    pub scale: f64,
    pub ratio: f64,
}

/// Input payload for `WordMethods::BUILD` and `WordMethods::TEXT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordPageRequest {
    pub index: usize,
}

/// Input payload for `WordMethods::BOOKMARK`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordBookmarkRequest {
    pub name: String,
}

/// Location of a bookmark in the laid-out document: its page index and vertical position in page pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordBookmarkTarget {
    pub index: usize,
    pub y: f64,
}

/// The document worker's RPC method contract. Every method but `open` needs an opened document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WordMethods;

impl WordMethods {
    /// Opens the file's bytes and lays out its first pages; the reply lists them and whether more follow.
    pub const OPEN: &'static str = "open";
    /// Lays out a short step more of the document.
    pub const LAYOUT: &'static str = "layout";
    /// Paints a page at `scale` page pixels per CSS pixel times `ratio` device pixels per CSS pixel.
    pub const PAINT: &'static str = "paint";
    /// Builds a page's content ahead of its paint.
    pub const BUILD: &'static str = "build";
    /// A page's text layer.
    pub const TEXT: &'static str = "text";
    /// Where a bookmark sits in the pages laid out so far: its page and the height on it, in page pixels.
    pub const BOOKMARK: &'static str = "bookmark";
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn constants_and_method_names_match_ts_protocol() {
        assert!((LINE_HEIGHT - 1.2).abs() < f64::EPSILON);
        assert_eq!(LAYER_FONT, "sans-serif");
        assert_eq!(WordMethods::OPEN, "open");
        assert_eq!(WordMethods::LAYOUT, "layout");
        assert_eq!(WordMethods::PAINT, "paint");
        assert_eq!(WordMethods::BUILD, "build");
        assert_eq!(WordMethods::TEXT, "text");
        assert_eq!(WordMethods::BOOKMARK, "bookmark");
    }

    #[test]
    fn word_span_and_links_round_trip() {
        let span = WordSpan {
            text: "Section 1".to_string(),
            left: 0.1,
            top: 0.2,
            size: 0.02,
            transform: "scaleX(1.05)".to_string(),
            dir: WordTextDir::Ltr,
            link: Some(WordLink::Internal {
                bookmark: "_Toc1".to_string(),
            }),
            title: Some("Jump to Section 1".to_string()),
            after: Some(WordSpanAfter::Br),
        };
        let encoded = serde_json::to_value(&span).unwrap();
        assert_eq!(
            encoded,
            json!({
                "text": "Section 1",
                "left": 0.1,
                "top": 0.2,
                "size": 0.02,
                "transform": "scaleX(1.05)",
                "dir": "ltr",
                "link": { "kind": "internal", "bookmark": "_Toc1" },
                "title": "Jump to Section 1",
                "after": "br"
            })
        );
        assert_eq!(serde_json::from_value::<WordSpan>(encoded).unwrap(), span);
    }

    #[test]
    fn word_layout_step_serializes_boolean_discriminant_faithfully() {
        let pending_json = serde_json::to_value(WordLayoutStep::Pending).unwrap();
        assert_eq!(pending_json, json!({ "done": false }));
        assert_eq!(
            serde_json::from_value::<WordLayoutStep>(pending_json).unwrap(),
            WordLayoutStep::Pending
        );

        let complete = WordLayoutStep::Complete {
            pages: vec![WordPageSize {
                width: 612.0,
                height: 792.0,
                background: Some("#ffffff".to_string()),
            }],
            kept: vec![true],
        };
        let complete_json = serde_json::to_value(&complete).unwrap();
        assert_eq!(
            complete_json,
            json!({
                "done": true,
                "pages": [{ "width": 612.0, "height": 792.0, "background": "#ffffff" }],
                "kept": [true]
            })
        );
        assert_eq!(
            serde_json::from_value::<WordLayoutStep>(complete_json).unwrap(),
            complete
        );

        // `done: true` without pages/kept is rejected.
        assert!(serde_json::from_value::<WordLayoutStep>(json!({ "done": true })).is_err());
    }
}
