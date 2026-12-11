//! 1:1 port of `packages/gui-extensions/src/microsoft-office/sheet-frame.ts`.
//!
//! The workbook worker's frames: the display lists of one viewport, split into tiles where the engine
//! refuses it whole, and their painting.

use super::sheet_cells::attempt;
use super::sheet_paint::{FrozenCounts, SheetPaintContext, frozen_size};
use super::sheet_protocol::{GridMeta, HyperlinkRegion, SheetPoint, SheetSize, SheetViewport};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most tiles a side of a frame splits into before the frame gives up.
const MAX_SPLIT: usize = 8;

/// How far a tile reaches past each of its seams, in CSS pixels. The engine draws pane dividers and
/// cut tracks at a frame's edges, which the next tile has to cover, and the seam falls inside a device pixel.
const SEAM_OVERLAP: f64 = 8.0;

/// Spreadsheet display list produced by `@betteroffice/xlsx`'s `WorkbookHandle.displayList`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub commands: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<GridMeta>,
    #[serde(default)]
    pub hyperlinks: Vec<HyperlinkRegion>,
}

/// Structural workbook engine handle matching `@betteroffice/xlsx`'s `WorkbookHandle`.
pub trait WorkbookHandle {
    fn display_list(&self, viewport: SheetViewport) -> Result<DisplayList, String>;
}

/// Part of a frame: its display list, where its origin sits in the frame, and where it starts to show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub list: DisplayList,
    pub x: f64,
    pub y: f64,
    pub clip_x: f64,
    pub clip_y: f64,
}

/// A frame of cells: the tiles that draw it, one display list for its grid and links, without draw
/// commands, and the viewport it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub list: DisplayList,
    pub tiles: Vec<Tile>,
    pub viewport: SheetViewport,
}

/// Input parameters for [`paint_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintFrameInput {
    pub ratio: f64,
    pub origin: SheetPoint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    start: f64,
    end: f64,
}

/// JavaScript `Math.round(x)` semantics (ties round toward +infinity).
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The cells of one viewport, as the engine draws them; `None` when even its smallest tiles fail.
/// A `wider` viewport around it is drawn instead when the engine takes it whole.
pub fn draw_frame(
    workbook: &dyn WorkbookHandle,
    viewport: SheetViewport,
    frozen: FrozenCounts,
    wider: Option<SheetViewport>,
) -> Option<Frame> {
    if let Some(wide) = wider
        && let Some(around) = attempt(|| workbook.display_list(wide))
    {
        return Some(Frame {
            list: around.clone(),
            tiles: vec![Tile {
                list: around,
                x: 0.0,
                y: 0.0,
                clip_x: 0.0,
                clip_y: 0.0,
            }],
            viewport: wide,
        });
    }

    if let Some(whole) = attempt(|| workbook.display_list(viewport)) {
        return Some(Frame {
            list: whole.clone(),
            tiles: vec![Tile {
                list: whole,
                x: 0.0,
                y: 0.0,
                clip_x: 0.0,
                clip_y: 0.0,
            }],
            viewport,
        });
    }

    // The engine refuses a viewport with too many cells, as a wide pane of narrow columns has.
    // One row and one column of the frame give its tracks, and so where its frozen panes end.
    let columns = attempt(|| {
        workbook.display_list(SheetViewport {
            height: 1.0,
            ..viewport
        })
    })
    .and_then(|dl| dl.grid)?;

    let rows = attempt(|| {
        workbook.display_list(SheetViewport {
            width: 1.0,
            ..viewport
        })
    })
    .and_then(|dl| dl.grid)?;

    let grid = GridMeta {
        start_row: rows.start_row,
        row_indices: rows.row_indices,
        row_offsets: rows.row_offsets,
        start_col: columns.start_col,
        col_indices: columns.col_indices,
        col_offsets: columns.col_offsets,
    };

    tiled(workbook, viewport, frozen_size(Some(&grid), frozen), &grid, 2)
}

/// Draws a frame's tiles with the cells' top-left corner at `origin`, in device pixels,
/// each tile from its seam on, so a tile covers the panes it repeats.
pub fn paint_frame<P>(
    context: &mut dyn SheetPaintContext,
    frame: &Frame,
    input: PaintFrameInput,
    mut paint_display_list: P,
) where
    P: FnMut(&mut dyn SheetPaintContext, &DisplayList, f64, SheetPoint),
{
    let ratio = input.ratio;
    let origin = input.origin;

    for tile in &frame.tiles {
        let at = SheetPoint {
            x: origin.x + tile.x * ratio,
            y: origin.y + tile.y * ratio,
        };

        if tile.clip_x == 0.0 && tile.clip_y == 0.0 {
            paint_display_list(context, &tile.list, ratio, at);
            continue;
        }

        let (canvas_w, canvas_h) = context.canvas_size();
        context.save();
        context.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        context.begin_path();
        context.rect(
            js_round(origin.x + tile.clip_x * ratio),
            js_round(origin.y + tile.clip_y * ratio),
            canvas_w,
            canvas_h,
        );
        context.clip();
        paint_display_list(context, &tile.list, ratio, at);
        context.restore();
    }
}

