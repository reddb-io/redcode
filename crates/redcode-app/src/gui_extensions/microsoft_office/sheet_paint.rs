//! 1:1 port of `packages/gui-extensions/src/microsoft-office/sheet-paint.ts`.
//!
//! Headless geometry and 2D drawing commands for Excel-style spreadsheet cells,
//! frozen panes, column/row headers, and selection overlays.

use super::sheet_cells::{CellRange, column_name};
use super::sheet_protocol::{
    GridMeta, SheetBitmap, SheetFrame, SheetFrameRequest, SheetPoint, SheetSize,
};
use serde::{Deserialize, Serialize};

/// Excel's light headers and green selection. The sheet keeps them on its white paper in every theme.
struct SheetColours {
    header: &'static str,
    label: &'static str,
    line: &'static str,
    edge: &'static str,
    corner: &'static str,
    selected_header: &'static str,
    selected_label: &'static str,
    accent: &'static str,
    selection: &'static str,
}

const COLOURS: SheetColours = SheetColours {
    header: "#f5f5f5",
    label: "#5c5c5c",
    line: "#d4d4d4",
    edge: "#bdbdbd",
    corner: "#c8c8c8",
    selected_header: "#d3ecdd",
    selected_label: "#185c37",
    accent: "#217346",
    selection: "rgba(33, 115, 70, 0.12)",
};

const FONT: &str = "11px ui-sans-serif, system-ui, sans-serif";

/// The height of the column headers, in CSS pixels.
pub const HEADER_HEIGHT: f64 = 20.0;

/// The sizes of the header strips, in CSS pixels: the row headers' width and the column headers' height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Headers {
    pub width: f64,
    pub height: f64,
}

/// Counts of frozen rows and columns on a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenCounts {
    pub rows: usize,
    pub cols: usize,
}

/// A frame from the workbook worker and the request it answers, which says where its cells sit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Painted {
    pub request: SheetFrameRequest,
    pub frame: SheetFrame,
}

/// Bounding box of a cell range in a frame's CSS pixel space (matching `@betteroffice/xlsx/headless`'s `rangeRect`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RangeRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Input parameters for [`paint_cells`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintCellsInput {
    pub ratio: f64,
    pub headers: Headers,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Input parameters for [`paint_headers`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintHeadersInput<'a> {
    pub grid: &'a GridMeta,
    pub ratio: f64,
    pub headers: Headers,
    pub width: f64,
    pub height: f64,
    pub selected: Option<CellRange>,
}

/// Input parameters for [`paint_selection`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintSelectionInput<'a> {
    pub grid: &'a GridMeta,
    pub ratio: f64,
    pub headers: Headers,
    pub width: f64,
    pub height: f64,
    pub range: CellRange,
    pub active: CellRange,
}

/// Horizontal text alignment for [`SheetPaintContext::set_text_align`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Vertical text baseline for [`SheetPaintContext::set_text_baseline`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextBaseline {
    Top,
    Middle,
    Alphabetic,
    Bottom,
}

/// Headless 2D canvas abstraction mirroring the `CanvasRenderingContext2D` surface used by `sheet-paint.ts`.
pub trait SheetPaintContext {
    fn canvas_size(&self) -> (f64, f64);
    fn save(&mut self);
    fn restore(&mut self);
    fn set_transform(&mut self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64);
    fn clear_rect(&mut self, x: f64, y: f64, width: f64, height: f64);
    fn begin_path(&mut self);
    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64);
    fn move_to(&mut self, x: f64, y: f64);
    fn line_to(&mut self, x: f64, y: f64);
    fn close_path(&mut self);
    fn clip(&mut self);
    fn fill(&mut self);
    fn fill_even_odd(&mut self);
    fn fill_rect(&mut self, x: f64, y: f64, width: f64, height: f64);
    fn stroke(&mut self);
    fn stroke_rect(&mut self, x: f64, y: f64, width: f64, height: f64);
    fn draw_image(&mut self, bitmap: &SheetBitmap, x: f64, y: f64, width: f64, height: f64);
    fn set_fill_style(&mut self, style: &str);
    fn set_stroke_style(&mut self, style: &str);
    fn set_line_width(&mut self, width: f64);
    fn set_font(&mut self, font: &str);
    fn set_text_align(&mut self, align: TextAlign);
    fn set_text_baseline(&mut self, baseline: TextBaseline);
    fn measure_text_width(&self, text: &str) -> f64;
    fn fill_text(&mut self, text: &str, x: f64, y: f64);
}

