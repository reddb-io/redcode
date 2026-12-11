//! 1:1 port of `packages/app/src/runtime/extension/embeds.tsx`.
//!
//! Headless controller for main-process embeds laid out over an extension's box:
//! geometry-transition filtering, hairline card-ring parsing, floating-overlay coverage
//! detection, snapshot freeze/Element-Timing presentation/thaw lifecycle, and coalesced
//! `BridgeLayout` pushing (Rule 6: no DOM/JSX).

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};

pub const THAW_RELEASE_DELAY_MS: f64 = 150.0;
pub const TRANSITION_TRACK_DURATION_MS: f64 = 300.0;

static GEOMETRY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(inset|left|right|top|bottom|translate|transform|scale|rotate|margin|padding|flex|grid|gap|row-gap|column-gap)|(^|-)(width|height)$",
    )
    .unwrap()
});

static SHADOW_LAYER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?)\s+(-?[\d.]+)px\s+(-?[\d.]+)px\s+([\d.]+)px\s+([\d.]+)px$").unwrap()
});

/// Returns true when a CSS transition property can move or resize an embed box.
pub fn is_geometry_property(property_name: &str) -> bool {
    GEOMETRY_RE.is_match(property_name)
}

pub type Rgba = [u8; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeViewport {
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeBorder {
    pub color: Rgba,
    pub width: f64,
}

/// Where an embed sits in its window, as the renderer measured it (`BridgeLayout`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeLayout {
    pub visible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<BridgeBounds>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewport: Option<BridgeViewport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgba>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<BridgeBorder>,
}

pub type EmbedCaptureFuture = Pin<Box<dyn Future<Output = Option<Vec<u8>>> + Send>>;
pub type EmbedTaskFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
pub type DecodeImageFuture = Pin<Box<dyn Future<Output = bool> + Send>>;

/// Desktop bridge surface consumed by `embeds.tsx` (`Bridge.embed` & `Bridge.capture`).
pub trait EmbedBridge: Send + Sync {
    fn embed(&self, id: &str, layout: Option<BridgeLayout>);
    fn capture(&self, id: &str) -> EmbedCaptureFuture;
}

/// Props of `Embeds.View` (`EmbedProps` in `@opencode/gui-extensions/sdk`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbedProps {
    pub id: Option<String>,
    pub visible: bool,
    pub frozen: bool,
    pub radius: Option<f64>,
    pub background: Option<String>,
    pub class: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DomRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub width: f64,
    pub height: f64,
}

impl DomRect {
    pub fn from_xywh(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
            width,
            height,
        }
    }
}

/// Floating popper/menu/popover candidate for overlap checks (`[data-popper-positioner]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatingOverlay {
    pub rect: DomRect,
    pub is_tooltip: bool,
}

/// Returns true when any non-tooltip floating overlay with positive width overlaps `rect`.
pub fn is_covered(rect: &DomRect, overlays: &[FloatingOverlay]) -> bool {
    overlays.iter().any(|overlay| {
        if overlay.is_tooltip {
            return false;
        }
        let r = overlay.rect;
        r.width > 0.0
            && r.left < rect.right
            && r.right > rect.left
            && r.top < rect.bottom
            && r.bottom > rect.top
    })
}

