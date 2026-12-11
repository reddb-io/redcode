//! 1:1 headless port of `packages/session-ui/src/pierre/file-find.ts`.
//!
//! Pure find-in-file state machine, multi-host shortcut registry, case-insensitive text-column
//! range scanner, highlight/overlay projection, and find-bar positioning math. DOM/GPUI rendering
//! is owned by the host layer (Rule 6).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindMode {
    Highlights,
    #[default]
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindDirection {
    Forward = 1,
    Backward = -1,
}

impl FindDirection {
    pub fn from_delta(dir: i8) -> Option<Self> {
        match dir {
            1 => Some(Self::Forward),
            -1 => Some(Self::Backward),
            _ => None,
        }
    }

    pub fn as_delta(self) -> isize {
        match self {
            Self::Forward => 1,
            Self::Backward => -1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindBarPosition {
    pub top: i32,
    pub right: i32,
}

impl Default for FindBarPosition {
    fn default() -> Self {
        Self { top: 8, right: 8 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FindRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl FindRect {
    pub fn right(self) -> f64 {
        self.left + self.width
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayMark {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub active: bool,
}

/// A column (line or diff side) split into sequential text nodes, mirroring the DOM TreeWalker
/// input to `scan(root, value)` in `file-find.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextColumn {
    pub id: String,
    pub nodes: Vec<String>,
}

/// Endpoint inside a `TextColumn`: `(node_index, utf16_offset_within_node)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPoint {
    pub node_index: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindRange {
    pub column_index: usize,
    pub start: TextPoint,
    pub end: TextPoint,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindHighlights {
    pub current: Option<FindRange>,
    pub rest: Vec<FindRange>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApplyFindOptions {
    pub reset: bool,
    pub scroll: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalKeyEvent {
    pub key: String,
    pub meta_key: bool,
    pub ctrl_key: bool,
    pub shift_key: bool,
    pub default_prevented: bool,
    pub target_editable: bool,
    pub active_element_host_id: Option<String>,
    pub target_host_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyHandleOutcome {
    pub default_prevented: bool,
    pub propagation_stopped: bool,
}

/// Host contract mirroring `export type FindHost` in `packages/session-ui/src/pierre/file-find.ts`.
pub trait FindHost {
    fn id(&self) -> &str;
    fn is_connected(&self) -> bool;
    fn open(&mut self);
    fn close(&mut self);
    fn next(&mut self, dir: FindDirection);
    fn is_open(&self) -> bool;
}

/// Mirrors `isEditable(node)` from `file-find.ts`.
pub fn is_editable_target(
    tag_name: &str,
    content_editable: bool,
    prevent_autofocus_ancestor: bool,
) -> bool {
    if prevent_autofocus_ancestor || content_editable {
        return true;
    }
    matches!(tag_name, "INPUT" | "TEXTAREA" | "SELECT" | "BUTTON")
}

/// Computes floating find-bar offsets matching `positionBar` in `file-find.ts`.
pub fn compute_bar_position(
    container_rect: FindRect,
    viewport_width: f64,
    session_title_height: Option<f64>,
) -> FindBarPosition {
    let header = match session_title_height {
        Some(h) if h.is_finite() => h,
        _ => 0.0,
    };
    FindBarPosition {
        top: (container_rect.top.round() + header - 4.0) as i32,
        right: (viewport_width - container_rect.right()).round() as i32 + 8,
    }
}

/// Computes overlay highlight rectangles relative to `wrapper_rect`, matching `renderOverlay`.
pub fn compute_overlay_marks(
    wrapper_rect: FindRect,
    range_rects: &[Vec<FindRect>],
    current_index: usize,
) -> Vec<OverlayMark> {
    let mut marks = Vec::new();
    for (i, rects) in range_rects.iter().enumerate() {
        let active = i == current_index;
        for rect in rects {
            if rect.width == 0.0 || rect.height == 0.0 {
                continue;
            }
            marks.push(OverlayMark {
                left: (rect.left - wrapper_rect.left).round() as i32,
                top: (rect.top - wrapper_rect.top).round() as i32,
                width: rect.width.round() as i32,
                height: rect.height.round() as i32,
                active,
            });
        }
    }
    marks
}

/// Case-insensitive non-overlapping scan across text columns using binary search to map
/// concatenated offsets back to `(node_index, offset)`, matching `scan(root, value)`.
pub fn scan_columns(columns: &[TextColumn], value: &str) -> Vec<FindRange> {
    if value.is_empty() {
        return Vec::new();
    }
    let needle: Vec<u16> = value.to_lowercase().encode_utf16().collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_len = needle.len();
    let mut ranges = Vec::new();

    for (column_index, col) in columns.iter().enumerate() {
        if col.nodes.is_empty() {
            continue;
        }
        let mut text = String::new();
        let mut ends = Vec::with_capacity(col.nodes.len());
        let mut pos = 0usize;
        for node in &col.nodes {
            pos += node.encode_utf16().count();
            ends.push(pos);
            text.push_str(node);
        }
        if text.is_empty() || ends.is_empty() {
            continue;
        }

        let hay: Vec<u16> = text.to_lowercase().encode_utf16().collect();
        if hay.len() < needle_len {
            continue;
        }

        let max_offset = *ends.last().unwrap_or(&0);
        let locate = |offset: usize| -> TextPoint {
            let clamped = offset.min(max_offset);
            let mut lo = 0usize;
            let mut hi = ends.len() - 1;
            while lo < hi {
                let mid = (lo + hi) >> 1;
                if ends[mid] >= clamped {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            let prev = if lo == 0 { 0 } else { ends[lo - 1] };
            TextPoint {
                node_index: lo,
                offset: clamped.saturating_sub(prev),
            }
        };

        let mut at = 0usize;
        while at + needle_len <= hay.len() {
            if let Some(rel) = find_subslice(&hay[at..], &needle) {
                let found = at + rel;
                let start = locate(found);
                let end = locate(found + needle_len);
                ranges.push(FindRange {
                    column_index,
                    start,
                    end,
                });
                at = found + needle_len;
            } else {
                break;
            }
        }
    }

    ranges
}

fn find_subslice(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub type GetColumnsFn = Arc<dyn Fn() -> Option<Vec<TextColumn>> + Send + Sync>;
pub type ScrollToRangeFn = Arc<dyn Fn(&FindRange) + Send + Sync>;

pub struct CreateFileFindOptions {
    pub id: String,
    pub supports_highlights: bool,
    pub get_columns: GetColumnsFn,
    pub on_scroll_to_range: Option<ScrollToRangeFn>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileFindState {
    pub open: bool,
    pub query: String,
    pub index: usize,
    pub count: usize,
    pub pos: FindBarPosition,
}

/// Controller returned by `create_file_find`, mirroring `createFileFind(opts)`.
pub struct FileFindController {
    id: String,
    connected: bool,
    supports_highlights: bool,
    highlight_apply_fails: bool,
    mode: FindMode,
    state: FileFindState,
    hits: Vec<FindRange>,
    highlights: Option<FindHighlights>,
    overlay_marks: Vec<OverlayMark>,
    get_columns: GetColumnsFn,
    on_scroll_to_range: Option<ScrollToRangeFn>,
}

impl FileFindController {
    pub fn open(&self) -> bool {
        self.state.open
    }

    pub fn query(&self) -> &str {
        &self.state.query
    }

    pub fn count(&self) -> usize {
        self.state.count
    }

    pub fn index(&self) -> usize {
        self.state.index
    }

    pub fn pos(&self) -> FindBarPosition {
        self.state.pos
    }

    pub fn mode(&self) -> FindMode {
        self.mode
    }

    pub fn hits(&self) -> &[FindRange] {
        &self.hits
    }

    pub fn highlights(&self) -> Option<&FindHighlights> {
        self.highlights.as_ref()
    }

    pub fn overlay_marks(&self) -> &[OverlayMark] {
        &self.overlay_marks
    }

    pub fn set_connected(&mut self, connected: bool) {
        self.connected = connected;
    }

    pub fn set_supports_highlights(&mut self, supported: bool) {
        self.supports_highlights = supported;
    }

    /// Simulates CSS Custom Highlight API failure to exercise automatic fallback to overlay mode.
    pub fn set_highlight_apply_fails(&mut self, fails: bool) {
        self.highlight_apply_fails = fails;
    }

    fn clear_highlight_find(&mut self) {
        self.highlights = None;
    }

    fn clear_overlay(&mut self) {
        self.overlay_marks.clear();
    }

    fn clear_find(&mut self) {
        self.clear_highlight_find();
        self.clear_overlay();
        self.hits.clear();
        self.state.count = 0;
        self.state.index = 0;
    }

    fn set_highlights(&mut self, ranges: &[FindRange], current_index: usize) -> bool {
        if !self.supports_highlights || self.highlight_apply_fails {
            return false;
        }
        let current = ranges.get(current_index).cloned();
        let rest: Vec<FindRange> = ranges
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != current_index)
            .map(|(_, r)| r.clone())
            .collect();
        self.highlights = Some(FindHighlights { current, rest });
        true
    }

    fn scroll_to(&self, range: &FindRange) {
        if let Some(ref cb) = self.on_scroll_to_range {
            cb(range);
        }
    }

    pub fn apply(&mut self, args: ApplyFindOptions) {
        if !self.state.open {
            return;
        }

        let value = self.state.query.trim().to_owned();
        if value.is_empty() {
            self.clear_find();
            return;
        }

        let Some(columns) = (self.get_columns)() else {
            return;
        };

        self.mode = if self.supports_highlights {
            FindMode::Highlights
        } else {
            FindMode::Overlay
        };

        let ranges = scan_columns(&columns, &value);
        let total = ranges.len();
        let desired = if args.reset { 0 } else { self.state.index };
        let current_index = if total > 0 {
            desired.min(total - 1)
        } else {
            0
        };

        self.hits = ranges;
        self.state.count = total;
        self.state.index = current_index;

        let active = self.hits.get(current_index).cloned();

        if self.mode == FindMode::Highlights {
            self.clear_overlay();
            let hits_snapshot = self.hits.clone();
            if !self.set_highlights(&hits_snapshot, current_index) {
                self.mode = FindMode::Overlay;
                self.clear_highlight_find();
            }
            if args.scroll
                && let Some(ref range) = active
            {
                self.scroll_to(range);
            }
            return;
        }

        self.clear_highlight_find();
        if args.scroll
            && let Some(ref range) = active
        {
            self.scroll_to(range);
        }
    }

    pub fn set_query(&mut self, value: impl Into<String>) {
        self.state.query = value.into();
        self.state.index = 0;
        self.apply(ApplyFindOptions {
            reset: true,
            scroll: true,
        });
    }

    pub fn focus(&mut self) {
        if !self.state.open {
            self.state.open = true;
        }
        self.apply(ApplyFindOptions {
            reset: false,
            scroll: true,
        });
    }

    pub fn close(&mut self) {
        self.state.open = false;
        self.state.query.clear();
        self.clear_find();
    }

    pub fn next(&mut self, dir: FindDirection) {
        if !self.state.open {
            return;
        }
        let total = self.state.count;
        if total == 0 {
            return;
        }

        let current_index =
            ((self.state.index as isize + dir.as_delta()).rem_euclid(total as isize)) as usize;
        self.state.index = current_index;

        let Some(active) = self.hits.get(current_index).cloned() else {
            return;
        };

        if self.mode == FindMode::Highlights {
            let hits_snapshot = self.hits.clone();
            if !self.set_highlights(&hits_snapshot, current_index) {
                self.mode = FindMode::Overlay;
                self.apply(ApplyFindOptions {
                    reset: true,
                    scroll: true,
                });
                return;
            }
            self.scroll_to(&active);
            return;
        }

        self.clear_highlight_find();
        self.scroll_to(&active);
    }

    pub fn refresh(&mut self, args: ApplyFindOptions) {
        self.apply(args);
    }

    pub fn position_bar(
        &mut self,
        container_rect: FindRect,
        viewport_width: f64,
        session_title_height: Option<f64>,
    ) {
        self.state.pos =
            compute_bar_position(container_rect, viewport_width, session_title_height);
    }

    pub fn render_overlay(&mut self, wrapper_rect: FindRect, range_rects: &[Vec<FindRect>]) {
        if self.mode != FindMode::Overlay {
            self.clear_overlay();
            return;
        }
        self.clear_overlay();
        if self.hits.is_empty() {
            return;
        }
        self.overlay_marks = compute_overlay_marks(wrapper_rect, range_rects, self.state.index);
    }

    /// Handles `Escape` / `Enter` / `Shift+Enter` inside the find input, matching `onInputKeyDown`.
    pub fn on_input_key_down(&mut self, key: &str, shift_key: bool) -> KeyHandleOutcome {
        if key == "Escape" {
            self.close();
            return KeyHandleOutcome {
                default_prevented: true,
                propagation_stopped: false,
            };
        }
        if key != "Enter" {
            return KeyHandleOutcome::default();
        }
        self.next(if shift_key {
            FindDirection::Backward
        } else {
            FindDirection::Forward
        });
        KeyHandleOutcome {
            default_prevented: true,
            propagation_stopped: false,
        }
    }
}

impl FindHost for FileFindController {
    fn id(&self) -> &str {
        &self.id
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    fn open(&mut self) {
        self.focus();
    }

    fn close(&mut self) {
        FileFindController::close(self);
    }

    fn next(&mut self, dir: FindDirection) {
        FileFindController::next(self, dir);
    }

    fn is_open(&self) -> bool {
        FileFindController::open(self)
    }
}

pub fn create_file_find(opts: CreateFileFindOptions) -> FileFindController {
    let mode = if opts.supports_highlights {
        FindMode::Highlights
    } else {
        FindMode::Overlay
    };
    FileFindController {
        id: opts.id,
        connected: true,
        supports_highlights: opts.supports_highlights,
        highlight_apply_fails: false,
        mode,
        state: FileFindState::default(),
        hits: Vec::new(),
        highlights: None,
        overlay_marks: Vec::new(),
        get_columns: opts.get_columns,
        on_scroll_to_range: opts.on_scroll_to_range,
    }
}

/// Multi-host registry mirroring the module-level `hosts`, `target`, `current`, and `keydown`
/// shortcut dispatch in `packages/session-ui/src/pierre/file-find.ts`.
pub struct FindRegistry<H: FindHost = FileFindController> {
    hosts: Vec<H>,
    target: Option<String>,
    current: Option<String>,
}

impl<H: FindHost> Default for FindRegistry<H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: FindHost> FindRegistry<H> {
    pub fn new() -> Self {
        Self {
            hosts: Vec::new(),
            target: None,
            current: None,
        }
    }

    pub fn register(&mut self, host: H) {
        let id = host.id().to_owned();
        if self.hosts.iter().any(|h| h.id() == id) {
            return;
        }
        if self.target.is_none() {
            self.target = Some(id);
        }
        self.hosts.push(host);
    }

    pub fn unregister(&mut self, id: &str) {
        self.hosts.retain(|h| h.id() != id);
        if self.current.as_deref() == Some(id) {
            self.current = None;
        }
        if self.target.as_deref() == Some(id) {
            self.target = None;
        }
    }

    pub fn get(&self, id: &str) -> Option<&H> {
        self.hosts.iter().find(|h| h.id() == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut H> {
        self.hosts.iter_mut().find(|h| h.id() == id)
    }

    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn set_target(&mut self, id: &str) {
        if self.hosts.iter().any(|h| h.id() == id) {
            self.target = Some(id.to_owned());
        }
    }

    /// Focuses/opens a host, closing any previously active `current` host first.
    pub fn focus_host(&mut self, id: &str) {
        if !self.hosts.iter().any(|h| h.id() == id) {
            return;
        }
        if let Some(prev_id) = self.current.clone()
            && prev_id != id
            && let Some(prev) = self.get_mut(&prev_id)
        {
            prev.close();
        }
        self.current = Some(id.to_owned());
        self.target = Some(id.to_owned());
        if let Some(host) = self.get_mut(id) {
            host.open();
        }
    }

    pub fn close_host(&mut self, id: &str) {
        if let Some(host) = self.get_mut(id) {
            host.close();
        }
        if self.current.as_deref() == Some(id) {
            self.current = None;
        }
    }

    fn connected_host_id(&self, candidate: Option<&str>) -> Option<String> {
        let id = candidate?;
        self.hosts
            .iter()
            .find(|h| h.id() == id && h.is_connected())
            .map(|h| h.id().to_owned())
    }

    /// Dispatches global `Cmd/Ctrl+F` and `Cmd/Ctrl+G` (`Shift+G`) shortcuts, mirroring
    /// `installShortcuts()` in `packages/session-ui/src/pierre/file-find.ts`.
    pub fn handle_global_keydown(&mut self, event: &GlobalKeyEvent) -> KeyHandleOutcome {
        if event.default_prevented || event.target_editable {
            return KeyHandleOutcome::default();
        }
        if !(event.meta_key || event.ctrl_key) {
            return KeyHandleOutcome::default();
        }

        let key = event.key.to_lowercase();
        if key == "g" {
            let Some(curr_id) = self.current.clone() else {
                return KeyHandleOutcome::default();
            };
            let Some(host) = self.get_mut(&curr_id) else {
                return KeyHandleOutcome::default();
            };
            if !host.is_open() {
                return KeyHandleOutcome::default();
            }
            host.next(if event.shift_key {
                FindDirection::Backward
            } else {
                FindDirection::Forward
            });
            return KeyHandleOutcome {
                default_prevented: true,
                propagation_stopped: true,
            };
        }

        if key != "f" {
            return KeyHandleOutcome::default();
        }

        if let Some(curr_id) = self.current.clone()
            && let Some(active) = self.get_mut(&curr_id)
            && active.is_open()
        {
            active.open();
            return KeyHandleOutcome {
                default_prevented: true,
                propagation_stopped: true,
            };
        }

        let chosen = self
            .connected_host_id(event.active_element_host_id.as_deref())
            .or_else(|| self.connected_host_id(event.target_host_id.as_deref()))
            .or_else(|| self.target.clone())
            .or_else(|| self.hosts.first().map(|h| h.id().to_owned()));

        let Some(host_id) = chosen else {
            return KeyHandleOutcome::default();
        };

        self.focus_host(&host_id);
        KeyHandleOutcome {
            default_prevented: true,
            propagation_stopped: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn make_columns() -> Vec<TextColumn> {
        vec![
            TextColumn {
                id: "line-1".to_owned(),
                nodes: vec!["const ".to_owned(), "fooBar".to_owned(), " = foo;".to_owned()],
            },
            TextColumn {
                id: "line-2".to_owned(),
                nodes: vec!["return FOO".to_owned(), " + 1;".to_owned()],
            },
        ]
    }

    #[test]
    fn scans_columns_case_insensitively_across_split_text_nodes() {
        let cols = vec![TextColumn {
            id: "l1".to_owned(),
            nodes: vec!["he".to_owned(), "llo wo".to_owned(), "rld hello".to_owned()],
        }];
        let hits = scan_columns(&cols, "HELLO");
        assert_eq!(hits.len(), 2);
        // First "hello": starts in node 0 offset 0, ends in node 1 offset 3 ("llo")
        assert_eq!(hits[0].start, TextPoint { node_index: 0, offset: 0 });
        assert_eq!(hits[0].end, TextPoint { node_index: 1, offset: 3 });
        // Second "hello": starts in node 2 offset 4, ends in node 2 offset 9
        assert_eq!(hits[1].start, TextPoint { node_index: 2, offset: 4 });
        assert_eq!(hits[1].end, TextPoint { node_index: 2, offset: 9 });
    }

    #[test]
    fn controller_tracks_query_wrapping_and_highlights_fallback() {
        let scrolled = Arc::new(Mutex::new(Vec::<FindRange>::new()));
        let scrolled_cb = Arc::clone(&scrolled);
        let cols = Arc::new(make_columns());
        let cols_cb = Arc::clone(&cols);

        let mut find = create_file_find(CreateFileFindOptions {
            id: "file-a".to_owned(),
            supports_highlights: true,
            get_columns: Arc::new(move || Some((*cols_cb).clone())),
            on_scroll_to_range: Some(Arc::new(move |r| {
                scrolled_cb.lock().unwrap().push(r.clone());
            })),
        });

        assert!(!find.open());
        assert_eq!(find.pos(), FindBarPosition { top: 8, right: 8 });

        find.focus();
        assert!(find.open());
        find.set_query("foo");
        assert_eq!(find.count(), 3);
        assert_eq!(find.index(), 0);
        assert_eq!(find.mode(), FindMode::Highlights);
        assert_eq!(find.highlights().unwrap().rest.len(), 2);

        // Wrap backward from 0 -> 2
        find.next(FindDirection::Backward);
        assert_eq!(find.index(), 2);

        // Wrap forward from 2 -> 0
        find.next(FindDirection::Forward);
        assert_eq!(find.index(), 0);

        // Input key handling: Enter advances, Shift+Enter retreats, Escape closes
        assert!(find.on_input_key_down("Enter", false).default_prevented);
        assert_eq!(find.index(), 1);
        assert!(find.on_input_key_down("Enter", true).default_prevented);
        assert_eq!(find.index(), 0);

        // Simulate Highlight API failure -> falls back to Overlay mode
        find.set_highlight_apply_fails(true);
        find.next(FindDirection::Forward);
        assert_eq!(find.mode(), FindMode::Overlay);
        assert!(find.highlights().is_none());

        // Render overlay marks relative to wrapper
        find.render_overlay(
            FindRect {
                left: 10.0,
                top: 20.0,
                width: 400.0,
                height: 300.0,
            },
            &[
                vec![FindRect {
                    left: 30.0,
                    top: 50.0,
                    width: 24.0,
                    height: 16.0,
                }],
                vec![FindRect {
                    left: 80.0,
                    top: 50.0,
                    width: 0.0,
                    height: 16.0,
                }],
            ],
        );
        assert_eq!(find.overlay_marks().len(), 1);
        assert_eq!(
            find.overlay_marks()[0],
            OverlayMark {
                left: 20,
                top: 30,
                width: 24,
                height: 16,
                active: true,
            }
        );

        assert!(find.on_input_key_down("Escape", false).default_prevented);
        assert!(!find.open());
        assert_eq!(find.query(), "");
        assert_eq!(find.count(), 0);
        assert!(scrolled.lock().unwrap().len() >= 4);
    }

    #[test]
    fn registry_handles_global_shortcuts_and_exclusive_open_host() {
        let cols = Arc::new(make_columns());
        let make = |id: &str| {
            let c = Arc::clone(&cols);
            create_file_find(CreateFileFindOptions {
                id: id.to_owned(),
                supports_highlights: false,
                get_columns: Arc::new(move || Some((*c).clone())),
                on_scroll_to_range: None,
            })
        };

        let mut reg = FindRegistry::new();
        reg.register(make("a"));
        reg.register(make("b"));
        assert_eq!(reg.target(), Some("a"));

        // Ignored when target is editable
        let editable_outcome = reg.handle_global_keydown(&GlobalKeyEvent {
            key: "f".to_owned(),
            meta_key: true,
            ctrl_key: false,
            shift_key: false,
            default_prevented: false,
            target_editable: is_editable_target("INPUT", false, false),
            active_element_host_id: Some("a".to_owned()),
            target_host_id: None,
        });
        assert!(!editable_outcome.default_prevented);

        // Cmd+F opens host matching active element ("b")
        let open_b = reg.handle_global_keydown(&GlobalKeyEvent {
            key: "f".to_owned(),
            meta_key: true,
            ctrl_key: false,
            shift_key: false,
            default_prevented: false,
            target_editable: false,
            active_element_host_id: Some("b".to_owned()),
            target_host_id: None,
        });
        assert!(open_b.default_prevented && open_b.propagation_stopped);
        assert_eq!(reg.current(), Some("b"));
        assert!(reg.get("b").unwrap().open());

        reg.get_mut("b").unwrap().set_query("foo");
        assert_eq!(reg.get("b").unwrap().index(), 0);

        // Cmd+G advances active host
        let next_b = reg.handle_global_keydown(&GlobalKeyEvent {
            key: "G".to_owned(),
            meta_key: false,
            ctrl_key: true,
            shift_key: false,
            default_prevented: false,
            target_editable: false,
            active_element_host_id: None,
            target_host_id: None,
        });
        assert!(next_b.default_prevented);
        assert_eq!(reg.get("b").unwrap().index(), 1);

        // Focusing host "a" closes host "b"
        reg.focus_host("a");
        assert!(reg.get("a").unwrap().open());
        assert!(!reg.get("b").unwrap().open());
        assert_eq!(reg.current(), Some("a"));

        // Bar position math matches `positionBar`
        let pos = compute_bar_position(
            FindRect {
                left: 100.0,
                top: 40.4,
                width: 500.0,
                height: 600.0,
            },
            1000.0,
            Some(32.0),
        );
        assert_eq!(pos, FindBarPosition { top: 68, right: 408 });
    }
}