/// Recorded headless paint operation emitted by [`RecordingPaintContext`].
#[derive(Clone, Debug, PartialEq)]
pub enum SheetPaintOp {
    Save,
    Restore,
    SetTransform([f64; 6]),
    ClearRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    BeginPath,
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    MoveTo {
        x: f64,
        y: f64,
    },
    LineTo {
        x: f64,
        y: f64,
    },
    ClosePath,
    Clip,
    Fill,
    FillEvenOdd,
    FillRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        style: String,
    },
    Stroke {
        style: String,
        line_width: f64,
    },
    StrokeRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        style: String,
        line_width: f64,
    },
    DrawImage {
        bitmap_width: u32,
        bitmap_height: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    FillText {
        text: String,
        x: f64,
        y: f64,
        style: String,
        font: String,
        align: TextAlign,
        baseline: TextBaseline,
    },
}

/// In-memory [`SheetPaintContext`] that records paint commands for inspection or forwarding.
#[derive(Clone, Debug)]
pub struct RecordingPaintContext {
    pub canvas_width: f64,
    pub canvas_height: f64,
    pub char_width: f64,
    pub fill_style: String,
    pub stroke_style: String,
    pub line_width: f64,
    pub font: String,
    pub text_align: TextAlign,
    pub text_baseline: TextBaseline,
    pub ops: Vec<SheetPaintOp>,
}

impl RecordingPaintContext {
    pub fn new(canvas_width: f64, canvas_height: f64, char_width: f64) -> Self {
        Self {
            canvas_width,
            canvas_height,
            char_width,
            fill_style: String::new(),
            stroke_style: String::new(),
            line_width: 1.0,
            font: String::new(),
            text_align: TextAlign::Left,
            text_baseline: TextBaseline::Alphabetic,
            ops: Vec::new(),
        }
    }
}

impl SheetPaintContext for RecordingPaintContext {
    fn canvas_size(&self) -> (f64, f64) {
        (self.canvas_width, self.canvas_height)
    }

    fn save(&mut self) {
        self.ops.push(SheetPaintOp::Save);
    }

    fn restore(&mut self) {
        self.ops.push(SheetPaintOp::Restore);
    }

    fn set_transform(&mut self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) {
        self.ops.push(SheetPaintOp::SetTransform([a, b, c, d, e, f]));
    }

    fn clear_rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.ops.push(SheetPaintOp::ClearRect {
            x,
            y,
            width,
            height,
        });
    }

    fn begin_path(&mut self) {
        self.ops.push(SheetPaintOp::BeginPath);
    }

    fn rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.ops.push(SheetPaintOp::Rect {
            x,
            y,
            width,
            height,
        });
    }

    fn move_to(&mut self, x: f64, y: f64) {
        self.ops.push(SheetPaintOp::MoveTo { x, y });
    }

    fn line_to(&mut self, x: f64, y: f64) {
        self.ops.push(SheetPaintOp::LineTo { x, y });
    }

    fn close_path(&mut self) {
        self.ops.push(SheetPaintOp::ClosePath);
    }

    fn clip(&mut self) {
        self.ops.push(SheetPaintOp::Clip);
    }

    fn fill(&mut self) {
        self.ops.push(SheetPaintOp::Fill);
    }

    fn fill_even_odd(&mut self) {
        self.ops.push(SheetPaintOp::FillEvenOdd);
    }

    fn fill_rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.ops.push(SheetPaintOp::FillRect {
            x,
            y,
            width,
            height,
            style: self.fill_style.clone(),
        });
    }

    fn stroke(&mut self) {
        self.ops.push(SheetPaintOp::Stroke {
            style: self.stroke_style.clone(),
            line_width: self.line_width,
        });
    }

    fn stroke_rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.ops.push(SheetPaintOp::StrokeRect {
            x,
            y,
            width,
            height,
            style: self.stroke_style.clone(),
            line_width: self.line_width,
        });
    }

    fn draw_image(&mut self, bitmap: &SheetBitmap, x: f64, y: f64, width: f64, height: f64) {
        self.ops.push(SheetPaintOp::DrawImage {
            bitmap_width: bitmap.width,
            bitmap_height: bitmap.height,
            x,
            y,
            width,
            height,
        });
    }

    fn set_fill_style(&mut self, style: &str) {
        self.fill_style = style.to_owned();
    }

    fn set_stroke_style(&mut self, style: &str) {
        self.stroke_style = style.to_owned();
    }

    fn set_line_width(&mut self, width: f64) {
        self.line_width = width;
    }

    fn set_font(&mut self, font: &str) {
        self.font = font.to_owned();
    }

    fn set_text_align(&mut self, align: TextAlign) {
        self.text_align = align;
    }

    fn set_text_baseline(&mut self, baseline: TextBaseline) {
        self.text_baseline = baseline;
    }

    fn measure_text_width(&self, text: &str) -> f64 {
        text.chars().count() as f64 * self.char_width
    }

    fn fill_text(&mut self, text: &str, x: f64, y: f64) {
        self.ops.push(SheetPaintOp::FillText {
            text: text.to_owned(),
            x,
            y,
            style: self.fill_style.clone(),
            font: self.font.clone(),
            align: self.text_align,
            baseline: self.text_baseline,
        });
    }
}