/// Hairline ring parsed from an ancestor card's `box-shadow`.
#[derive(Clone, Debug, PartialEq)]
pub struct CardRing {
    pub color: String,
    pub width: f64,
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in input.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

/// Parses a single `box-shadow` string for a zero-offset, zero-blur, spread-only ring layer.
pub fn parse_card_ring_shadow(shadow: &str) -> Option<CardRing> {
    if shadow == "none" {
        return None;
    }
    for layer in split_top_level_commas(shadow) {
        let trimmed = layer.trim();
        let Some(caps) = SHADOW_LAYER_RE.captures(trimmed) else {
            continue;
        };
        let Ok(offset_x) = caps[2].parse::<f64>() else {
            continue;
        };
        let Ok(offset_y) = caps[3].parse::<f64>() else {
            continue;
        };
        let Ok(blur) = caps[4].parse::<f64>() else {
            continue;
        };
        let Ok(spread) = caps[5].parse::<f64>() else {
            continue;
        };
        if offset_x == 0.0 && offset_y == 0.0 && blur == 0.0 && spread > 0.0 {
            return Some(CardRing {
                color: caps[1].to_owned(),
                width: spread,
            });
        }
    }
    None
}

/// Finds the hairline ring of the nearest ancestor whose computed `box-shadow` is not `"none"`
/// (`cardRing` in `embeds.tsx`).
pub fn find_card_ring(ancestor_box_shadows: &[&str]) -> Option<CardRing> {
    for &shadow in ancestor_box_shadows {
        if shadow == "none" {
            continue;
        }
        return parse_card_ring_shadow(shadow);
    }
    None
}

pub type ZoomFn = Arc<dyn Fn() -> f64 + Send + Sync>;
pub type DialogOpenFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ColorResolverFn = Arc<dyn Fn(&str) -> Option<Rgba> + Send + Sync>;

/// Snapshot URL lifecycle and image decoding adapter used during `freeze`/`thaw`.
pub trait SnapshotCodec: Send + Sync {
    fn create_object_url(&self, jpeg_bytes: &[u8]) -> String;
    fn decode_image(&self, url: &str) -> DecodeImageFuture;
    fn revoke_object_url(&self, url: &str);
}

struct DefaultSnapshotCodec;

impl SnapshotCodec for DefaultSnapshotCodec {
    fn create_object_url(&self, jpeg_bytes: &[u8]) -> String {
        format!("blob:embed-{}", jpeg_bytes.len())
    }

    fn decode_image(&self, url: &str) -> DecodeImageFuture {
        let ok = !url.is_empty();
        Box::pin(async move { ok })
    }

    fn revoke_object_url(&self, _url: &str) {}
}

/// Inputs to [`create_embeds`].
pub struct EmbedsInput {
    pub bridge: Option<Arc<dyn EmbedBridge>>,
    pub zoom: ZoomFn,
    pub dialog: DialogOpenFn,
    pub resolve_color: Option<ColorResolverFn>,
    pub snapshot_codec: Option<Arc<dyn SnapshotCodec>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbedSnapshot {
    pub id: String,
    pub url: String,
    pub presented: bool,
}

/// Environment snapshot supplied to [`EmbedViewController::measure`].
#[derive(Clone, Debug)]
pub struct EmbedMeasureEnv {
    pub rect: Option<DomRect>,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub device_pixel_ratio: f64,
    pub backdrop_color: String,
    pub ancestor_box_shadows: Vec<String>,
    pub overlays: Vec<FloatingOverlay>,
    pub now_ms: f64,
}

impl Default for EmbedMeasureEnv {
    fn default() -> Self {
        Self {
            rect: None,
            viewport_width: 0.0,
            viewport_height: 0.0,
            device_pixel_ratio: 1.0,
            backdrop_color: String::new(),
            ancestor_box_shadows: Vec::new(),
            overlays: Vec::new(),
            now_ms: 0.0,
        }
    }
}

struct EmbedViewState {
    props: EmbedProps,
    document_visible: bool,
    snapshot: Option<EmbedSnapshot>,
    frame_scheduled: bool,
    layout: Option<String>,
    until_ms: f64,
    capturing: Option<String>,
    release_at_ms: Option<f64>,
    placed: Option<String>,
}

/// Stateful controller matching `EmbedView` in `packages/app/src/runtime/extension/embeds.tsx`.
#[derive(Clone)]
pub struct EmbedViewController {
    bridge: Arc<dyn EmbedBridge>,
    zoom: ZoomFn,
    dialog: DialogOpenFn,
    resolve_color: ColorResolverFn,
    snapshot_codec: Arc<dyn SnapshotCodec>,
    state: Arc<Mutex<EmbedViewState>>,
}

impl EmbedViewController {
    fn new(
        props: EmbedProps,
        bridge: Arc<dyn EmbedBridge>,
        zoom: ZoomFn,
        dialog: DialogOpenFn,
        resolve_color: ColorResolverFn,
        snapshot_codec: Arc<dyn SnapshotCodec>,
    ) -> Self {
        Self {
            bridge,
            zoom,
            dialog,
            resolve_color,
            snapshot_codec,
            state: Arc::new(Mutex::new(EmbedViewState {
                props,
                document_visible: true,
                snapshot: None,
                frame_scheduled: false,
                layout: None,
                until_ms: 0.0,
                capturing: None,
                release_at_ms: None,
                placed: None,
            })),
        }
    }

