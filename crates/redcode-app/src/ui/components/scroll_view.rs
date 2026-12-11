//! 1:1 port of `packages/ui/src/components/scroll-view.tsx`.

use serde::{Deserialize, Serialize};

use crate::ui::context::i18n::use_i18n;

pub const SCROLL_THUMB_TRACK_PADDING: f64 = 8.0;
pub const SCROLL_THUMB_MIN_SIZE: f64 = 32.0;
pub const SCROLL_IDLE_TIMEOUT_MS: u64 = 800;
pub const SCROLL_KEY_PAGE_FACTOR: f64 = 0.8;
pub const SCROLL_KEY_LINE_AMOUNT: f64 = 40.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollViewThumbVisibility {
    #[default]
    Hover,
    Scroll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollViewOrientation {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollViewProps {
    #[serde(default)]
    pub orientation: ScrollViewOrientation,
    /// `Hover`: show while hovered or scrolling. `Scroll`: show only while scrolling.
    #[serde(default)]
    pub thumb_visibility: ScrollViewThumbVisibility,
    /// Whether the thumb is mounted into an external track.
    #[serde(default)]
    pub has_thumb_container: bool,
    /// Whether an external hover target reveals the thumb instead of the ScrollView root.
    #[serde(default)]
    pub has_thumb_hover_target: bool,
    /// Offset/extent correction for a virtualized vertical scrollbar.
    #[serde(default)]
    pub vertical_scroll_adjustment: f64,
}

impl Default for ScrollViewProps {
    fn default() -> Self {
        Self {
            orientation: ScrollViewOrientation::Vertical,
            thumb_visibility: ScrollViewThumbVisibility::Hover,
            has_thumb_container: false,
            has_thumb_hover_target: false,
            vertical_scroll_adjustment: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollKeyDirection {
    PageDown,
    PageUp,
    Home,
    End,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollKeyEvent<'a> {
    pub key: &'a str,
    pub alt_key: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
}

pub fn scroll_key(event: ScrollKeyEvent<'_>) -> Option<ScrollKeyDirection> {
    if event.alt_key || event.ctrl_key || event.meta_key {
        return None;
    }

    if event.shift_key && event.key != " " {
        return None;
    }

    match event.key {
        "PageDown" => Some(ScrollKeyDirection::PageDown),
        "PageUp" => Some(ScrollKeyDirection::PageUp),
        "Home" => Some(ScrollKeyDirection::Home),
        "End" => Some(ScrollKeyDirection::End),
        "ArrowUp" => Some(ScrollKeyDirection::Up),
        "ArrowDown" => Some(ScrollKeyDirection::Down),
        " " => Some(if event.shift_key {
            ScrollKeyDirection::PageUp
        } else {
            ScrollKeyDirection::PageDown
        }),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollableMetrics {
    pub scroll_top: f64,
    pub client_height: f64,
    pub scroll_height: f64,
}

pub fn can_scroll_key(element: ScrollableMetrics, key: ScrollKeyDirection) -> bool {
    let up = matches!(
        key,
        ScrollKeyDirection::Up | ScrollKeyDirection::PageUp | ScrollKeyDirection::Home
    );

    if up {
        element.scroll_top > 0.0
    } else {
        element.scroll_top + element.client_height < element.scroll_height
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollKeyOwnerCandidate {
    pub id: usize,
    pub within_root: bool,
    pub metrics: ScrollableMetrics,
}

pub fn scroll_key_owner(
    root_id: usize,
    closest_scrollable: Option<ScrollKeyOwnerCandidate>,
    key: ScrollKeyDirection,
) -> usize {
    let Some(owner) = closest_scrollable else {
        return root_id;
    };

    if owner.id == root_id {
        return root_id;
    }

    if !owner.within_root {
        return owner.id;
    }

    if can_scroll_key(owner.metrics, key) {
        owner.id
    } else {
        root_id
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollKeyTarget<'a> {
    pub tag_name: &'a str,
    pub is_content_editable: bool,
    pub inside_interactive_button_or_link: bool,
}

pub fn is_scroll_key_target(
    target: Option<ScrollKeyTarget<'_>>,
    key: ScrollKeyDirection,
) -> bool {
    let Some(element) = target else {
        return true;
    };

    if matches!(element.tag_name, "INPUT" | "TEXTAREA" | "SELECT") || element.is_content_editable {
        return false;
    }

    if matches!(
        key,
        ScrollKeyDirection::PageUp | ScrollKeyDirection::PageDown
    ) && element.inside_interactive_button_or_link
    {
        return false;
    }

    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollTopFromThumbPointerInput {
    pub pointer: f64,
    pub viewport_top: f64,
    pub grab_offset: f64,
    pub client_height: f64,
    pub scroll_height: f64,
    pub thumb_height: f64,
    /// Viewport height used for max scroll. Defaults to `client_height` (track == viewport).
    pub scroll_client_height: Option<f64>,
}

pub fn scroll_top_from_thumb_pointer(input: ScrollTopFromThumbPointerInput) -> f64 {
    scroll_offset_from_thumb_pointer(ScrollOffsetFromThumbPointerInput {
        pointer: input.pointer,
        viewport_start: input.viewport_top,
        grab_offset: input.grab_offset,
        client_size: input.client_height,
        scroll_size: input.scroll_height,
        thumb_size: input.thumb_height,
        scroll_client_size: input.scroll_client_height,
        reverse: false,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollOffsetFromThumbPointerInput {
    pub pointer: f64,
    pub viewport_start: f64,
    pub grab_offset: f64,
    pub client_size: f64,
    pub scroll_size: f64,
    pub thumb_size: f64,
    pub scroll_client_size: Option<f64>,
    pub reverse: bool,
}

pub fn scroll_offset_from_thumb_pointer(input: ScrollOffsetFromThumbPointerInput) -> f64 {
    let padding = SCROLL_THUMB_TRACK_PADDING;
    let max_thumb_start = input.client_size - padding * 2.0 - input.thumb_size;

    if max_thumb_start <= 0.0 {
        return 0.0;
    }

    let thumb_start = (input.pointer - input.viewport_start - padding - input.grab_offset)
        .clamp(0.0, max_thumb_start);

    let progress = if input.reverse {
        1.0 - thumb_start / max_thumb_start
    } else {
        thumb_start / max_thumb_start
    };

    progress * (input.scroll_size - input.scroll_client_size.unwrap_or(input.client_size)).max(0.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollViewportMetrics {
    pub scroll_top: f64,
    pub client_height: f64,
    pub scroll_height: f64,
    pub scroll_left: f64,
    pub client_width: f64,
    pub scroll_width: f64,
    pub thumb_container_client_height: Option<f64>,
    pub thumb_container_client_width: Option<f64>,
    pub rtl: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollViewState {
    pub is_hovered: bool,
    pub dragging: Option<ScrollAxis>,
    pub is_scrolling: bool,
    pub vertical_thumb_size: f64,
    pub vertical_thumb_start: f64,
    pub show_vertical_thumb: bool,
    pub horizontal_thumb_size: f64,
    pub horizontal_thumb_start: f64,
    pub show_horizontal_thumb: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbDragSession {
    pub axis: ScrollAxis,
    pub grab_offset: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThumbDragMoveInput {
    pub pointer: f64,
    pub track_start: f64,
    pub track_client_size: f64,
    pub viewport_client_size: f64,
    pub viewport_scroll_size: f64,
    pub rtl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollDragTarget {
    ScrollTop(f64),
    ScrollLeft(f64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollKeyDownInput<'a> {
    pub active_element_tag: Option<&'a str>,
    pub event: ScrollKeyEvent<'a>,
    pub target: Option<ScrollKeyTarget<'a>>,
    pub root_id: usize,
    pub closest_scrollable: Option<ScrollKeyOwnerCandidate>,
    pub viewport_client_height: f64,
    pub viewport_scroll_height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollKeyAction {
    Ignored,
    /// Modified navigation (e.g. Ctrl+Home) stays native, but reconciles scroll geometry first.
    PrepareOnly,
    ScrollBy(f64),
    ScrollTo(f64),
}

/// Headless state machine and scroll geometry controller for `ScrollView`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScrollView {
    props: ScrollViewProps,
    state: ScrollViewState,
    drag_session: Option<ThumbDragSession>,
    scroll_idle_deadline_ms: Option<u64>,
}

impl ScrollView {
    pub fn new(props: ScrollViewProps) -> Self {
        Self {
            props,
            state: ScrollViewState::default(),
            drag_session: None,
            scroll_idle_deadline_ms: None,
        }
    }

    pub fn props(&self) -> ScrollViewProps {
        self.props
    }

    pub fn set_props(&mut self, props: ScrollViewProps) {
        self.props = props;
    }

    pub fn state(&self) -> ScrollViewState {
        self.state
    }

    pub fn aria_label() -> String {
        use_i18n().t("ui.scrollView.ariaLabel", None)
    }

    pub fn is_hovered(&self) -> bool {
        self.state.is_hovered
    }

    pub fn is_dragging(&self) -> bool {
        self.state.dragging.is_some()
    }

    pub fn is_scrolling(&self) -> bool {
        self.state.is_scrolling
    }

    pub fn vertical(&self) -> bool {
        matches!(
            self.props.orientation,
            ScrollViewOrientation::Vertical | ScrollViewOrientation::Both
        )
    }

    pub fn horizontal(&self) -> bool {
        matches!(
            self.props.orientation,
            ScrollViewOrientation::Horizontal | ScrollViewOrientation::Both
        )
    }

    pub fn hover_root(&self) -> bool {
        !self.props.has_thumb_hover_target && !self.props.has_thumb_container
    }

    pub fn thumb_visible(&self) -> bool {
        if self.is_dragging() || self.is_scrolling() {
            return true;
        }

        self.props.thumb_visibility == ScrollViewThumbVisibility::Hover && self.is_hovered()
    }

    pub fn on_root_pointer_enter(&mut self) {
        if self.hover_root() {
            self.state.is_hovered = true;
        }
    }

    pub fn on_root_pointer_leave(&mut self) {
        if self.hover_root() {
            self.state.is_hovered = false;
        }
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.state.is_hovered = hovered;
    }

    pub fn mark_scrolling(&mut self, now_ms: u64) {
        self.state.is_scrolling = true;
        self.scroll_idle_deadline_ms = Some(now_ms.saturating_add(SCROLL_IDLE_TIMEOUT_MS));
    }

    pub fn scroll_idle_deadline_ms(&self) -> Option<u64> {
        self.scroll_idle_deadline_ms
    }

    pub fn advance_time(&mut self, now_ms: u64) {
        if let Some(deadline) = self.scroll_idle_deadline_ms
            && now_ms >= deadline
        {
            self.state.is_scrolling = false;
            self.scroll_idle_deadline_ms = None;
        }
    }

    pub fn cleanup(&mut self) {
        self.scroll_idle_deadline_ms = None;
    }

    pub fn update_thumb(&mut self, metrics: ScrollViewportMetrics) {
        let track_padding = SCROLL_THUMB_TRACK_PADDING;
        let min_thumb_size = SCROLL_THUMB_MIN_SIZE;

        if self.vertical() {
            let adjustment = self.props.vertical_scroll_adjustment;
            let scroll_height = metrics.scroll_height + adjustment;
            let track_extent = metrics
                .thumb_container_client_height
                .filter(|&h| h > 0.0)
                .unwrap_or(metrics.client_height);
            let track_size = (track_extent - track_padding * 2.0).max(0.0);

            let size = if track_size > 0.0 && scroll_height > 0.0 {
                let proportional = (metrics.client_height / scroll_height) * track_size;
                f64::min(track_size, f64::max(proportional, min_thumb_size))
            } else {
                0.0
            };

            let max_scroll = scroll_height - metrics.client_height;
            let max_start = track_size - size;
            self.state.show_vertical_thumb = max_scroll > 0.0;
            self.state.vertical_thumb_size = size;
            self.state.vertical_thumb_start = track_padding
                + if max_scroll > 0.0 {
                    ((metrics.scroll_top + adjustment) / max_scroll) * max_start
                } else {
                    0.0
                };
        } else {
            self.state.show_vertical_thumb = false;
        }

        if self.horizontal() {
            let track_extent = metrics
                .thumb_container_client_width
                .filter(|&w| w > 0.0)
                .unwrap_or(metrics.client_width);
            let track_size = (track_extent - track_padding * 2.0).max(0.0);

            let size = if track_size > 0.0 && metrics.scroll_width > 0.0 {
                let proportional = (metrics.client_width / metrics.scroll_width) * track_size;
                f64::min(track_size, f64::max(proportional, min_thumb_size))
            } else {
                0.0
            };

            let max_scroll = metrics.scroll_width - metrics.client_width;
            let max_start = track_size - size;
            let raw_left = if metrics.rtl {
                -metrics.scroll_left
            } else {
                metrics.scroll_left
            };
            let offset = if max_scroll > 0.0 {
                raw_left.clamp(0.0, max_scroll)
            } else {
                0.0
            };
            let start = if max_scroll > 0.0 {
                (offset / max_scroll) * max_start
            } else {
                0.0
            };
            self.state.show_horizontal_thumb = max_scroll > 0.0;
            self.state.horizontal_thumb_size = size;
            self.state.horizontal_thumb_start = track_padding
                + if metrics.rtl {
                    max_start - start
                } else {
                    start
                };
        } else {
            self.state.show_horizontal_thumb = false;
        }
    }

    pub fn start_thumb_drag(
        &mut self,
        axis: ScrollAxis,
        pointer: f64,
        thumb_edge_start: f64,
    ) -> ThumbDragSession {
        let session = ThumbDragSession {
            axis,
            grab_offset: pointer - thumb_edge_start,
        };
        self.state.dragging = Some(axis);
        self.drag_session = Some(session);
        session
    }

    pub fn move_thumb_drag(&self, input: ThumbDragMoveInput) -> Option<ScrollDragTarget> {
        let session = self.drag_session?;
        let vertical = session.axis == ScrollAxis::Vertical;
        let rtl = !vertical && input.rtl;
        let thumb_size = if vertical {
            self.state.vertical_thumb_size
        } else {
            self.state.horizontal_thumb_size
        };

        let offset = scroll_offset_from_thumb_pointer(ScrollOffsetFromThumbPointerInput {
            pointer: input.pointer,
            viewport_start: input.track_start,
            grab_offset: session.grab_offset,
            client_size: input.track_client_size,
            scroll_size: input.viewport_scroll_size,
            thumb_size,
            scroll_client_size: Some(input.viewport_client_size),
            reverse: rtl,
        });

        if vertical {
            Some(ScrollDragTarget::ScrollTop(offset))
        } else {
            Some(ScrollDragTarget::ScrollLeft(if rtl {
                -offset
            } else {
                offset
            }))
        }
    }

    pub fn end_thumb_drag(&mut self) {
        self.state.dragging = None;
        self.drag_session = None;
    }

    pub fn handle_key_down(&self, input: ScrollKeyDownInput<'_>) -> ScrollKeyAction {
        if let Some(tag) = input.active_element_tag
            && matches!(tag, "INPUT" | "TEXTAREA" | "SELECT")
        {
            return ScrollKeyAction::Ignored;
        }

        let next = scroll_key(input.event);
        let intent = next.or_else(|| {
            scroll_key(ScrollKeyEvent {
                key: input.event.key,
                shift_key: input.event.key == " " && input.event.shift_key,
                alt_key: false,
                ctrl_key: false,
                meta_key: false,
            })
        });

        let Some(intent) = intent else {
            return ScrollKeyAction::Ignored;
        };

        if !is_scroll_key_target(input.target, intent) {
            return ScrollKeyAction::Ignored;
        }

        if scroll_key_owner(input.root_id, input.closest_scrollable, intent) != input.root_id {
            return ScrollKeyAction::Ignored;
        }

        let Some(next) = next else {
            return ScrollKeyAction::PrepareOnly;
        };

        let scroll_amount = input.viewport_client_height * SCROLL_KEY_PAGE_FACTOR;
        match next {
            ScrollKeyDirection::PageDown => ScrollKeyAction::ScrollBy(scroll_amount),
            ScrollKeyDirection::PageUp => ScrollKeyAction::ScrollBy(-scroll_amount),
            ScrollKeyDirection::Home => ScrollKeyAction::ScrollTo(0.0),
            ScrollKeyDirection::End => ScrollKeyAction::ScrollTo(input.viewport_scroll_height),
            ScrollKeyDirection::Up => ScrollKeyAction::ScrollBy(-SCROLL_KEY_LINE_AMOUNT),
            ScrollKeyDirection::Down => ScrollKeyAction::ScrollBy(SCROLL_KEY_LINE_AMOUNT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_event(
        key: &str,
        alt_key: bool,
        ctrl_key: bool,
        meta_key: bool,
        shift_key: bool,
    ) -> ScrollKeyEvent<'_> {
        ScrollKeyEvent {
            key,
            alt_key,
            ctrl_key,
            meta_key,
            shift_key,
        }
    }

    // --- 1:1 port of packages/ui/src/components/scroll-view.test.ts ---

    #[test]
    fn scroll_key_maps_plain_navigation_keys() {
        assert_eq!(
            scroll_key(key_event("PageDown", false, false, false, false)),
            Some(ScrollKeyDirection::PageDown)
        );
        assert_eq!(
            scroll_key(key_event("ArrowUp", false, false, false, false)),
            Some(ScrollKeyDirection::Up)
        );
    }

    #[test]
    fn scroll_key_ignores_modified_keybinds() {
        assert_eq!(
            scroll_key(key_event("ArrowDown", false, false, true, false)),
            None
        );
        assert_eq!(
            scroll_key(key_event("PageUp", false, true, false, false)),
            None
        );
        assert_eq!(
            scroll_key(key_event("End", false, false, false, true)),
            None
        );
    }

    #[test]
    fn scroll_key_maps_space_and_shift_space_directions() {
        assert_eq!(
            scroll_key(key_event(" ", false, false, false, false)),
            Some(ScrollKeyDirection::PageDown)
        );
        assert_eq!(
            scroll_key(key_event(" ", false, false, false, true)),
            Some(ScrollKeyDirection::PageUp)
        );
    }

    fn element(scroll_top: f64, client_height: f64, scroll_height: f64) -> ScrollableMetrics {
        ScrollableMetrics {
            scroll_top,
            client_height,
            scroll_height,
        }
    }

    #[test]
    fn can_scroll_key_owns_upward_keys_only_above_the_top_boundary() {
        assert!(can_scroll_key(
            element(50.0, 100.0, 300.0),
            ScrollKeyDirection::PageUp
        ));
        assert!(!can_scroll_key(
            element(0.0, 100.0, 300.0),
            ScrollKeyDirection::PageUp
        ));
    }

    #[test]
    fn can_scroll_key_owns_downward_keys_only_before_the_bottom_boundary() {
        assert!(can_scroll_key(
            element(50.0, 100.0, 300.0),
            ScrollKeyDirection::PageDown
        ));
        assert!(!can_scroll_key(
            element(200.0, 100.0, 300.0),
            ScrollKeyDirection::PageDown
        ));
        assert!(!can_scroll_key(
            element(0.0, 100.0, 100.0),
            ScrollKeyDirection::PageDown
        ));
    }

    #[test]
    fn scroll_top_from_thumb_pointer_keeps_downward_thumb_movement_monotonic_when_content_height_changes()
     {
        let first = scroll_top_from_thumb_pointer(ScrollTopFromThumbPointerInput {
            pointer: 300.0,
            viewport_top: 100.0,
            grab_offset: 12.0,
            client_height: 600.0,
            scroll_height: 6_000.0,
            thumb_height: 60.0,
            scroll_client_height: None,
        });

        let second = scroll_top_from_thumb_pointer(ScrollTopFromThumbPointerInput {
            pointer: 320.0,
            viewport_top: 100.0,
            grab_offset: 12.0,
            client_height: 600.0,
            scroll_height: 60_000.0,
            thumb_height: 32.0,
            scroll_client_height: None,
        });

        assert!(second > first);
    }

    #[test]
    fn scroll_top_from_thumb_pointer_clamps_pointer_positions_to_the_scroll_range() {
        let base = ScrollTopFromThumbPointerInput {
            pointer: 0.0,
            viewport_top: 100.0,
            grab_offset: 12.0,
            client_height: 600.0,
            scroll_height: 6_000.0,
            thumb_height: 60.0,
            scroll_client_height: None,
        };

        assert_eq!(scroll_top_from_thumb_pointer(base), 0.0);
        assert_eq!(
            scroll_top_from_thumb_pointer(ScrollTopFromThumbPointerInput {
                pointer: 1_000.0,
                ..base
            }),
            5_400.0
        );
    }

    #[test]
    fn scroll_top_from_thumb_pointer_uses_scroll_client_height_when_track_differs_from_viewport() {
        let input = ScrollTopFromThumbPointerInput {
            pointer: 400.0,
            viewport_top: 100.0,
            grab_offset: 0.0,
            client_height: 400.0,
            scroll_client_height: Some(800.0),
            scroll_height: 8_000.0,
            thumb_height: 40.0,
        };

        // track usable = 400 - 16 - 40 = 344; thumbTop = 400 - 100 - 8 = 292
        // maxScroll = 8000 - 800 = 7200 -> 292/344 * 7200
        let actual = scroll_top_from_thumb_pointer(input);
        let expected = (292.0 / 344.0) * 7_200.0;
        assert!((actual - expected).abs() < 1e-9);
    }

    #[test]
    fn scroll_offset_from_thumb_pointer_maps_horizontal_pointer_movement_to_scroll_offset() {
        let base = ScrollOffsetFromThumbPointerInput {
            pointer: 118.0,
            viewport_start: 100.0,
            grab_offset: 10.0,
            client_size: 400.0,
            scroll_client_size: Some(400.0),
            scroll_size: 1_000.0,
            thumb_size: 100.0,
            reverse: false,
        };

        assert_eq!(scroll_offset_from_thumb_pointer(base), 0.0);
        assert_eq!(
            scroll_offset_from_thumb_pointer(ScrollOffsetFromThumbPointerInput {
                pointer: 402.0,
                ..base
            }),
            600.0
        );
    }

    #[test]
    fn scroll_offset_from_thumb_pointer_reverses_horizontal_pointer_movement_for_rtl() {
        let base = ScrollOffsetFromThumbPointerInput {
            pointer: 118.0,
            viewport_start: 100.0,
            grab_offset: 10.0,
            client_size: 400.0,
            scroll_client_size: Some(400.0),
            scroll_size: 1_000.0,
            thumb_size: 100.0,
            reverse: true,
        };

        assert_eq!(scroll_offset_from_thumb_pointer(base), 600.0);
        assert_eq!(
            scroll_offset_from_thumb_pointer(ScrollOffsetFromThumbPointerInput {
                pointer: 402.0,
                ..base
            }),
            0.0
        );
    }

    // --- Additional state machine coverage for ScrollView controller ---

    #[test]
    fn scroll_view_thumb_visibility_and_idle_timer() {
        let mut view = ScrollView::new(ScrollViewProps {
            thumb_visibility: ScrollViewThumbVisibility::Scroll,
            ..Default::default()
        });

        view.on_root_pointer_enter();
        assert!(!view.thumb_visible());

        view.mark_scrolling(1_000);
        assert!(view.thumb_visible());
        assert_eq!(view.scroll_idle_deadline_ms(), Some(1_800));

        view.advance_time(1_799);
        assert!(view.thumb_visible());

        view.advance_time(1_800);
        assert!(!view.thumb_visible());
    }

    #[test]
    fn scroll_view_update_thumb_vertical_and_rtl_horizontal() {
        let mut view = ScrollView::new(ScrollViewProps {
            orientation: ScrollViewOrientation::Both,
            vertical_scroll_adjustment: 100.0,
            ..Default::default()
        });

        view.update_thumb(ScrollViewportMetrics {
            scroll_top: 200.0,
            client_height: 200.0,
            scroll_height: 900.0,
            scroll_left: -100.0,
            client_width: 200.0,
            scroll_width: 600.0,
            thumb_container_client_height: None,
            thumb_container_client_width: None,
            rtl: true,
        });

        let state = view.state();
        assert!(state.show_vertical_thumb);
        assert!(state.vertical_thumb_size >= SCROLL_THUMB_MIN_SIZE);
        assert!(state.show_horizontal_thumb);
        assert!(state.horizontal_thumb_size >= SCROLL_THUMB_MIN_SIZE);
        assert_eq!(ScrollView::aria_label(), "scrollable content");
    }

    #[test]
    fn scroll_view_keyboard_navigation_respects_targets_and_modifiers() {
        let view = ScrollView::default();

        // Modified Home stays native (PrepareOnly)
        assert_eq!(
            view.handle_key_down(ScrollKeyDownInput {
                active_element_tag: Some("DIV"),
                event: key_event("Home", false, true, false, false),
                target: None,
                root_id: 1,
                closest_scrollable: None,
                viewport_client_height: 500.0,
                viewport_scroll_height: 2_000.0,
            }),
            ScrollKeyAction::PrepareOnly
        );

        // Plain PageDown scrolls by 0.8 * client_height
        assert_eq!(
            view.handle_key_down(ScrollKeyDownInput {
                active_element_tag: None,
                event: key_event("PageDown", false, false, false, false),
                target: None,
                root_id: 1,
                closest_scrollable: None,
                viewport_client_height: 500.0,
                viewport_scroll_height: 2_000.0,
            }),
            ScrollKeyAction::ScrollBy(400.0)
        );

        // Focused input ignores scroll keys
        assert_eq!(
            view.handle_key_down(ScrollKeyDownInput {
                active_element_tag: Some("INPUT"),
                event: key_event("PageDown", false, false, false, false),
                target: None,
                root_id: 1,
                closest_scrollable: None,
                viewport_client_height: 500.0,
                viewport_scroll_height: 2_000.0,
            }),
            ScrollKeyAction::Ignored
        );
    }

    #[test]
    fn scroll_key_owner_and_target_filters_behave_faithfully() {
        // Nested scrollable inside root owns downward keys while it can scroll, otherwise yields to root.
        let nested_scrollable = ScrollKeyOwnerCandidate {
            id: 2,
            within_root: true,
            metrics: element(0.0, 100.0, 300.0),
        };
        assert_eq!(
            scroll_key_owner(1, Some(nested_scrollable), ScrollKeyDirection::PageDown),
            2
        );
        assert_eq!(
            scroll_key_owner(1, Some(nested_scrollable), ScrollKeyDirection::PageUp),
            1
        );

        // External scrollable outside root keeps ownership.
        let outside = ScrollKeyOwnerCandidate {
            id: 3,
            within_root: false,
            metrics: element(0.0, 100.0, 100.0),
        };
        assert_eq!(
            scroll_key_owner(1, Some(outside), ScrollKeyDirection::PageUp),
            3
        );

        // Editable / button targets
        assert!(is_scroll_key_target(None, ScrollKeyDirection::PageDown));
        assert!(!is_scroll_key_target(
            Some(ScrollKeyTarget {
                tag_name: "DIV",
                is_content_editable: true,
                inside_interactive_button_or_link: false,
            }),
            ScrollKeyDirection::Down
        ));
        assert!(!is_scroll_key_target(
            Some(ScrollKeyTarget {
                tag_name: "BUTTON",
                is_content_editable: false,
                inside_interactive_button_or_link: true,
            }),
            ScrollKeyDirection::PageDown
        ));
        assert!(is_scroll_key_target(
            Some(ScrollKeyTarget {
                tag_name: "BUTTON",
                is_content_editable: false,
                inside_interactive_button_or_link: true,
            }),
            ScrollKeyDirection::Down
        ));
    }

    #[test]
    fn scroll_view_thumb_drag_lifecycle() {
        let mut view = ScrollView::new(ScrollViewProps {
            orientation: ScrollViewOrientation::Both,
            ..Default::default()
        });
        view.update_thumb(ScrollViewportMetrics {
            scroll_top: 0.0,
            client_height: 400.0,
            scroll_height: 1_000.0,
            scroll_left: 0.0,
            client_width: 400.0,
            scroll_width: 1_000.0,
            thumb_container_client_height: None,
            thumb_container_client_width: None,
            rtl: false,
        });

        view.start_thumb_drag(ScrollAxis::Horizontal, 118.0, 108.0);
        assert!(view.is_dragging());
        assert!(view.thumb_visible());

        let target = view.move_thumb_drag(ThumbDragMoveInput {
            pointer: 118.0,
            track_start: 100.0,
            track_client_size: 400.0,
            viewport_client_size: 400.0,
            viewport_scroll_size: 1_000.0,
            rtl: true,
        });
        assert_eq!(target, Some(ScrollDragTarget::ScrollLeft(-600.0)));

        view.end_thumb_drag();
        assert!(!view.is_dragging());
    }
}