/// JavaScript `Math.round(x)` semantics (ties round toward +infinity).
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The sheet row or column at a position in a frame's grid: its indices when tracks are skipped, else consecutive.
pub fn track_index(start: usize, indices: Option<&[usize]>, position: usize) -> usize {
    indices
        .and_then(|list| list.get(position).copied())
        .unwrap_or(start + position)
}

/// The frozen panes' size in a frame: the offset of the first track past them.
/// Without panes, the first track can start before the frame, part of it scrolled away.
pub fn frozen_size(grid: Option<&GridMeta>, frozen: FrozenCounts) -> SheetSize {
    let Some(grid) = grid else {
        return SheetSize {
            width: 0.0,
            height: 0.0,
        };
    };

    let pane = |offsets: &[f64], start: usize, indices: Option<&[usize]>, count: usize| -> f64 {
        if count == 0 || offsets.is_empty() {
            return 0.0;
        }
        let last = offsets.len() - 1;
        let first = (0..offsets.len())
            .find(|&position| position == last || track_index(start, indices, position) >= count);
        first
            .and_then(|pos| offsets.get(pos).copied())
            .unwrap_or(0.0)
            .max(0.0)
    };

    SheetSize {
        width: pane(
            &grid.col_offsets,
            grid.start_col,
            grid.col_indices.as_deref(),
            frozen.cols,
        ),
        height: pane(
            &grid.row_offsets,
            grid.start_row,
            grid.row_indices.as_deref(),
            frozen.rows,
        ),
    }
}

/// Computes the CSS-pixel bounding box of `range` within `grid`, matching `@betteroffice/xlsx/headless`'s `rangeRect`.
pub fn range_rect(grid: &GridMeta, range: CellRange) -> Option<RangeRect> {
    let col_count = grid.col_offsets.len().checked_sub(1)?;
    let row_count = grid.row_offsets.len().checked_sub(1)?;
    if col_count == 0 || row_count == 0 {
        return None;
    }

    let span =
        |start: usize, indices: Option<&[usize]>, count: usize, lo: usize, hi: usize| -> Option<(usize, usize)> {
            let mut first: Option<usize> = None;
            let mut last: usize = 0;
            for position in 0..count {
                let track = track_index(start, indices, position);
                if track < lo {
                    continue;
                }
                if track > hi {
                    break;
                }
                if first.is_none() {
                    first = Some(position);
                }
                last = position;
            }
            first.map(|f| (f, last))
        };

    let (c0, c1) = span(
        grid.start_col,
        grid.col_indices.as_deref(),
        col_count,
        range.left,
        range.right,
    )?;
    let (r0, r1) = span(
        grid.start_row,
        grid.row_indices.as_deref(),
        row_count,
        range.top,
        range.bottom,
    )?;

    Some(RangeRect {
        x: grid.col_offsets[c0],
        y: grid.row_offsets[r0],
        w: grid.col_offsets[c1 + 1] - grid.col_offsets[c0],
        h: grid.row_offsets[r1 + 1] - grid.row_offsets[r0],
    })
}