    pub fn props(&self) -> EmbedProps {
        self.state.lock().unwrap().props.clone()
    }

    pub fn snapshot(&self) -> Option<EmbedSnapshot> {
        self.state.lock().unwrap().snapshot.clone()
    }

    /// URL of the snapshot image when it should be displayed (`<Show when={store.snapshot?.id === props.id && props.visible && store.snapshot?.url}>`).
    pub fn visible_snapshot_url(&self) -> Option<String> {
        let state = self.state.lock().unwrap();
        let snapshot = state.snapshot.as_ref()?;
        if state.props.visible
            && state.props.id.as_deref() == Some(snapshot.id.as_str())
            && !snapshot.url.is_empty()
        {
            Some(snapshot.url.clone())
        } else {
            None
        }
    }

    pub fn frame_scheduled(&self) -> bool {
        self.state.lock().unwrap().frame_scheduled
    }

    pub fn until_ms(&self) -> f64 {
        self.state.lock().unwrap().until_ms
    }

    pub fn hide(&self) {
        let placed = self.state.lock().unwrap().placed.take();
        if let Some(id) = placed {
            self.bridge.embed(&id, None);
        }
    }

    fn replace_snapshot(&self, next: Option<EmbedSnapshot>) {
        let old_url = {
            let mut state = self.state.lock().unwrap();
            let old = state
                .snapshot
                .as_ref()
                .filter(|s| !s.url.is_empty())
                .map(|s| s.url.clone());
            state.snapshot = next;
            old
        };
        if let Some(url) = old_url {
            self.snapshot_codec.revoke_object_url(&url);
        }
    }

    pub fn schedule(&self, duration_ms: f64, now_ms: f64) {
        let mut state = self.state.lock().unwrap();
        state.until_ms = state.until_ms.max(now_ms + duration_ms);
        state.frame_scheduled = true;
    }

    /// Updates props and runs the reactive effect matching `createEffect(on([...], ...))`.
    pub fn set_props(&self, next: EmbedProps, now_ms: f64) {
        self.state.lock().unwrap().props = next;
        self.on_reactive_inputs_changed(now_ms);
    }

    /// Updates document visibility (`visibilitychange`).
    pub fn set_document_visible(&self, visible: bool, now_ms: f64) {
        self.state.lock().unwrap().document_visible = visible;
        self.on_reactive_inputs_changed(now_ms);
    }

    /// Re-runs the reactive effect tracking zoom, dialog, visibility, id, and frozen state.
    pub fn on_reactive_inputs_changed(&self, now_ms: f64) {
        let should_hide = {
            let mut state = self.state.lock().unwrap();
            state.layout = None;
            !state.props.visible
                || !state.document_visible
                || (self.dialog)()
                || state.props.id.is_none()
        };
        if should_hide {
            self.hide();
        } else {
            self.schedule(TRANSITION_TRACK_DURATION_MS, now_ms);
        }
    }

    pub fn on_transition_run(&self, property_name: &str, now_ms: f64) {
        if is_geometry_property(property_name) {
            self.schedule(TRANSITION_TRACK_DURATION_MS, now_ms);
        }
    }