/// A frame split into `split` tiles a side, each under the engine's cap. A tile past the first along
/// an axis asks for the frozen panes too, as every viewport has them, so the cells past them start
/// just before its seam.
fn tiled(
    workbook: &dyn WorkbookHandle,
    viewport: SheetViewport,
    panes: SheetSize,
    grid: &GridMeta,
    split: usize,
) -> Option<Frame> {
    let columns = segments(viewport.width, panes.width, split);
    let rows = segments(viewport.height, panes.height, split);
    let mut tiles = Vec::new();
    let mut complete = true;

    'outer: for row in &rows {
        for column in &columns {
            let x = if column.start == 0.0 {
                0.0
            } else {
                column.start - SEAM_OVERLAP - panes.width
            };
            let y = if row.start == 0.0 {
                0.0
            } else {
                row.start - SEAM_OVERLAP - panes.height
            };
            // A tile but the last along an axis reaches past its end, which the next tile paints over.
            let right = if column.end == viewport.width {
                column.end
            } else {
                column.end + SEAM_OVERLAP
            };
            let bottom = if row.end == viewport.height {
                row.end
            } else {
                row.end + SEAM_OVERLAP
            };

            let list = attempt(|| {
                workbook.display_list(SheetViewport {
                    x: viewport.x + x,
                    y: viewport.y + y,
                    width: right - x,
                    height: bottom - y,
                })
            });

            if let Some(list) = list {
                tiles.push(Tile {
                    list,
                    x,
                    y,
                    clip_x: column.start,
                    clip_y: row.start,
                });
            } else {
                complete = false;
                break 'outer;
            }
        }
    }

    if complete {
        let hyperlinks: Vec<HyperlinkRegion> = tiles
            .iter()
            .flat_map(|tile| tile.list.hyperlinks.iter().cloned())
            .collect();

        return Some(Frame {
            list: DisplayList {
                width: viewport.width,
                height: viewport.height,
                commands: Vec::new(),
                grid: Some(grid.clone()),
                hyperlinks,
            },
            tiles,
            viewport,
        });
    }

    if split >= MAX_SPLIT {
        return None;
    }

    tiled(workbook, viewport, panes, grid, split + 1)
}