/// Draws a frame's cells beside the headers at the current scroll position.
///
/// A frame painted at another position, as one is while the next renders, moves with the scroll:
/// the frozen panes stay put and the cells past them shift, leaving the paper where the frame has no cells yet.
pub fn paint_cells(context: &mut dyn SheetPaintContext, painted: &Painted, input: PaintCellsInput) {
    let request = &painted.request;
    let bitmap = &painted.frame.bitmap;
    let panes = painted.frame.frozen;
    let ratio = input.ratio;
    let scale = ratio / request.ratio;
    let origin_x = input.headers.width * ratio;
    let origin_y = input.headers.height * ratio;

    struct Strip {
        start: f64,
        end: f64,
        shift: f64,
    }

    // Each side splits at the frozen panes: the panes stay put, the cells past them follow the scroll.
    let columns = [
        Strip {
            start: 0.0,
            end: panes.width.min(input.width),
            shift: 0.0,
        },
        Strip {
            start: panes.width,
            end: input.width,
            shift: painted.frame.viewport.x - input.x,
        },
    ];

    let rows = [
        Strip {
            start: 0.0,
            end: panes.height.min(input.height),
            shift: 0.0,
        },
        Strip {
            start: panes.height,
            end: input.height,
            shift: painted.frame.viewport.y - input.y,
        },
    ];

    // The whole canvas clears, headers included: their edges cover part of a device pixel,
    // which would darken with every paint drawn over the last.
    let (canvas_w, canvas_h) = context.canvas_size();
    context.save();
    context.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    context.clear_rect(0.0, 0.0, canvas_w, canvas_h);

    for row in &rows {
        for column in &columns {
            if row.end <= row.start || column.end <= column.start {
                continue;
            }

            let left = js_round(origin_x + column.start * ratio);
            let top = js_round(origin_y + row.start * ratio);

            context.save();
            context.begin_path();
            context.rect(
                left,
                top,
                js_round(origin_x + column.end * ratio) - left,
                js_round(origin_y + row.end * ratio) - top,
            );
            context.clip();
            // Whole device pixels, so a frame at its own position lands exactly where the worker painted its cells.
            context.draw_image(
                bitmap,
                js_round(origin_x + column.shift * ratio - request.offset.x * scale),
                js_round(origin_y + row.shift * ratio - request.offset.y * scale),
                bitmap.width as f64 * scale,
                bitmap.height as f64 * scale,
            );
            context.restore();
        }
    }

    context.restore();
}

/// A frame's grid at another scroll position, moved as [`paint_cells`] moves its cells:
/// the tracks past the frozen panes shift by `shift`, and never under the panes,
/// so headers, selection and hit tests follow the cells on screen.
pub fn shift_grid(
    grid: &GridMeta,
    frozen: FrozenCounts,
    panes: SheetSize,
    shift: SheetPoint,
) -> GridMeta {
    if shift.x == 0.0 && shift.y == 0.0 {
        return grid.clone();
    }

    let axis = |offsets: &[f64],
                start: usize,
                indices: Option<&[usize]>,
                count: usize,
                edge: f64,
                by: f64|
     -> Vec<f64> {
        if count == 0 {
            return offsets.iter().map(|&offset| offset + by).collect();
        }

        // The offsets up to the panes' far edge belong to the panes; without panes, every track moves.
        let fixed = (0..offsets.len())
            .find(|&position| track_index(start, indices, position) >= count);

        offsets
            .iter()
            .enumerate()
            .map(|(position, &offset)| match fixed {
                None => offset,
                Some(fixed_pos) if position <= fixed_pos => offset,
                Some(_) => (offset + by).max(edge),
            })
            .collect()
    };

    GridMeta {
        start_row: grid.start_row,
        start_col: grid.start_col,
        row_indices: grid.row_indices.clone(),
        col_indices: grid.col_indices.clone(),
        col_offsets: axis(
            &grid.col_offsets,
            grid.start_col,
            grid.col_indices.as_deref(),
            frozen.cols,
            panes.width,
            shift.x,
        ),
        row_offsets: axis(
            &grid.row_offsets,
            grid.start_row,
            grid.row_indices.as_deref(),
            frozen.rows,
            panes.height,
            shift.y,
        ),
    }
}