    pub fn on_transition_end(&self, property_name: &str, now_ms: f64) {
        if is_geometry_property(property_name) {
            self.schedule(0.0, now_ms);
        }
    }

    /// Element Timing callback: marks snapshot presented once its URL is reported painted.
    pub fn on_element_timing(&self, entry_urls: &[&str], now_ms: f64) {
        let matched = {
            let mut state = self.state.lock().unwrap();
            let Some(snapshot) = state.snapshot.as_mut() else {
                return;
            };
            if snapshot.presented {
                return;
            }
            if !entry_urls.contains(&snapshot.url.as_str()) {
                return;
            }
            snapshot.presented = true;
            true
        };
        if matched {
            self.schedule(0.0, now_ms);
        }
    }

    /// Starts freezing `id` into a decoded JPEG snapshot. Returns a future that completes
    /// once capture + image decoding settle (no-op if already frozen/capturing `id`).
    pub fn freeze(&self, id: &str, now_ms: f64) -> EmbedTaskFuture {
        self.start_freeze(id, now_ms)
            .unwrap_or_else(|| Box::pin(async {}))
    }

    fn start_freeze(&self, id: &str, now_ms: f64) -> Option<EmbedTaskFuture> {
        let should_capture = {
            let mut state = self.state.lock().unwrap();
            state.release_at_ms = None;
            if state.snapshot.as_ref().is_some_and(|s| s.id == id)
                || state.capturing.as_deref() == Some(id)
            {
                false
            } else {
                state.capturing = Some(id.to_owned());
                true
            }
        };

        if !should_capture {
            return None;
        }

        let this = self.clone();
        let id_owned = id.to_owned();
        Some(Box::pin(async move {
            let data = this.bridge.capture(&id_owned).await;
            let url = match data {
                Some(bytes) => this.snapshot_codec.create_object_url(&bytes),
                None => String::new(),
            };
            let decoded = if url.is_empty() {
                false
            } else {
                this.snapshot_codec.decode_image(&url).await
            };

            let still_current = {
                let mut state = this.state.lock().unwrap();
                if state.capturing.as_deref() != Some(id_owned.as_str()) {
                    false
                } else {
                    state.capturing = None;
                    true
                }
            };

            if !still_current {
                if !url.is_empty() {
                    this.snapshot_codec.revoke_object_url(&url);
                }
                return;
            }

            // A failed capture or undecodable still marks `presented: true` immediately because
            // Element Timing would never report it.
            this.replace_snapshot(Some(EmbedSnapshot {
                id: id_owned,
                url,
                presented: !decoded,
            }));
            this.schedule(0.0, now_ms);
        }))
    }

    pub fn thaw(&self, now_ms: f64) {
        let mut state = self.state.lock().unwrap();
        state.capturing = None;
        if state.snapshot.is_none() || state.release_at_ms.is_some() {
            return;
        }
        state.release_at_ms = Some(now_ms + THAW_RELEASE_DELAY_MS);
    }

    /// Advances the 150ms thaw release timer.
    pub fn poll_timers(&self, now_ms: f64) {
        let should_release = {
            let mut state = self.state.lock().unwrap();
            if state.release_at_ms.is_some_and(|at| now_ms >= at) {
                state.release_at_ms = None;
                true
            } else {
                false
            }
        };
        if should_release {
            self.replace_snapshot(None);
        }
    }

