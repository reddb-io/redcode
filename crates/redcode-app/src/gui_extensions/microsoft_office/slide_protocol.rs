//! 1:1 port of `packages/gui-extensions/src/microsoft-office/slide-protocol.ts`.

use serde::{Deserialize, Serialize};

/// The longest side a decoded picture keeps: enough for a full-width slide on a high-density screen.
pub const MAX_IMAGE_SIDE: u32 = 2560;

/// What the window shows of one slide besides its bitmap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideSummary {
    /// Width in CSS pixels.
    pub width: f64,
    /// Height in CSS pixels.
    pub height: f64,
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Target dimensions for rasterizing an SVG picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VectorSize {
    pub width: f64,
    pub height: f64,
}

/// Binary blob transferred across the slide worker protocol (e.g. an SVG payload).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryBlob {
    #[serde(default)]
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// Decoded RGBA raster bitmap transferred between the worker and the window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RasterBitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// An SVG picture the worker cannot decode, which the window rasterizes at `size`, or at its own size when absent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VectorRequest {
    pub asset: String,
    pub blob: BinaryBlob,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<VectorSize>,
}

/// A rasterized SVG picture, or none when the window could not decode it either.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorBitmap {
    pub asset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitmap: Option<RasterBitmap>,
}

/// Result of painting one PowerPoint slide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SlidePainted {
    Painted {
        /// The slide at the requested density, or less when that would exceed the bitmap caps.
        bitmap: RasterBitmap,
        /// SVG pictures the slide drew without, or too coarse: paint again once the worker has them.
        vectors: Vec<VectorRequest>,
    },
    /// The slide does not lay out, or does not paint even without shadows.
    Failed,
    /// The caller aborted the paint while it ran.
    Cancelled,
}

/// Input payload for `SlideMethods::OPEN`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideOpenRequest {
    pub bytes: Vec<u8>,
}

/// Input payload for `SlideMethods::PAINT`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlidePaintRequest {
    pub index: usize,
    pub density: f64,
}

/// The PowerPoint worker's RPC method contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlideMethods;

impl SlideMethods {
    /// Opens the deck once per worker, its fonts included. Rejects when the engine cannot read it.
    pub const OPEN: &'static str = "open";
    /// Paints one slide at `density` device pixels per CSS pixel.
    pub const PAINT: &'static str = "paint";
    /// Hands over SVG pictures rasterized for `VectorRequest`s.
    pub const VECTORS: &'static str = "vectors";
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn max_image_side_and_method_names_match_ts_protocol() {
        assert_eq!(MAX_IMAGE_SIDE, 2560);
        assert_eq!(SlideMethods::OPEN, "open");
        assert_eq!(SlideMethods::PAINT, "paint");
        assert_eq!(SlideMethods::VECTORS, "vectors");
    }

    #[test]
    fn slide_summary_and_painted_variants_round_trip() {
        let summary = SlideSummary {
            width: 960.0,
            height: 540.0,
            hidden: true,
            notes: Some("Speaker notes".to_string()),
        };
        let summary_json = serde_json::to_value(&summary).unwrap();
        assert_eq!(
            summary_json,
            json!({
                "width": 960.0,
                "height": 540.0,
                "hidden": true,
                "notes": "Speaker notes"
            })
        );
        assert_eq!(
            serde_json::from_value::<SlideSummary>(summary_json).unwrap(),
            summary
        );

        let painted = SlidePainted::Painted {
            bitmap: RasterBitmap {
                width: 2,
                height: 2,
                pixels: vec![255; 16],
            },
            vectors: vec![VectorRequest {
                asset: "ppt/media/image1.svg".to_string(),
                blob: BinaryBlob {
                    mime_type: "image/svg+xml".to_string(),
                    bytes: b"<svg/>".to_vec(),
                },
                size: Some(VectorSize {
                    width: 120.0,
                    height: 80.0,
                }),
            }],
        };
        let painted_json = serde_json::to_value(&painted).unwrap();
        assert_eq!(painted_json["kind"], "painted");
        assert_eq!(
            serde_json::from_value::<SlidePainted>(painted_json).unwrap(),
            painted
        );

        assert_eq!(
            serde_json::to_value(SlidePainted::Failed).unwrap(),
            json!({ "kind": "failed" })
        );
        assert_eq!(
            serde_json::to_value(SlidePainted::Cancelled).unwrap(),
            json!({ "kind": "cancelled" })
        );

        let missing_vec = VectorBitmap {
            asset: "ppt/media/image1.svg".to_string(),
            bitmap: None,
        };
        assert_eq!(
            serde_json::to_value(&missing_vec).unwrap(),
            json!({ "asset": "ppt/media/image1.svg" })
        );
    }
}