/// The width of the row headers that fits row numbers up to `rows`, as Excel widens them for longer numbers.
pub fn row_header_width(context: &mut dyn SheetPaintContext, rows: usize) -> f64 {
    context.set_font(FONT);
    (context.measure_text_width(&rows.to_string()).ceil() + 12.0).max(28.0)
}

/// Draws the column letters and row numbers of a frame's tracks, frozen panes first, along the top and left edges.
/// Hidden tracks have no width in the grid, so they get no header.
pub fn paint_headers(context: &mut dyn SheetPaintContext, input: PaintHeadersInput<'_>) {
    let grid = input.grid;
    let headers = input.headers;
    let selected = input.selected;

    context.save();
    context.set_transform(input.ratio, 0.0, 0.0, input.ratio, 0.0, 0.0);
    context.set_fill_style(COLOURS.header);
    context.fill_rect(0.0, 0.0, input.width, headers.height);
    context.fill_rect(0.0, 0.0, headers.width, input.height);
    context.set_font(FONT);
    context.set_text_align(TextAlign::Center);
    context.set_text_baseline(TextBaseline::Middle);

    for (position, pair) in grid.col_offsets.windows(2).enumerate() {
        let offset = pair[0];
        let index = track_index(grid.start_col, grid.col_indices.as_deref(), position);
        let label = column_name(index);

        paint_header(
            context,
            HeaderSpec {
                x: headers.width + offset,
                y: 0.0,
                width: pair[1] - offset,
                height: headers.height,
                label: &label,
                selected: selected.is_some_and(|s| index >= s.left && index <= s.right),
                clip_x: Some(headers.width),
                clip_y: None,
                clip_width: Some(input.width - headers.width),
                clip_height: None,
            },
        );
    }

    for (position, pair) in grid.row_offsets.windows(2).enumerate() {
        let offset = pair[0];
        let index = track_index(grid.start_row, grid.row_indices.as_deref(), position);
        let label = (index + 1).to_string();

        paint_header(
            context,
            HeaderSpec {
                x: 0.0,
                y: headers.height + offset,
                width: headers.width,
                height: pair[1] - offset,
                label: &label,
                selected: selected.is_some_and(|s| index >= s.top && index <= s.bottom),
                clip_x: None,
                clip_y: Some(headers.height),
                clip_width: None,
                clip_height: Some(input.height - headers.height),
            },
        );
    }

    line(
        context,
        COLOURS.edge,
        0.0,
        headers.height,
        input.width,
        headers.height,
    );
    line(
        context,
        COLOURS.edge,
        headers.width,
        0.0,
        headers.width,
        input.height,
    );

    // Excel's select-all corner: a small triangle pointing at the cells.
    context.set_fill_style(COLOURS.corner);
    context.begin_path();
    context.move_to(headers.width - 4.0, headers.height - 12.0);
    context.line_to(headers.width - 4.0, headers.height - 4.0);
    context.line_to(headers.width - 12.0, headers.height - 4.0);
    context.close_path();
    context.fill();
    context.restore();
}

/// Outlines the selected range and tints it, leaving its active cell clear, in the cells beside the headers.
pub fn paint_selection(context: &mut dyn SheetPaintContext, input: PaintSelectionInput<'_>) {
    let Some(range) = range_rect(input.grid, input.range) else {
        return;
    };

    let active = range_rect(input.grid, input.active);

    context.save();
    context.set_transform(
        input.ratio,
        0.0,
        0.0,
        input.ratio,
        input.headers.width * input.ratio,
        input.headers.height * input.ratio,
    );
    context.begin_path();
    context.rect(0.0, 0.0, input.width, input.height);
    context.clip();

    if !same_rect(range, active) {
        context.begin_path();
        context.rect(range.x, range.y, range.w, range.h);

        if let Some(active_rect) = active {
            context.rect(active_rect.x, active_rect.y, active_rect.w, active_rect.h);
        }

        context.set_fill_style(COLOURS.selection);
        context.fill_even_odd();
    }

    context.set_stroke_style(COLOURS.accent);
    context.set_line_width(2.0);
    context.stroke_rect(range.x, range.y, range.w, range.h);
    context.restore();
}

