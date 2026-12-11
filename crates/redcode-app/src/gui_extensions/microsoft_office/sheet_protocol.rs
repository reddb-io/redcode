//! 1:1 port of `packages/gui-extensions/src/microsoft-office/sheet-protocol.ts`.

pub use crate::gui_extensions::microsoft_office::sheet_cells::{CellAddr, CellRange, Span};
use serde::{Deserialize, Serialize};

/// Chrome-facing sheet metadata from `@betteroffice/xlsx`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetInfo {
    pub sheet_ids: Vec<String>,
    pub sheet_names: Vec<String>,
    pub active_sheet: usize,
    pub content_width: f64,
    pub content_height: f64,
    pub frozen_rows: usize,
    pub frozen_cols: usize,
    pub initial_scroll_x: f64,
    pub initial_scroll_y: f64,
}

/// Grid metadata for a rendered spreadsheet frame from `@betteroffice/xlsx/headless`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GridMeta {
    pub start_row: usize,
    pub start_col: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_indices: Option<Vec<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col_indices: Option<Vec<usize>>,
    pub row_offsets: Vec<f64>,
    pub col_offsets: Vec<f64>,
}

/// Hyperlink hit-test region within a rendered frame from `@betteroffice/xlsx/headless`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HyperlinkRegion {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
}

/// 2D point in scroll or device pixel coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetPoint {
    pub x: f64,
    pub y: f64,
}

/// 2D extent in CSS pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetSize {
    pub width: f64,
    pub height: f64,
}

/// Decoded RGBA raster bitmap transferred for a painted spreadsheet frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetBitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Hidden row and column spans on a sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetHidden {
    pub rows: Vec<Span>,
    pub columns: Vec<Span>,
}

/// A visible sheet: its index in the workbook and its tab name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetTab {
    pub index: usize,
    pub name: String,
}

/// What a sheet's grid needs from the workbook before its first frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLayout {
    pub info: SheetInfo,
    /// The used range; `None` for an empty sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<CellRange>,
    pub merges: Vec<CellRange>,
    pub hidden: SheetHidden,
    /// How far the charts reach, in the engine's scroll coordinates.
    pub chart_width: f64,
    pub chart_height: f64,
}

/// A viewport, in CSS pixels and the engine's scroll coordinates: the frozen panes, then the cells past them from `x`, `y`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetViewport {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The cells of one viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SheetFrameRequest {
    pub sheet: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Device pixels per CSS pixel.
    pub ratio: f64,
    /// Where the cells start inside the bitmap's first device pixel, so a frame lands where a direct paint would.
    pub offset: SheetPoint,
    /// A larger viewport around this one to draw instead, so the frame still covers the screen after a scroll that
    /// outruns the next frame. The worker draws the requested viewport alone where the engine refuses the larger one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wider: Option<SheetViewport>,
}

/// A painted frame: the bitmap and the little geometry the window needs to draw headers, select and follow links.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetFrame {
    /// The cells, `offset` device pixels in from its top-left corner.
    pub bitmap: SheetBitmap,
    /// The viewport the bitmap shows: the requested one, or a wider one with the margin.
    pub viewport: SheetViewport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<GridMeta>,
    pub hyperlinks: Vec<HyperlinkRegion>,
    /// The frozen panes' size in the frame.
    pub frozen: SheetSize,
    /// Where the sheet's last cell ends, past the frozen panes; `None` when the engine cannot tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<SheetPoint>,
}

/// Input payload for `SheetMethods::OPEN`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetOpenRequest {
    pub bytes: Vec<u8>,
}

/// Response payload for `SheetMethods::OPEN` when at least one sheet is visible.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetOpenResponse {
    pub tabs: Vec<SheetTab>,
    pub layout: SheetLayout,
}

/// Input payload for `SheetMethods::SHOW`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetShowRequest {
    pub sheet: usize,
}

/// Input payload for `SheetMethods::POSITION`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetPositionRequest {
    pub sheet: usize,
    pub cell: CellAddr,
}

/// Response payload for `SheetMethods::POSITION`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetPositionResponse {
    pub start: SheetPoint,
    pub next: SheetPoint,
}

/// Input payload for `SheetMethods::CELLS` and `SheetMethods::COPY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetRangeRequest {
    pub sheet: usize,
    pub range: CellRange,
}

/// The workbook worker's RPC method contract. Every method but `open` needs an opened workbook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SheetMethods;