    /// Measures layout and pushes a coalesced `BridgeLayout` when changed.
    /// Returns an optional async freeze task when the embed just became covered/frozen.
    pub fn measure(&self, env: &EmbedMeasureEnv) -> Option<EmbedTaskFuture> {
        let rect = env.rect?;
        let (props, document_visible, snapshot) = {
            let state = self.state.lock().unwrap();
            (
                state.props.clone(),
                state.document_visible,
                state.snapshot.clone(),
            )
        };
        let Some(id) = props.id.as_deref() else {
            self.hide();
            return None;
        };

        let zoom = (self.zoom)();
        let left = (rect.left * zoom).round() as i32;
        let top = (rect.top * zoom).round() as i32;
        let right = (rect.right * zoom).round() as i32;
        let bottom = (rect.bottom * zoom).round() as i32;
        let shown = props.visible && document_visible && !(self.dialog)();
        let cover = props.frozen || is_covered(&rect, &env.overlays);

        let freeze_task = if shown && cover {
            self.start_freeze(id, env.now_ms)
        } else {
            None
        };
        if !cover {
            self.thaw(env.now_ms);
        }

        let visible =
            shown && !(cover && snapshot.as_ref().is_some_and(|s| s.id == id && s.presented));
        let color = props
            .background
            .as_deref()
            .unwrap_or(env.backdrop_color.as_str());
        let shadow_refs: Vec<&str> = env.ancestor_box_shadows.iter().map(String::as_str).collect();
        let ring = props
            .radius
            .filter(|&r| r != 0.0)
            .and_then(|_| find_card_ring(&shadow_refs));
        let viewport = BridgeViewport {
            width: (env.viewport_width * zoom).round() as i32,
            height: (env.viewport_height * zoom).round() as i32,
        };

        let ring_color = ring.as_ref().map_or("undefined", |r| r.color.as_str());
        let ring_width = ring
            .as_ref()
            .map_or_else(|| "undefined".to_owned(), |r| r.width.to_string());
        let next_key = format!(
            "{id}:{visible}:{left}:{top}:{right}:{bottom}:{}:{}:{color}:{ring_color}:{ring_width}:{}",
            viewport.width, viewport.height, env.device_pixel_ratio
        );

        let previous_placed = {
            let mut state = self.state.lock().unwrap();
            if state.layout.as_deref() == Some(next_key.as_str()) {
                return freeze_task;
            }
            state.layout = Some(next_key);
            let prev = if state.placed.as_deref() != Some(id) {
                state.placed.take()
            } else {
                None
            };
            state.placed = Some(id.to_owned());
            prev
        };

        if let Some(prev_id) = previous_placed {
            self.bridge.embed(&prev_id, None);
        }

        let background = (self.resolve_color)(color);
        let border = ring.and_then(|r| {
            let rgba = (self.resolve_color)(&r.color)?;
            if rgba[3] > 0 {
                Some(BridgeBorder {
                    color: rgba,
                    width: r.width * zoom,
                })
            } else {
                None
            }
        });

        let layout = BridgeLayout {
            visible,
            bounds: Some(BridgeBounds {
                x: left,
                y: top,
                width: (right - left).max(0),
                height: (bottom - top).max(0),
            }),
            viewport: Some(viewport),
            background,
            radius: Some((props.radius.unwrap_or(0.0) * zoom).round() as i32),
            border,
        };

        self.bridge.embed(id, Some(layout));
        freeze_task
    }

    /// Executes one animation frame tick (`tick` in `embeds.tsx`).
    pub fn tick(&self, env: &EmbedMeasureEnv) -> Option<EmbedTaskFuture> {
        self.state.lock().unwrap().frame_scheduled = false;
        let task = self.measure(env);
        let mut state = self.state.lock().unwrap();
        if env.now_ms < state.until_ms {
            state.frame_scheduled = true;
        }
        task
    }