/// Even spans of a side, the first holding the frozen panes whole; a seam inside them is dropped.
fn segments(size: f64, panes: f64, split: usize) -> Vec<Segment> {
    let starts: Vec<f64> = (0..split)
        .map(|part| js_round((part as f64 * size) / split as f64))
        .enumerate()
        .filter_map(|(part, start)| {
            (part == 0 || (start >= panes + SEAM_OVERLAP && start < size)).then_some(start)
        })
        .collect();

    starts
        .iter()
        .enumerate()
        .map(|(part, &start)| Segment {
            start,
            end: starts.get(part + 1).copied().unwrap_or(size),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::microsoft_office::sheet_paint::{
        RecordingPaintContext, SheetPaintOp,
    };
    use std::cell::RefCell;

    struct FakeWorkbook {
        max_area: f64,
        grid: GridMeta,
        hyperlinks: Vec<HyperlinkRegion>,
        calls: RefCell<Vec<SheetViewport>>,
    }

    impl WorkbookHandle for FakeWorkbook {
        fn display_list(&self, viewport: SheetViewport) -> Result<DisplayList, String> {
            self.calls.borrow_mut().push(viewport);
            if viewport.width * viewport.height > self.max_area {
                return Err("viewport exceeds cell cap".to_owned());
            }
            Ok(DisplayList {
                width: viewport.width,
                height: viewport.height,
                commands: vec![serde_json::json!({ "rect": [viewport.x, viewport.y] })],
                grid: Some(self.grid.clone()),
                hyperlinks: self.hyperlinks.clone(),
            })
        }
    }

    fn sample_grid() -> GridMeta {
        GridMeta {
            start_row: 0,
            start_col: 0,
            row_indices: None,
            col_indices: None,
            row_offsets: vec![0.0, 20.0, 40.0, 60.0],
            col_offsets: vec![0.0, 50.0, 100.0, 150.0],
        }
    }

    #[test]
    fn draws_wider_viewport_whole_when_accepted_and_falls_back_to_viewport() {
        let wb = FakeWorkbook {
            max_area: 1_000_000.0,
            grid: sample_grid(),
            hyperlinks: Vec::new(),
            calls: RefCell::new(Vec::new()),
        };
        let viewport = SheetViewport {
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 100.0,
        };
        let wider = SheetViewport {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 200.0,
        };

        let frame = draw_frame(&wb, viewport, FrozenCounts::default(), Some(wider)).unwrap();
        assert_eq!(frame.viewport, wider);
        assert_eq!(frame.tiles.len(), 1);
        assert_eq!(frame.tiles[0].clip_x, 0.0);
        assert_eq!(frame.tiles[0].clip_y, 0.0);
        assert_eq!(wb.calls.borrow().as_slice(), &[wider]);

        // When wider exceeds cap but viewport fits, falls back to viewport whole.
        let tighter = FakeWorkbook {
            max_area: 25_000.0,
            grid: sample_grid(),
            hyperlinks: Vec::new(),
            calls: RefCell::new(Vec::new()),
        };
        let frame2 =
            draw_frame(&tighter, viewport, FrozenCounts::default(), Some(wider)).unwrap();
        assert_eq!(frame2.viewport, viewport);
        assert_eq!(frame2.tiles.len(), 1);
    }

    #[test]
    fn splits_oversized_viewport_into_overlapping_tiles_respecting_frozen_panes_and_clips_on_paint()
    {
        // Viewport 400x200 = 80_000 > max_area 40_000, so 1x1 fails and 2x2 tiles (max 258x128 = 33_024) succeed.
        // Frozen col=1 -> panes.width = 50, frozen row=1 -> panes.height = 20.
        let link = HyperlinkRegion {
            top: 0,
            left: 0,
            bottom: 0,
            right: 0,
            external_target: Some("https://example.com".to_owned()),
            location: None,
            tooltip: None,
        };
        let wb = FakeWorkbook {
            max_area: 40_000.0,
            grid: sample_grid(),
            hyperlinks: vec![link.clone()],
            calls: RefCell::new(Vec::new()),
        };
        let viewport = SheetViewport {
            x: 10.0,
            y: 20.0,
            width: 400.0,
            height: 200.0,
        };
        let frame = draw_frame(
            &wb,
            viewport,
            FrozenCounts { rows: 1, cols: 1 },
            None,
        )
        .expect("tiled frame succeeds");

        assert_eq!(frame.tiles.len(), 4);
        assert!(frame.list.commands.is_empty());
        assert_eq!(frame.list.hyperlinks.len(), 4);

        // Tile 0 (top-left) has no clip; tile 1 (top-right) starts at seam 200 and shifts back by seamOverlap + panes.width.
        assert_eq!(frame.tiles[0].x, 0.0);
        assert_eq!(frame.tiles[0].y, 0.0);
        assert_eq!(frame.tiles[0].clip_x, 0.0);
        assert_eq!(frame.tiles[0].clip_y, 0.0);

        assert_eq!(frame.tiles[1].clip_x, 200.0);
        assert_eq!(frame.tiles[1].clip_y, 0.0);
        assert_eq!(frame.tiles[1].x, 200.0 - 8.0 - 50.0);

        let mut ctx = RecordingPaintContext::new(800.0, 400.0, 7.0);
        let mut painted_at = Vec::new();
        paint_frame(
            &mut ctx,
            &frame,
            PaintFrameInput {
                ratio: 2.0,
                origin: SheetPoint { x: 4.0, y: 6.0 },
            },
            |_ctx, _list, ratio, at| {
                assert_eq!(ratio, 2.0);
                painted_at.push(at);
            },
        );
        assert_eq!(painted_at.len(), 4);
        assert_eq!(painted_at[0], SheetPoint { x: 4.0, y: 6.0 });
        assert_eq!(
            painted_at[1],
            SheetPoint {
                x: 4.0 + 142.0 * 2.0,
                y: 6.0
            }
        );

        // First tile paints directly without save/clip; remaining 3 tiles each clip from their rounded seam.
        let clips = ctx
            .ops
            .iter()
            .filter(|op| matches!(op, SheetPaintOp::Clip))
            .count();
        assert_eq!(clips, 3);
    }

    #[test]
    fn returns_none_when_even_max_split_tiles_exceed_engine_cap() {
        let wb = FakeWorkbook {
            max_area: 500.0,
            grid: sample_grid(),
            hyperlinks: Vec::new(),
            calls: RefCell::new(Vec::new()),
        };
        let viewport = SheetViewport {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 400.0,
        };
        assert!(draw_frame(&wb, viewport, FrozenCounts::default(), None).is_none());
    }
}