struct HeaderSpec<'a> {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    label: &'a str,
    selected: bool,
    clip_x: Option<f64>,
    clip_y: Option<f64>,
    clip_width: Option<f64>,
    clip_height: Option<f64>,
}

fn paint_header(context: &mut dyn SheetPaintContext, header: HeaderSpec<'_>) {
    if header.width <= 0.0 || header.height <= 0.0 {
        return;
    }

    let columns = header.y == 0.0;

    context.save();
    context.begin_path();
    context.rect(
        header.clip_x.unwrap_or(header.x),
        header.clip_y.unwrap_or(header.y),
        header.clip_width.unwrap_or(header.width),
        header.clip_height.unwrap_or(header.height),
    );
    context.clip();

    // A selected header is tinted, with a bar on the edge that meets the cells.
    if header.selected {
        context.set_fill_style(COLOURS.selected_header);
        context.fill_rect(header.x, header.y, header.width, header.height);
        context.set_fill_style(COLOURS.accent);
        context.fill_rect(
            if columns {
                header.x
            } else {
                header.x + header.width - 2.0
            },
            if columns {
                header.y + header.height - 2.0
            } else {
                header.y
            },
            if columns { header.width } else { 2.0 },
            if columns { 2.0 } else { header.height },
        );
    }

    // A track too small for its label shows none, rather than labels piled over each other.
    let fits = if columns {
        context.measure_text_width(header.label) + 2.0 <= header.width
    } else {
        header.height >= 9.0
    };
    if fits {
        context.set_fill_style(if header.selected {
            COLOURS.selected_label
        } else {
            COLOURS.label
        });
        context.fill_text(
            header.label,
            header.x + header.width / 2.0,
            header.y + header.height / 2.0 + 0.5,
        );
    }

    context.restore();

    // The line after the header, where the gridline between its cells and the next ones meets it.
    let x = if columns {
        header.x + header.width
    } else {
        header.x
    };
    let y = if columns {
        header.y
    } else {
        header.y + header.height
    };

    line(
        context,
        COLOURS.line,
        x,
        y,
        if columns { x } else { x + header.width },
        if columns { y + header.height } else { y },
    );
}

/// A one-pixel line centred on its coordinates, as the display list draws gridlines, so the two meet.
fn line(
    context: &mut dyn SheetPaintContext,
    colour: &str,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
) {
    context.set_stroke_style(colour);
    context.set_line_width(1.0);
    context.begin_path();
    context.move_to(x1, y1);
    context.line_to(x2, y2);
    context.stroke();
}