impl SheetMethods {
    /// Opens the file's bytes and the sheet to show first: the active one, or the first visible one when the workbook
    /// was saved on a hidden sheet. Returns `None` when no sheet is visible.
    pub const OPEN: &'static str = "open";
    /// Makes a sheet the active one; rejects, leaving the sheet before it active, when it cannot open.
    pub const SHOW: &'static str = "show";
    /// Paints a frame; returns `None` when even its smallest tiles cannot be drawn.
    pub const FRAME: &'static str = "frame";
    /// Where a cell starts and where the cell past it starts, to scroll it into view.
    pub const POSITION: &'static str = "position";
    /// The cells' text as they show, row by row, for screen readers.
    pub const CELLS: &'static str = "cells";
    /// The cells as they show, as tab-separated text to paste; `None` when they cannot be read.
    pub const COPY: &'static str = "copy";
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn method_names_match_ts_protocol() {
        assert_eq!(SheetMethods::OPEN, "open");
        assert_eq!(SheetMethods::SHOW, "show");
        assert_eq!(SheetMethods::FRAME, "frame");
        assert_eq!(SheetMethods::POSITION, "position");
        assert_eq!(SheetMethods::CELLS, "cells");
        assert_eq!(SheetMethods::COPY, "copy");
    }

    #[test]
    fn sheet_layout_and_frame_round_trip() {
        let layout = SheetLayout {
            info: SheetInfo {
                sheet_ids: vec!["sheet:0".to_string()],
                sheet_names: vec!["Summary".to_string()],
                active_sheet: 0,
                content_width: 1200.0,
                content_height: 800.0,
                frozen_rows: 1,
                frozen_cols: 2,
                initial_scroll_x: 0.0,
                initial_scroll_y: 0.0,
            },
            used: Some(CellRange {
                top: 0,
                left: 0,
                bottom: 9,
                right: 4,
            }),
            merges: vec![CellRange {
                top: 0,
                left: 0,
                bottom: 0,
                right: 2,
            }],
            hidden: SheetHidden {
                rows: vec![Span { start: 3, end: 4 }],
                columns: Vec::new(),
            },
            chart_width: 640.0,
            chart_height: 360.0,
        };

        let layout_json = serde_json::to_value(&layout).unwrap();
        assert_eq!(layout_json["chartWidth"], json!(640.0));
        assert_eq!(layout_json["info"]["frozenRows"], json!(1));
        assert_eq!(
            serde_json::from_value::<SheetLayout>(layout_json).unwrap(),
            layout
        );

        let request = SheetFrameRequest {
            sheet: 0,
            x: 10.0,
            y: 20.0,
            width: 800.0,
            height: 600.0,
            ratio: 2.0,
            offset: SheetPoint { x: 0.5, y: 0.25 },
            wider: Some(SheetViewport {
                x: 0.0,
                y: 0.0,
                width: 1200.0,
                height: 900.0,
            }),
        };
        let req_json = serde_json::to_value(request).unwrap();
        assert_eq!(
            serde_json::from_value::<SheetFrameRequest>(req_json).unwrap(),
            request
        );

        let frame = SheetFrame {
            bitmap: SheetBitmap {
                width: 10,
                height: 10,
                pixels: vec![0; 400],
            },
            viewport: SheetViewport {
                x: 10.0,
                y: 20.0,
                width: 800.0,
                height: 600.0,
            },
            grid: Some(GridMeta {
                start_row: 0,
                start_col: 0,
                row_indices: None,
                col_indices: Some(vec![0, 1, 3]),
                row_offsets: vec![0.0, 20.0],
                col_offsets: vec![0.0, 64.0, 128.0, 192.0],
            }),
            hyperlinks: vec![HyperlinkRegion {
                top: 1,
                left: 1,
                bottom: 1,
                right: 1,
                external_target: Some("https://example.com".to_string()),
                location: None,
                tooltip: Some("Example".to_string()),
            }],
            frozen: SheetSize {
                width: 128.0,
                height: 20.0,
            },
            end: Some(SheetPoint {
                x: 1000.0,
                y: 2000.0,
            }),
        };
        let frame_json = serde_json::to_value(&frame).unwrap();
        assert_eq!(
            frame_json["hyperlinks"][0]["externalTarget"],
            json!("https://example.com")
        );
        assert_eq!(
            serde_json::from_value::<SheetFrame>(frame_json).unwrap(),
            frame
        );
    }
}