    pub fn dispose(&self) {
        {
            let mut state = self.state.lock().unwrap();
            state.frame_scheduled = false;
            state.release_at_ms = None;
            state.capturing = None;
        }
        self.replace_snapshot(None);
        self.hide();
    }
}

/// Result of calling [`Embeds::view`]: either a passthrough box (no desktop bridge) or a native
/// [`EmbedViewController`].
#[derive(Clone)]
pub enum EmbedViewHandle {
    Passthrough { class: Option<String> },
    Native(EmbedViewController),
}

/// Host embeds API matching `Embeds` returned by `createEmbeds`.
#[derive(Clone)]
pub struct Embeds {
    bridge: Option<Arc<dyn EmbedBridge>>,
    zoom: ZoomFn,
    dialog: DialogOpenFn,
    resolve_color: ColorResolverFn,
    snapshot_codec: Arc<dyn SnapshotCodec>,
}

impl Embeds {
    pub fn view(&self, props: EmbedProps) -> EmbedViewHandle {
        let Some(ref bridge) = self.bridge else {
            return EmbedViewHandle::Passthrough { class: props.class };
        };
        EmbedViewHandle::Native(EmbedViewController::new(
            props,
            Arc::clone(bridge),
            Arc::clone(&self.zoom),
            Arc::clone(&self.dialog),
            Arc::clone(&self.resolve_color),
            Arc::clone(&self.snapshot_codec),
        ))
    }