fn same_rect(a: RangeRect, b: Option<RangeRect>) -> bool {
    b.is_some_and(|b| a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::microsoft_office::sheet_protocol::SheetViewport;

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
    fn track_index_prefers_explicit_indices_and_falls_back_to_consecutive() {
        assert_eq!(track_index(5, None, 2), 7);
        assert_eq!(track_index(5, Some(&[0, 1, 8]), 2), 8);
        assert_eq!(track_index(5, Some(&[0, 1]), 2), 7);
    }

    #[test]
    fn frozen_size_finds_first_track_past_frozen_panes_and_clamps_non_negative() {
        assert_eq!(
            frozen_size(None, FrozenCounts { rows: 2, cols: 1 }),
            SheetSize {
                width: 0.0,
                height: 0.0
            }
        );

        let grid = GridMeta {
            start_row: 0,
            start_col: 0,
            row_indices: Some(vec![0, 1, 5, 6]),
            col_indices: Some(vec![0, 4, 5]),
            row_offsets: vec![0.0, 20.0, 40.0, 60.0, 80.0],
            col_offsets: vec![-10.0, 50.0, 110.0, 170.0],
        };

        assert_eq!(
            frozen_size(Some(&grid), FrozenCounts { rows: 2, cols: 1 }),
            SheetSize {
                width: 50.0,
                height: 40.0
            }
        );
        // Zero frozen tracks -> zero size even if offsets are positive
        assert_eq!(
            frozen_size(Some(&grid), FrozenCounts { rows: 0, cols: 0 }),
            SheetSize {
                width: 0.0,
                height: 0.0
            }
        );
        // When frozen count exceeds all tracks, clamps to last offset
        assert_eq!(
            frozen_size(Some(&grid), FrozenCounts { rows: 99, cols: 99 }),
            SheetSize {
                width: 170.0,
                height: 80.0
            }
        );
    }

    #[test]
    fn shift_grid_keeps_frozen_panes_fixed_and_clamps_scrolled_tracks_at_pane_edge() {
        let grid = GridMeta {
            start_row: 0,
            start_col: 0,
            row_indices: Some(vec![0, 5, 6]),
            col_indices: Some(vec![0, 3, 4]),
            row_offsets: vec![0.0, 20.0, 40.0, 60.0],
            col_offsets: vec![0.0, 50.0, 100.0, 150.0],
        };

        // Zero shift returns grid unchanged
        assert_eq!(
            shift_grid(
                &grid,
                FrozenCounts { rows: 1, cols: 1 },
                SheetSize {
                    width: 50.0,
                    height: 20.0
                },
                SheetPoint { x: 0.0, y: 0.0 },
            ),
            grid
        );

        // Scrolling left/up clamps non-frozen offsets at the pane edge
        let shifted = shift_grid(
            &grid,
            FrozenCounts { rows: 1, cols: 1 },
            SheetSize {
                width: 50.0,
                height: 20.0
            },
            SheetPoint { x: -80.0, y: -30.0 },
        );
        assert_eq!(shifted.col_offsets, vec![0.0, 50.0, 50.0, 70.0]);
        assert_eq!(shifted.row_offsets, vec![0.0, 20.0, 20.0, 30.0]);

        // Without frozen panes every offset shifts freely, even below 0
        let free = shift_grid(
            &grid,
            FrozenCounts { rows: 0, cols: 0 },
            SheetSize {
                width: 0.0,
                height: 0.0
            },
            SheetPoint { x: -15.0, y: 10.0 },
        );
        assert_eq!(free.col_offsets, vec![-15.0, 35.0, 85.0, 135.0]);
        assert_eq!(free.row_offsets, vec![10.0, 30.0, 50.0, 70.0]);
    }

    #[test]
    fn row_header_width_enforces_minimum_and_widens_for_large_row_numbers() {
        let mut ctx = RecordingPaintContext::new(400.0, 300.0, 6.5);
        assert_eq!(row_header_width(&mut ctx, 9), 28.0);
        assert_eq!(ctx.font, FONT);
        // "100000" is 6 chars * 6.5 = 39.0 -> ceil 39 + 12 = 51
        assert_eq!(row_header_width(&mut ctx, 100_000), 51.0);
    }

    #[test]
    fn paint_cells_splits_frozen_panes_from_scrolling_cells() {
        let painted = Painted {
            request: SheetFrameRequest {
                sheet: 0,
                x: 100.0,
                y: 200.0,
                width: 300.0,
                height: 200.0,
                ratio: 2.0,
                offset: SheetPoint { x: 2.0, y: 4.0 },
                wider: None,
            },
            frame: SheetFrame {
                bitmap: SheetBitmap {
                    width: 600,
                    height: 400,
                    pixels: Vec::new(),
                },
                viewport: SheetViewport {
                    x: 100.0,
                    y: 200.0,
                    width: 300.0,
                    height: 200.0,
                },
                grid: None,
                hyperlinks: Vec::new(),
                frozen: SheetSize {
                    width: 50.0,
                    height: 20.0,
                },
                end: None,
            },
        };

        let mut ctx = RecordingPaintContext::new(700.0, 500.0, 6.0);
        paint_cells(
            &mut ctx,
            &painted,
            PaintCellsInput {
                ratio: 2.0,
                headers: Headers {
                    width: 30.0,
                    height: HEADER_HEIGHT,
                },
                x: 110.0,
                y: 205.0,
                width: 300.0,
                height: 200.0,
            },
        );

        let draws: Vec<(f64, f64, f64, f64)> = ctx
            .ops
            .iter()
            .filter_map(|op| match *op {
                SheetPaintOp::DrawImage {
                    x,
                    y,
                    width,
                    height,
                    ..
                } => Some((x, y, width, height)),
                _ => None,
            })
            .collect();
        // 2x2 quadrants: top-left frozen, top-right col-shifted, bottom-left row-shifted, bottom-right both-shifted
        assert_eq!(draws.len(), 4);
        assert_eq!(draws[0], (58.0, 36.0, 600.0, 400.0));
        assert_eq!(draws[1], (38.0, 36.0, 600.0, 400.0));
        assert_eq!(draws[2], (58.0, 26.0, 600.0, 400.0));
        assert_eq!(draws[3], (38.0, 26.0, 600.0, 400.0));
    }

    #[test]
    fn paint_headers_draws_labels_selection_tint_and_skips_too_narrow_headers() {
        let mut grid = sample_grid();
        // Make column C very narrow (2px) so its label is skipped, and row 3 tiny (6px) so its label is skipped
        grid.col_offsets = vec![0.0, 50.0, 100.0, 102.0];
        grid.row_offsets = vec![0.0, 20.0, 40.0, 46.0];

        let mut ctx = RecordingPaintContext::new(400.0, 300.0, 6.0);
        paint_headers(
            &mut ctx,
            PaintHeadersInput {
                grid: &grid,
                ratio: 1.0,
                headers: Headers {
                    width: 30.0,
                    height: HEADER_HEIGHT,
                },
                width: 200.0,
                height: 120.0,
                selected: Some(CellRange {
                    top: 1,
                    left: 1,
                    bottom: 1,
                    right: 1,
                }),
            },
        );

        let labels: Vec<(String, String)> = ctx
            .ops
            .iter()
            .filter_map(|op| match op {
                SheetPaintOp::FillText { text, style, .. } => Some((text.clone(), style.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                ("A".to_owned(), COLOURS.label.to_owned()),
                ("B".to_owned(), COLOURS.selected_label.to_owned()),
                ("1".to_owned(), COLOURS.label.to_owned()),
                ("2".to_owned(), COLOURS.selected_label.to_owned()),
            ]
        );
    }

    #[test]
    fn paint_selection_skips_tint_for_single_active_cell_and_tints_multi_cell_range() {
        let grid = sample_grid();
        let headers = Headers {
            width: 30.0,
            height: HEADER_HEIGHT,
        };
        let single = CellRange {
            top: 0,
            left: 0,
            bottom: 0,
            right: 0,
        };

        let mut single_ctx = RecordingPaintContext::new(400.0, 300.0, 6.0);
        paint_selection(
            &mut single_ctx,
            PaintSelectionInput {
                grid: &grid,
                ratio: 1.0,
                headers,
                width: 200.0,
                height: 120.0,
                range: single,
                active: single,
            },
        );
        assert!(!single_ctx
            .ops
            .iter()
            .any(|op| matches!(op, SheetPaintOp::FillEvenOdd)));
        assert!(single_ctx.ops.iter().any(|op| {
            matches!(
                op,
                SheetPaintOp::StrokeRect {
                    x,
                    y,
                    width,
                    height,
                    line_width,
                    ..
                } if *x == 0.0
                    && *y == 0.0
                    && *width == 50.0
                    && *height == 20.0
                    && *line_width == 2.0
            )
        }));

        let multi = CellRange {
            top: 0,
            left: 0,
            bottom: 1,
            right: 1,
        };
        let mut multi_ctx = RecordingPaintContext::new(400.0, 300.0, 6.0);
        paint_selection(
            &mut multi_ctx,
            PaintSelectionInput {
                grid: &grid,
                ratio: 1.0,
                headers,
                width: 200.0,
                height: 120.0,
                range: multi,
                active: single,
            },
        );
        assert!(multi_ctx
            .ops
            .iter()
            .any(|op| matches!(op, SheetPaintOp::FillEvenOdd)));
        assert!(multi_ctx.ops.iter().any(|op| {
            matches!(
                op,
                SheetPaintOp::StrokeRect {
                    x,
                    y,
                    width,
                    height,
                    line_width,
                    ..
                } if *x == 0.0
                    && *y == 0.0
                    && *width == 100.0
                    && *height == 40.0
                    && *line_width == 2.0
            )
        }));
    }
}
