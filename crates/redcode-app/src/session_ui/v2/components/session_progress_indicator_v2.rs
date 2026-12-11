//! 1:1 port of `packages/session-ui/src/v2/components/session-progress-indicator-v2.tsx`.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Embedded 16x16 APNG animation asset (`session-progress-indicator-v2-1x.png`).
pub const FRAMES_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/session-ui/src/v2/components/session-progress-indicator-v2-1x.png"
));

pub const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
pub const DEFAULT_WIDTH: u32 = 16;
pub const DEFAULT_HEIGHT: u32 = 16;
pub const VIEW_BOX: &str = "0 0 16 16";
pub const COMPONENT_NAME: &str = "session-progress-indicator-v2";
pub const DOT_GRID_COUNT: usize = 25;
pub const DOT_GRID_COLUMNS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReducedMotionRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub const REDUCED_MOTION_RECT: ReducedMotionRect = ReducedMotionRect {
    x: 7,
    y: 7,
    width: 2,
    height: 2,
};

pub fn build_dots_path() -> String {
    let mut out = String::new();
    for index in 0..DOT_GRID_COUNT {
        let x = 1 + (index % DOT_GRID_COLUMNS) * 3;
        let y = 1 + (index / DOT_GRID_COLUMNS) * 3;
        let _ = write!(out, "M{x} {y}h2v2h-2z");
    }
    out
}

static DOTS_PATH: LazyLock<String> = LazyLock::new(build_dots_path);

pub fn dots_path() -> &'static str {
    DOTS_PATH.as_str()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionProgressIndicatorV2Props {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aria_hidden: Option<bool>,
}

/// Headless descriptor for `SessionProgressIndicatorV2`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionProgressIndicatorV2 {
    pub component: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub width: u32,
    pub height: u32,
    pub view_box: String,
    pub aria_hidden: bool,
    pub filter_id: String,
    pub clip_id: String,
    pub clip_path: String,
    pub reduced_motion_rect: ReducedMotionRect,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn session_progress_indicator_v2(
    props: SessionProgressIndicatorV2Props,
) -> SessionProgressIndicatorV2 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    SessionProgressIndicatorV2 {
        component: COMPONENT_NAME.to_owned(),
        class: props.class,
        width: props.width.unwrap_or(DEFAULT_WIDTH),
        height: props.height.unwrap_or(DEFAULT_HEIGHT),
        view_box: VIEW_BOX.to_owned(),
        aria_hidden: props.aria_hidden.unwrap_or(true),
        filter_id: format!("session-progress-indicator-filter-{id}"),
        clip_id: format!("session-progress-indicator-clip-{id}"),
        clip_path: dots_path().to_owned(),
        reduced_motion_rect: REDUCED_MOTION_RECT,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngChunk<'a> {
    pub chunk_type: &'a str,
    pub data: &'a [u8],
}

/// Parses PNG/APNG chunks after validating the 8-byte PNG signature and chunk bounds.
pub fn parse_png_chunks(png: &[u8]) -> Option<Vec<PngChunk<'_>>> {
    if png.len() < PNG_SIGNATURE.len() || png[..8] != PNG_SIGNATURE {
        return None;
    }

    let mut chunks = Vec::new();
    let mut offset = 8usize;

    while offset < png.len() {
        if offset + 12 > png.len() {
            return None;
        }
        let length = u32::from_be_bytes([
            png[offset],
            png[offset + 1],
            png[offset + 2],
            png[offset + 3],
        ]) as usize;
        let end = offset.checked_add(length)?.checked_add(12)?;
        if end > png.len() {
            return None;
        }
        let chunk_type = std::str::from_utf8(&png[offset + 4..offset + 8]).ok()?;
        let data = &png[offset + 8..offset + 8 + length];
        chunks.push(PngChunk { chunk_type, data });
        offset = end;
    }

    Some(chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_u32_be(bytes: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    }

    fn read_u16_be(bytes: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
    }

    // --- 1:1 port of packages/session-ui/src/v2/components/session-progress-indicator-v2.test.ts ---

    #[test]
    fn progress_indicator_png_loops_36_frames_at_30_fps_in_a_16x16_canvas() {
        let png = FRAMES_PNG;

        assert_eq!(&png[..8], &PNG_SIGNATURE);

        let chunks = parse_png_chunks(png).expect("PNG chunks should parse within file bounds");
        assert!(!chunks.is_empty());

        assert_eq!(chunks[0].chunk_type, "IHDR");
        assert_eq!(read_u32_be(chunks[0].data, 0), 16);
        assert_eq!(read_u32_be(chunks[0].data, 4), 16);
        assert_eq!(chunks.last().map(|chunk| chunk.chunk_type), Some("IEND"));

        let animation: Vec<_> = chunks
            .iter()
            .filter(|chunk| chunk.chunk_type == "acTL")
            .collect();
        assert_eq!(animation.len(), 1);
        assert_eq!(read_u32_be(animation[0].data, 0), 36);
        assert_eq!(read_u32_be(animation[0].data, 4), 0);

        let frames: Vec<_> = chunks
            .iter()
            .filter(|chunk| chunk.chunk_type == "fcTL")
            .collect();
        assert_eq!(frames.len(), 36);

        let delays: Vec<f64> = frames
            .iter()
            .map(|frame| {
                let num = f64::from(read_u16_be(frame.data, 20));
                let raw_den = read_u16_be(frame.data, 22);
                let den = if raw_den == 0 {
                    100.0
                } else {
                    f64::from(raw_den)
                };
                num / den
            })
            .collect();

        let expected_frame_delay = 1.0_f64 / 30.0_f64;
        assert!(
            delays
                .iter()
                .all(|&delay| delay.to_bits() == expected_frame_delay.to_bits())
        );

        let total_delay: f64 = delays.iter().sum();
        assert!((total_delay - 1.2).abs() < 0.5e-10);
    }

    #[test]
    fn builds_5x5_dot_clip_path_and_default_indicator_spec() {
        let path = dots_path();
        assert!(path.starts_with("M1 1h2v2h-2zM4 1h2v2h-2z"));
        assert!(path.ends_with("M13 13h2v2h-2z"));
        assert_eq!(path.matches("h2v2h-2z").count(), 25);

        let first = session_progress_indicator_v2(SessionProgressIndicatorV2Props::default());
        let second = session_progress_indicator_v2(SessionProgressIndicatorV2Props {
            width: Some(24),
            height: Some(24),
            aria_hidden: Some(false),
            class: Some("custom".to_owned()),
        });

        assert_eq!(first.component, COMPONENT_NAME);
        assert_eq!(first.width, 16);
        assert_eq!(first.height, 16);
        assert_eq!(first.view_box, "0 0 16 16");
        assert!(first.aria_hidden);
        assert_eq!(first.reduced_motion_rect, REDUCED_MOTION_RECT);

        assert_eq!(second.width, 24);
        assert_eq!(second.height, 24);
        assert!(!second.aria_hidden);
        assert_eq!(second.class.as_deref(), Some("custom"));
        assert_ne!(first.filter_id, second.filter_id);
        assert_ne!(first.clip_id, second.clip_id);
    }
}