    pub fn capture(&self, id: &str) -> EmbedCaptureFuture {
        match &self.bridge {
            Some(bridge) => bridge.capture(id),
            None => Box::pin(async { None }),
        }
    }
}

/// Main-process embeds laid out over the box an extension renders for them (`createEmbeds`).
pub fn create_embeds(input: EmbedsInput) -> Embeds {
    Embeds {
        bridge: input.bridge,
        zoom: input.zoom,
        dialog: input.dialog,
        resolve_color: input.resolve_color.unwrap_or_else(|| Arc::new(|_| None)),
        snapshot_codec: input
            .snapshot_codec
            .unwrap_or_else(|| Arc::new(DefaultSnapshotCodec)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RecordingBridge {
        calls: Mutex<Vec<(String, Option<BridgeLayout>)>>,
        capture_bytes: Mutex<Option<Vec<u8>>>,
    }

    impl RecordingBridge {
        fn new(bytes: Option<Vec<u8>>) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                capture_bytes: Mutex::new(bytes),
            }
        }

        fn calls(&self) -> Vec<(String, Option<BridgeLayout>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl EmbedBridge for RecordingBridge {
        fn embed(&self, id: &str, layout: Option<BridgeLayout>) {
            self.calls.lock().unwrap().push((id.to_owned(), layout));
        }

        fn capture(&self, _id: &str) -> EmbedCaptureFuture {
            let bytes = self.capture_bytes.lock().unwrap().clone();
            Box::pin(async move { bytes })
        }
    }

    struct TrackingCodec {
        decode_ok: AtomicBool,
        revoked: Mutex<Vec<String>>,
        next: Mutex<u64>,
    }

    impl TrackingCodec {
        fn new(decode_ok: bool) -> Self {
            Self {
                decode_ok: AtomicBool::new(decode_ok),
                revoked: Mutex::new(Vec::new()),
                next: Mutex::new(0),
            }
        }
    }

    impl SnapshotCodec for TrackingCodec {
        fn create_object_url(&self, _jpeg_bytes: &[u8]) -> String {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            format!("blob:snap-{}", *n)
        }

        fn decode_image(&self, _url: &str) -> DecodeImageFuture {
            let ok = self.decode_ok.load(Ordering::SeqCst);
            Box::pin(async move { ok })
        }

        fn revoke_object_url(&self, url: &str) {
            self.revoked.lock().unwrap().push(url.to_owned());
        }
    }

    #[test]
    fn geometry_property_regex_and_card_ring_parser_match_ts() {
        assert!(is_geometry_property("width"));
        assert!(is_geometry_property("max-width"));
        assert!(is_geometry_property("min-height"));
        assert!(is_geometry_property("transform"));
        assert!(is_geometry_property("padding-left"));
        assert!(is_geometry_property("grid-template-columns"));
        assert!(!is_geometry_property("color"));
        assert!(!is_geometry_property("opacity"));
        assert!(!is_geometry_property("background-color"));

        // Parses spread-only ring from multi-layer box-shadow with rgb()/rgba() commas.
        let shadow =
            "rgba(0, 0, 0, 0.2) 0px 4px 12px 0px, rgb(40, 50, 60) 0px 0px 0px 1.5px";
        assert_eq!(
            find_card_ring(&["none", shadow]),
            Some(CardRing {
                color: "rgb(40, 50, 60)".to_owned(),
                width: 1.5,
            })
        );

        // Stops at first non-"none" ancestor even if that shadow has no hairline ring.
        assert_eq!(
            find_card_ring(&["rgba(0, 0, 0, 0.2) 0px 4px 12px 0px", shadow]),
            None
        );
    }

    #[test]
    fn covered_ignores_tooltips_and_zero_width_poppers() {
        let box_rect = DomRect::from_xywh(100.0, 100.0, 200.0, 200.0);
        assert!(!is_covered(
            &box_rect,
            &[
                FloatingOverlay {
                    rect: DomRect::from_xywh(150.0, 150.0, 50.0, 50.0),
                    is_tooltip: true,
                },
                FloatingOverlay {
                    rect: DomRect::from_xywh(150.0, 150.0, 0.0, 50.0),
                    is_tooltip: false,
                },
                FloatingOverlay {
                    rect: DomRect::from_xywh(300.0, 150.0, 50.0, 50.0),
                    is_tooltip: false,
                },
            ]
        ));
        assert!(is_covered(
            &box_rect,
            &[FloatingOverlay {
                rect: DomRect::from_xywh(250.0, 150.0, 50.0, 50.0),
                is_tooltip: false,
            }]
        ));
    }

    #[tokio::test]
    async fn passthrough_without_bridge_returns_none_on_capture() {
        let embeds = create_embeds(EmbedsInput {
            bridge: None,
            zoom: Arc::new(|| 1.0),
            dialog: Arc::new(|| false),
            resolve_color: None,
            snapshot_codec: None,
        });
        assert!(embeds.capture("embed-1").await.is_none());
        match embeds.view(EmbedProps {
            id: Some("embed-1".to_owned()),
            visible: true,
            class: Some("box".to_owned()),
            ..Default::default()
        }) {
            EmbedViewHandle::Passthrough { class } => assert_eq!(class.as_deref(), Some("box")),
            EmbedViewHandle::Native(_) => panic!("expected passthrough without bridge"),
        }
    }

    #[tokio::test]
    async fn measures_coalesces_hides_on_id_switch_and_runs_freeze_presentation_thaw_cycle() {
        let bridge = Arc::new(RecordingBridge::new(Some(vec![1, 2, 3])));
        let codec = Arc::new(TrackingCodec::new(true));
        let dialog_open = Arc::new(AtomicBool::new(false));
        let dialog_ref = Arc::clone(&dialog_open);

        let embeds = create_embeds(EmbedsInput {
            bridge: Some(bridge.clone()),
            zoom: Arc::new(|| 2.0),
            dialog: Arc::new(move || dialog_ref.load(Ordering::SeqCst)),
            resolve_color: Some(Arc::new(|color| match color {
                "bg" => Some([10, 20, 30, 255]),
                "rgb(1, 2, 3)" => Some([1, 2, 3, 128]),
                "transparent" => Some([0, 0, 0, 0]),
                _ => None,
            })),
            snapshot_codec: Some(codec.clone()),
        });

        let EmbedViewHandle::Native(ctrl) = embeds.view(EmbedProps {
            id: Some("e1".to_owned()),
            visible: true,
            frozen: false,
            radius: Some(8.0),
            background: Some("bg".to_owned()),
            class: None,
        }) else {
            panic!("expected native embed");
        };

        let env = EmbedMeasureEnv {
            rect: Some(DomRect::from_xywh(10.0, 20.0, 100.0, 50.0)),
            viewport_width: 800.0,
            viewport_height: 600.0,
            device_pixel_ratio: 2.0,
            backdrop_color: "bg".to_owned(),
            ancestor_box_shadows: vec!["rgb(1, 2, 3) 0px 0px 0px 1px".to_owned()],
            overlays: Vec::new(),
            now_ms: 1000.0,
        };

        assert!(ctrl.measure(&env).is_none());
        assert_eq!(bridge.calls().len(), 1);
        let (id, layout) = bridge.calls()[0].clone();
        assert_eq!(id, "e1");
        let layout = layout.unwrap();
        assert!(layout.visible);
        assert_eq!(
            layout.bounds,
            Some(BridgeBounds {
                x: 20,
                y: 40,
                width: 200,
                height: 100,
            })
        );
        assert_eq!(
            layout.viewport,
            Some(BridgeViewport {
                width: 1600,
                height: 1200,
            })
        );
        assert_eq!(layout.radius, Some(16));
        assert_eq!(layout.background, Some([10, 20, 30, 255]));
        assert_eq!(
            layout.border,
            Some(BridgeBorder {
                color: [1, 2, 3, 128],
                width: 2.0,
            })
        );

        // Identical measure is coalesced (no duplicate bridge call).
        assert!(ctrl.measure(&env).is_none());
        assert_eq!(bridge.calls().len(), 1);

        // Floating overlay covers embed -> freezes, native view stays visible until Element Timing!
        let mut covered_env = env.clone();
        covered_env.overlays = vec![FloatingOverlay {
            rect: DomRect::from_xywh(50.0, 30.0, 40.0, 40.0),
            is_tooltip: false,
        }];
        let freeze_fut = ctrl.measure(&covered_env).expect("freeze started");
        freeze_fut.await;
        let snap = ctrl.snapshot().expect("snapshot captured");
        assert_eq!(snap.id, "e1");
        assert!(!snap.presented);
        assert_eq!(ctrl.visible_snapshot_url().as_deref(), Some("blob:snap-1"));

        // Before Element Timing reports presentation, native view is still visible.
        assert!(ctrl.measure(&covered_env).is_none());
        assert_eq!(bridge.calls().len(), 1);

        // Element Timing reports the snapshot URL -> now native view hides!
        ctrl.on_element_timing(&["blob:snap-1"], 1020.0);
        assert!(ctrl.frame_scheduled());
        assert!(ctrl.measure(&covered_env).is_none());
        assert_eq!(bridge.calls().len(), 2);
        assert!(!bridge.calls()[1].1.as_ref().unwrap().visible);

        // Uncover -> native view becomes visible again; snapshot kept for 150ms thaw delay.
        let mut uncovered_env = env.clone();
        uncovered_env.now_ms = 1100.0;
        assert!(ctrl.measure(&uncovered_env).is_none());
        assert_eq!(bridge.calls().len(), 3);
        assert!(bridge.calls()[2].1.as_ref().unwrap().visible);
        assert!(ctrl.snapshot().is_some());

        // Before 150ms: still retained. At 1250ms: released and URL revoked.
        ctrl.poll_timers(1249.0);
        assert!(ctrl.snapshot().is_some());
        ctrl.poll_timers(1250.0);
        assert!(ctrl.snapshot().is_none());
        assert_eq!(*codec.revoked.lock().unwrap(), vec!["blob:snap-1"]);

        // Switching to a new embed ID hides the previously placed embed first.
        ctrl.set_props(
            EmbedProps {
                id: Some("e2".to_owned()),
                visible: true,
                ..Default::default()
            },
            1300.0,
        );
        assert!(ctrl.measure(&uncovered_env).is_none());
        let calls = bridge.calls();
        assert_eq!(calls[calls.len() - 2], ("e1".to_owned(), None));
        assert_eq!(calls[calls.len() - 1].0, "e2");

        // Opening a dialog immediately hides the embed on reactive update.
        dialog_open.store(true, Ordering::SeqCst);
        ctrl.on_reactive_inputs_changed(1400.0);
        assert_eq!(bridge.calls().last().unwrap(), &("e2".to_owned(), None));

        ctrl.dispose();
    }
}
