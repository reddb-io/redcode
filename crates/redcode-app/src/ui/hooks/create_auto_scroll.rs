//! 1:1 port of `packages/ui/src/hooks/create-auto-scroll.tsx`.
//!
//! Pure headless auto-scroll controller and state machine; native scroll views
//! execute the emitted scroll commands and report layout/scroll/wheel events.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub const AUTO_SCROLL_DEFAULT_BOTTOM_THRESHOLD: f64 = 10.0;
pub const AUTO_SCROLL_SETTLE_MS: u64 = 300;
pub const AUTO_SCROLL_GUARD_MS: u64 = 1_500;
pub const AUTO_SCROLL_MIN_SCROLLABLE_DELTA: f64 = 1.0;
pub const AUTO_SCROLL_BOTTOM_EPSILON: f64 = 2.0;

pub type WorkingGetter = Arc<dyn Fn() -> bool + Send + Sync>;
pub type UserInteractedCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverflowAnchorMode {
    None,
    Auto,
    #[default]
    Dynamic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverflowAnchorStyle {
    None,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollBehavior {
    Auto,
    Smooth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollElementMetrics {
    pub scroll_height: f64,
    pub client_height: f64,
    pub scroll_top: f64,
    pub is_connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoScrollCommand {
    /// Immediate assignment (`el.scrollTop = top`) bypassing smooth scroll behavior.
    ScrollTopImmediate(f64),
    /// Smooth scroll (`el.scrollTo({ top, behavior: "smooth" })`).
    ScrollToSmooth(f64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelInput {
    pub delta_y: f64,
    /// True when the wheel target is inside a nested `[data-scrollable]` element
    /// other than the auto-scroll container itself.
    pub inside_nested_scrollable: bool,
}

#[derive(Clone)]
pub struct AutoScrollOptions {
    pub working: WorkingGetter,
    pub on_user_interacted: Option<UserInteractedCallback>,
    pub overflow_anchor: Option<OverflowAnchorMode>,
    pub bottom_threshold: Option<f64>,
}

impl Default for AutoScrollOptions {
    fn default() -> Self {
        Self {
            working: Arc::new(|| false),
            on_user_interacted: None,
            overflow_anchor: None,
            bottom_threshold: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct AutoMark {
    top: f64,
    time_ms: u64,
}

pub struct AutoScroll {
    options: AutoScrollOptions,
    settling: bool,
    settle_deadline_ms: Option<u64>,
    auto: Option<AutoMark>,
    auto_deadline_ms: Option<u64>,
    content_attached: bool,
    scroll_ref: Option<ScrollElementMetrics>,
    connected: bool,
    user_scrolled: bool,
    overflow_anchor_style: Option<OverflowAnchorStyle>,
    last_working: Option<bool>,
}

impl AutoScroll {
    pub fn new(options: AutoScrollOptions) -> Self {
        Self {
            options,
            settling: false,
            settle_deadline_ms: None,
            auto: None,
            auto_deadline_ms: None,
            content_attached: false,
            scroll_ref: None,
            connected: false,
            user_scrolled: false,
            overflow_anchor_style: None,
            last_working: None,
        }
    }

    fn threshold(&self) -> f64 {
        self.options
            .bottom_threshold
            .unwrap_or(AUTO_SCROLL_DEFAULT_BOTTOM_THRESHOLD)
    }

    fn active(&self) -> bool {
        (self.options.working)() || self.settling
    }

    fn distance_from_bottom(el: ScrollElementMetrics) -> f64 {
        el.scroll_height - el.client_height - el.scroll_top
    }

    fn can_scroll(el: ScrollElementMetrics) -> bool {
        el.scroll_height - el.client_height > AUTO_SCROLL_MIN_SCROLLABLE_DELTA
    }

    fn mark_auto(&mut self, el: ScrollElementMetrics, now_ms: u64) {
        self.auto = Some(AutoMark {
            top: (el.scroll_height - el.client_height).max(0.0),
            time_ms: now_ms,
        });
        self.auto_deadline_ms = Some(now_ms.saturating_add(AUTO_SCROLL_GUARD_MS));
    }

    fn is_auto(&mut self, el: ScrollElementMetrics, now_ms: u64) -> bool {
        let Some(mark) = self.auto else {
            return false;
        };

        if now_ms.saturating_sub(mark.time_ms) > AUTO_SCROLL_GUARD_MS {
            self.auto = None;
            self.auto_deadline_ms = None;
            return false;
        }

        (el.scroll_top - mark.top).abs() < AUTO_SCROLL_BOTTOM_EPSILON
    }

    fn update_overflow_anchor(&mut self) {
        if self.scroll_ref.is_none() {
            self.overflow_anchor_style = None;
            return;
        }

        let mode = self
            .options
            .overflow_anchor
            .unwrap_or(OverflowAnchorMode::Dynamic);

        self.overflow_anchor_style = Some(match mode {
            OverflowAnchorMode::None => OverflowAnchorStyle::None,
            OverflowAnchorMode::Auto => OverflowAnchorStyle::Auto,
            OverflowAnchorMode::Dynamic => {
                if self.user_scrolled {
                    OverflowAnchorStyle::Auto
                } else {
                    OverflowAnchorStyle::None
                }
            }
        });
    }

    fn set_user_scrolled(&mut self, value: bool) {
        if self.user_scrolled != value {
            self.user_scrolled = value;
            self.update_overflow_anchor();
        }
    }

    fn scroll_to_bottom_now(
        &mut self,
        behavior: ScrollBehavior,
        now_ms: u64,
    ) -> Option<AutoScrollCommand> {
        let el = self.scroll_ref?;
        self.mark_auto(el, now_ms);

        if behavior == ScrollBehavior::Smooth {
            return Some(AutoScrollCommand::ScrollToSmooth(el.scroll_height));
        }

        if let Some(target) = self.scroll_ref.as_mut() {
            let max_top = (target.scroll_height - target.client_height).max(0.0);
            target.scroll_top = max_top;
        }

        Some(AutoScrollCommand::ScrollTopImmediate(el.scroll_height))
    }

    fn scroll_to_bottom_inner(&mut self, force: bool, now_ms: u64) -> Option<AutoScrollCommand> {
        self.advance_time(now_ms);
        if !force && !self.active() {
            return None;
        }

        if force && self.user_scrolled {
            self.set_user_scrolled(false);
        }

        let el = self.scroll_ref?;

        if !force && self.user_scrolled {
            return None;
        }

        let distance = Self::distance_from_bottom(el);
        if distance < AUTO_SCROLL_BOTTOM_EPSILON {
            self.mark_auto(el, now_ms);
            return None;
        }

        self.scroll_to_bottom_now(ScrollBehavior::Auto, now_ms)
    }

    fn stop(&mut self) {
        let Some(el) = self.scroll_ref else {
            return;
        };

        if !Self::can_scroll(el) {
            if self.user_scrolled {
                self.set_user_scrolled(false);
            }
            return;
        }

        if self.user_scrolled {
            return;
        }

        self.set_user_scrolled(true);
        if let Some(cb) = &self.options.on_user_interacted {
            cb();
        }
    }

    pub fn scroll_ref(&mut self, el: Option<ScrollElementMetrics>) {
        self.connected = el.is_some_and(|m| m.is_connected);
        self.scroll_ref = el;
        self.update_overflow_anchor();
    }

    pub fn scroll_metrics(&self) -> Option<ScrollElementMetrics> {
        self.scroll_ref
    }

    pub fn update_scroll_metrics(&mut self, el: ScrollElementMetrics) {
        self.connected = el.is_connected;
        self.scroll_ref = Some(el);
        self.update_overflow_anchor();
    }

    pub fn content_ref(&mut self, attached: bool) {
        self.content_attached = attached;
    }

    pub fn content_attached(&self) -> bool {
        self.content_attached
    }

    pub fn overflow_anchor_style(&self) -> Option<OverflowAnchorStyle> {
        self.overflow_anchor_style
    }

    pub fn advance_time(&mut self, now_ms: u64) {
        if let Some(deadline) = self.settle_deadline_ms
            && now_ms >= deadline
        {
            self.settling = false;
            self.settle_deadline_ms = None;
        }

        if let Some(deadline) = self.auto_deadline_ms
            && now_ms >= deadline
        {
            self.auto = None;
            self.auto_deadline_ms = None;
        }
    }

    /// Mirrors the Solid effect watching `options.working()`.
    pub fn sync_working(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        let working = (self.options.working)();
        if self.last_working == Some(working) {
            return None;
        }
        self.last_working = Some(working);

        self.settling = false;
        self.settle_deadline_ms = None;

        if working {
            if !self.user_scrolled {
                return self.scroll_to_bottom_inner(true, now_ms);
            }
            return None;
        }

        self.settling = true;
        self.settle_deadline_ms = Some(now_ms.saturating_add(AUTO_SCROLL_SETTLE_MS));
        None
    }

    pub fn handle_wheel(&mut self, event: WheelInput) {
        if event.delta_y >= 0.0 {
            return;
        }
        if self.scroll_ref.is_some() && event.inside_nested_scrollable {
            return;
        }
        self.stop();
    }

    pub fn handle_scroll(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        self.advance_time(now_ms);
        let el = self.scroll_ref?;

        if !Self::can_scroll(el) {
            if self.user_scrolled {
                self.set_user_scrolled(false);
            }
            return None;
        }

        if Self::distance_from_bottom(el) < self.threshold() {
            if self.user_scrolled {
                self.set_user_scrolled(false);
            }
            return None;
        }

        if !self.user_scrolled && self.is_auto(el, now_ms) {
            return self.scroll_to_bottom_inner(false, now_ms);
        }

        self.stop();
        None
    }

    pub fn handle_interaction(&mut self, has_selection: bool, now_ms: u64) {
        self.advance_time(now_ms);
        if !self.active() {
            return;
        }
        if has_selection {
            self.stop();
        }
    }

    /// Mirrors the `createResizeObserver(() => store.contentRef, ...)` callback.
    pub fn on_content_resize(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        self.advance_time(now_ms);
        if let Some(el) = self.scroll_ref
            && !Self::can_scroll(el)
        {
            if self.user_scrolled {
                self.set_user_scrolled(false);
            }
            return None;
        }

        if !self.active() || self.user_scrolled {
            return None;
        }

        self.scroll_to_bottom_inner(false, now_ms)
    }

    /// Mirrors the `MutationObserver` reattachment effect on the nearest `<main>`.
    pub fn on_dom_mutation(
        &mut self,
        removed_scroll_ref: bool,
        added_scroll_ref: bool,
        now_ms: u64,
    ) -> Option<AutoScrollCommand> {
        self.scroll_ref?;
        if removed_scroll_ref {
            self.connected = false;
        }
        if !added_scroll_ref {
            return None;
        }
        let reattached = !self.connected;
        self.connected = true;
        if reattached {
            return self.scroll_to_bottom_inner(false, now_ms);
        }
        None
    }

    pub fn pause(&mut self) {
        self.stop();
    }

    pub fn resume(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        if self.user_scrolled {
            self.set_user_scrolled(false);
        }
        self.scroll_to_bottom_inner(true, now_ms)
    }

    pub fn scroll_to_bottom(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        self.scroll_to_bottom_inner(false, now_ms)
    }

    pub fn force_scroll_to_bottom(&mut self, now_ms: u64) -> Option<AutoScrollCommand> {
        self.scroll_to_bottom_inner(true, now_ms)
    }

    pub fn user_scrolled(&self) -> bool {
        self.user_scrolled
    }

    pub fn cleanup(&mut self) {
        self.settling = false;
        self.settle_deadline_ms = None;
        self.auto = None;
        self.auto_deadline_ms = None;
    }
}

pub fn create_auto_scroll(options: AutoScrollOptions) -> AutoScroll {
    AutoScroll::new(options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn metrics(scroll_height: f64, client_height: f64, scroll_top: f64) -> ScrollElementMetrics {
        ScrollElementMetrics {
            scroll_height,
            client_height,
            scroll_top,
            is_connected: true,
        }
    }

    #[test]
    fn follows_content_growth_while_working_and_during_settle_window() {
        let working = Arc::new(AtomicBool::new(true));
        let working_ref = Arc::clone(&working);
        let mut auto_scroll = create_auto_scroll(AutoScrollOptions {
            working: Arc::new(move || working_ref.load(Ordering::SeqCst)),
            ..AutoScrollOptions::default()
        });

        auto_scroll.scroll_ref(Some(metrics(500.0, 200.0, 100.0)));
        auto_scroll.content_ref(true);

        assert_eq!(
            auto_scroll.sync_working(0),
            Some(AutoScrollCommand::ScrollTopImmediate(500.0))
        );
        assert_eq!(auto_scroll.scroll_metrics().unwrap().scroll_top, 300.0);
        assert_eq!(
            auto_scroll.overflow_anchor_style(),
            Some(OverflowAnchorStyle::None)
        );

        // Content grows while working -> auto-follows.
        auto_scroll.update_scroll_metrics(metrics(700.0, 200.0, 300.0));
        assert_eq!(
            auto_scroll.on_content_resize(100),
            Some(AutoScrollCommand::ScrollTopImmediate(700.0))
        );

        // Working ends -> enters 300ms settling window.
        working.store(false, Ordering::SeqCst);
        assert_eq!(auto_scroll.sync_working(200), None);
        auto_scroll.update_scroll_metrics(metrics(800.0, 200.0, 500.0));
        assert_eq!(
            auto_scroll.on_content_resize(450),
            Some(AutoScrollCommand::ScrollTopImmediate(800.0))
        );

        // After settling window expires (200 + 300 = 500), no longer follows.
        auto_scroll.update_scroll_metrics(metrics(900.0, 200.0, 600.0));
        assert_eq!(auto_scroll.on_content_resize(500), None);
    }

    #[test]
    fn wheel_up_pauses_unless_inside_nested_scrollable() {
        let interacted = Arc::new(AtomicUsize::new(0));
        let interacted_ref = Arc::clone(&interacted);
        let mut auto_scroll = create_auto_scroll(AutoScrollOptions {
            working: Arc::new(|| true),
            on_user_interacted: Some(Arc::new(move || {
                interacted_ref.fetch_add(1, Ordering::SeqCst);
            })),
            ..AutoScrollOptions::default()
        });

        auto_scroll.scroll_ref(Some(metrics(500.0, 200.0, 300.0)));

        // Downward wheel does not pause.
        auto_scroll.handle_wheel(WheelInput {
            delta_y: 20.0,
            inside_nested_scrollable: false,
        });
        assert!(!auto_scroll.user_scrolled());

        // Upward wheel inside nested scrollable does not pause.
        auto_scroll.handle_wheel(WheelInput {
            delta_y: -20.0,
            inside_nested_scrollable: true,
        });
        assert!(!auto_scroll.user_scrolled());

        // Upward wheel on main container pauses and triggers callback once.
        auto_scroll.handle_wheel(WheelInput {
            delta_y: -20.0,
            inside_nested_scrollable: false,
        });
        assert!(auto_scroll.user_scrolled());
        assert_eq!(interacted.load(Ordering::SeqCst), 1);
        assert_eq!(
            auto_scroll.overflow_anchor_style(),
            Some(OverflowAnchorStyle::Auto)
        );

        // Repeated upward wheel does not double-fire callback.
        auto_scroll.handle_wheel(WheelInput {
            delta_y: -10.0,
            inside_nested_scrollable: false,
        });
        assert_eq!(interacted.load(Ordering::SeqCst), 1);

        // Resume clears user_scrolled and scrolls to bottom.
        auto_scroll.update_scroll_metrics(metrics(500.0, 200.0, 100.0));
        assert_eq!(
            auto_scroll.resume(10),
            Some(AutoScrollCommand::ScrollTopImmediate(500.0))
        );
        assert!(!auto_scroll.user_scrolled());
    }

    #[test]
    fn auto_guard_prevents_false_user_scroll_when_content_grows_before_scroll_event() {
        let mut auto_scroll = create_auto_scroll(AutoScrollOptions {
            working: Arc::new(|| true),
            ..AutoScrollOptions::default()
        });

        auto_scroll.scroll_ref(Some(metrics(500.0, 200.0, 0.0)));
        assert_eq!(
            auto_scroll.scroll_to_bottom(100),
            Some(AutoScrollCommand::ScrollTopImmediate(500.0))
        );

        // Before the async scroll event fires, new content arrives increasing scrollHeight.
        // scrollTop is still at the old bottom (300.0), matching the auto mark.
        auto_scroll.update_scroll_metrics(metrics(650.0, 200.0, 300.0));
        assert_eq!(
            auto_scroll.handle_scroll(200),
            Some(AutoScrollCommand::ScrollTopImmediate(650.0))
        );
        assert!(!auto_scroll.user_scrolled());

        // After the 1500ms guard window expires, a non-bottom scroll counts as user scroll.
        auto_scroll.update_scroll_metrics(metrics(800.0, 200.0, 450.0));
        assert_eq!(auto_scroll.handle_scroll(2_000), None);
        assert!(auto_scroll.user_scrolled());
    }

    #[test]
    fn scroll_near_bottom_and_reattachment_and_selection_behave_as_expected() {
        let mut auto_scroll = create_auto_scroll(AutoScrollOptions {
            working: Arc::new(|| true),
            bottom_threshold: Some(15.0),
            overflow_anchor: Some(OverflowAnchorMode::None),
            ..AutoScrollOptions::default()
        });

        auto_scroll.scroll_ref(Some(metrics(500.0, 200.0, 200.0)));
        assert_eq!(
            auto_scroll.overflow_anchor_style(),
            Some(OverflowAnchorStyle::None)
        );

        // Text selection while active pauses auto-scroll.
        auto_scroll.handle_interaction(true, 10);
        assert!(auto_scroll.user_scrolled());

        // Scrolling back within threshold clears user_scrolled.
        auto_scroll.update_scroll_metrics(metrics(500.0, 200.0, 290.0));
        assert_eq!(auto_scroll.handle_scroll(20), None);
        assert!(!auto_scroll.user_scrolled());

        // Detached then reattached triggers scrollToBottom(false).
        auto_scroll.update_scroll_metrics(metrics(600.0, 200.0, 100.0));
        assert_eq!(auto_scroll.on_dom_mutation(true, false, 30), None);
        assert_eq!(
            auto_scroll.on_dom_mutation(false, true, 40),
            Some(AutoScrollCommand::ScrollTopImmediate(600.0))
        );
    }
}
