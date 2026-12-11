//! 1:1 port of `packages/app/src/settings/search-reveal.ts`.
//!
//! Headless reveal controller for one explicit settings search activation,
//! including targets mounted asynchronously by a scoped page (Rule 6: no DOM/CSS).

use crate::settings::surface::SettingsView;
use std::sync::{Arc, Mutex};

pub const SETTINGS_SEARCH_REVEAL_ANIMATION: &str = "settings-search-reveal";

/// Opaque element identifier inside a headless [`SettingsRevealRoot`].
pub type RevealNodeId = u64;

/// Value assigned to `data-search-target` when highlighting a revealed element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchRevealTargetKind {
    Row,
    Header,
}

impl SearchRevealTargetKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Header => "header",
        }
    }
}

/// Scroll alignment options matching `row.scrollIntoView({ block: "center", inline: "nearest" })`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollIntoViewOptions {
    pub block: &'static str,
    pub inline: &'static str,
}

pub const REVEAL_SCROLL_OPTIONS: ScrollIntoViewOptions = ScrollIntoViewOptions {
    block: "center",
    inline: "nearest",
};

/// Headless animation-end event mirroring DOM `AnimationEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealAnimationEvent {
    pub target: RevealNodeId,
    pub animation_name: String,
}

/// Callback invoked when the host observes a relevant DOM/layout mutation.
pub type MutationCallback = Arc<dyn Fn() + Send + Sync>;

/// Callback invoked when an animation finishes on the root subtree.
pub type AnimationEndCallback = Arc<dyn Fn(&RevealAnimationEvent) + Send + Sync>;

/// Cleanup handle returned by listener/observer registrations on [`SettingsRevealRoot`].
pub type RevealCleanup = Box<dyn FnOnce() + Send>;

/// Headless host surface mirroring the `HTMLElement` operations used by `revealSettingsSearch`.
pub trait SettingsRevealRoot: Send + Sync {
    /// Queries the currently visible settings panel (`.settings-panel:not([hidden])`).
    fn visible_panel(&self) -> Option<RevealNodeId>;

    /// Queries the target control inside `panel`:
    /// - when `target` is `Some(action)`, matches `[data-action="<action>"]`;
    /// - when `target` is `None`, matches `.settings-tab-header-row, .settings-about-intro`.
    fn query_control(&self, panel: RevealNodeId, target: Option<&str>) -> Option<RevealNodeId>;

    /// Returns whether `control` has non-empty layout geometry (`control.getClientRects().length > 0`).
    fn has_client_rects(&self, control: RevealNodeId) -> bool;

    /// Finds the closest settings row ancestor of `control`
    /// (`[data-settings-row], [data-component="settings-row"], [data-component="settings-list"] > *`).
    fn closest_settings_row(&self, control: RevealNodeId) -> Option<RevealNodeId>;

    /// Finds the tab search input inside `panel` (`.settings-tab-search input`).
    fn query_tab_search_input(&self, panel: RevealNodeId) -> Option<RevealNodeId>;

    /// Sets `panel.scrollTop = scroll_top`.
    fn set_scroll_top(&self, panel: RevealNodeId, scroll_top: f64);

    /// Calls `row.scrollIntoView(options)`.
    fn scroll_into_view(&self, row: RevealNodeId, options: ScrollIntoViewOptions);

    /// Reads an attribute on `node` (e.g. `"tabindex"`).
    fn get_attribute(&self, node: RevealNodeId, name: &str) -> Option<String>;

    /// Sets an attribute on `node`.
    fn set_attribute(&self, node: RevealNodeId, name: &str, value: &str);

    /// Removes an attribute from `node`.
    fn remove_attribute(&self, node: RevealNodeId, name: &str);

    /// Replays all subtree animations matching `animation_name` (resetting `currentTime = 0` and calling `play()`).
    fn replay_animations(&self, row: RevealNodeId, animation_name: &str);

    /// Focuses `node` with `preventScroll`.
    fn focus(&self, node: RevealNodeId, prevent_scroll: bool);

    /// Attaches an `animationend` listener on the root.
    fn add_animation_end_listener(&self, listener: AnimationEndCallback) -> RevealCleanup;

    /// Starts observing child-list, subtree, and `hidden`/`class` attribute mutations on the root.
    fn observe_mutations(&self, on_mutation: MutationCallback) -> RevealCleanup;
}

fn view_target(view: &SettingsView) -> Option<&str> {
    match view {
        SettingsView::Root { target, .. }
        | SettingsView::Server { target, .. }
        | SettingsView::Project { target, .. } => target.as_deref(),
    }
}

struct RevealState {
    disposed: bool,
    row: Option<RevealNodeId>,
    tab_index: Option<String>,
    observer_cleanup: Option<RevealCleanup>,
    animation_cleanup: Option<RevealCleanup>,
}

struct RevealInner {
    root: Arc<dyn SettingsRevealRoot>,
    view: SettingsView,
    state: Mutex<RevealState>,
}

impl RevealInner {
    fn restore(&self) {
        let restore_args = {
            let mut state = self.state.lock().unwrap();
            let row = state.row.take();
            let tab_index = state.tab_index.clone();
            row.map(|id| (id, tab_index))
        };

        let Some((row, tab_index)) = restore_args else {
            return;
        };

        self.root.remove_attribute(row, "data-search-target");
        match tab_index {
            None => self.root.remove_attribute(row, "tabindex"),
            Some(previous) => self.root.set_attribute(row, "tabindex", &previous),
        }
    }

    fn finish(&self, event: &RevealAnimationEvent) {
        let matches_row = {
            let state = self.state.lock().unwrap();
            state.row == Some(event.target)
        };
        if matches_row && event.animation_name == SETTINGS_SEARCH_REVEAL_ANIMATION {
            self.restore();
        }
    }

    fn reveal(&self) -> bool {
        if self.state.lock().unwrap().disposed {
            return true;
        }

        let Some(panel) = self.root.visible_panel() else {
            return false;
        };
        let target = view_target(&self.view);
        let Some(control) = self.root.query_control(panel, target) else {
            return false;
        };
        if !self.root.has_client_rects(control) {
            return false;
        }

        let row = self.root.closest_settings_row(control).unwrap_or(control);

        if target.is_none() {
            self.root.set_scroll_top(panel, 0.0);
        } else {
            self.root.scroll_into_view(row, REVEAL_SCROLL_OPTIONS);
        }

        let previous_tab_index = self.root.get_attribute(row, "tabindex");
        {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return true;
            }
            state.row = Some(row);
            state.tab_index = previous_tab_index;
        }

        let target_kind = if target.is_some() {
            SearchRevealTargetKind::Row
        } else {
            SearchRevealTargetKind::Header
        };
        self.root
            .set_attribute(row, "data-search-target", target_kind.as_str());

        // Selecting another result can reuse the same header before paint clears the attribute.
        self.root
            .replay_animations(row, SETTINGS_SEARCH_REVEAL_ANIMATION);

        if !matches!(self.view, SettingsView::Root { .. }) {
            let focus = if target.is_some() {
                row
            } else {
                self.root.query_tab_search_input(panel).unwrap_or(row)
            };
            if focus == row {
                self.root.set_attribute(row, "tabindex", "-1");
            }
            self.root.focus(focus, true);
        }

        true
    }

    fn disconnect_observer(&self) {
        let cleanup = self.state.lock().unwrap().observer_cleanup.take();
        if let Some(stop) = cleanup {
            stop();
        }
    }

    fn start_or_observe(self: &Arc<Self>) {
        if self.reveal() {
            return;
        }
        let weak = Arc::downgrade(self);
        let cleanup = self.root.observe_mutations(Arc::new(move || {
            if let Some(inner) = weak.upgrade()
                && inner.reveal()
            {
                inner.disconnect_observer();
            }
        }));
        let stray = {
            let mut state = self.state.lock().unwrap();
            if state.disposed || state.row.is_some() {
                Some(cleanup)
            } else {
                state.observer_cleanup = Some(cleanup);
                None
            }
        };
        if let Some(stop) = stray {
            stop();
        }
    }

    fn dispose(&self) {
        let (observer_cleanup, animation_cleanup) = {
            let mut state = self.state.lock().unwrap();
            state.disposed = true;
            (state.observer_cleanup.take(), state.animation_cleanup.take())
        };
        if let Some(stop) = observer_cleanup {
            stop();
        }
        if let Some(stop) = animation_cleanup {
            stop();
        }
        self.restore();
    }
}

/// Active reveal handle returned by [`reveal_settings_search`].
#[derive(Clone)]
pub struct RevealSettingsSearchHandle {
    inner: Arc<RevealInner>,
}

impl RevealSettingsSearchHandle {
    /// Runs the deferred initial reveal attempt (mirroring `queueMicrotask`).
    pub fn flush(&self) {
        self.inner.start_or_observe();
    }

    /// Disposes the reveal controller, disconnecting listeners/observers and restoring row attributes.
    pub fn dispose(&self) {
        self.inner.dispose();
    }

    pub fn is_disposed(&self) -> bool {
        self.inner.state.lock().unwrap().disposed
    }

    pub fn is_observing(&self) -> bool {
        self.inner.state.lock().unwrap().observer_cleanup.is_some()
    }

    pub fn revealed_row(&self) -> Option<RevealNodeId> {
        self.inner.state.lock().unwrap().row
    }
}

/// Creates a reveal controller without running the initial microtask attempt yet.
/// Call [`RevealSettingsSearchHandle::flush`] to simulate `queueMicrotask`.
pub fn create_settings_search_reveal(
    root: Arc<dyn SettingsRevealRoot>,
    view: SettingsView,
) -> RevealSettingsSearchHandle {
    let inner = Arc::new(RevealInner {
        root: Arc::clone(&root),
        view,
        state: Mutex::new(RevealState {
            disposed: false,
            row: None,
            tab_index: None,
            observer_cleanup: None,
            animation_cleanup: None,
        }),
    });

    let weak = Arc::downgrade(&inner);
    let animation_cleanup = root.add_animation_end_listener(Arc::new(move |event| {
        if let Some(inner) = weak.upgrade() {
            inner.finish(event);
        }
    }));
    inner.state.lock().unwrap().animation_cleanup = Some(animation_cleanup);

    RevealSettingsSearchHandle { inner }
}

/// Reveals one explicit search activation, including targets mounted by an asynchronous scoped page.
pub fn reveal_settings_search(
    root: Arc<dyn SettingsRevealRoot>,
    view: SettingsView,
) -> RevealSettingsSearchHandle {
    let handle = create_settings_search_reveal(root, view);
    handle.flush();
    handle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::surface::{SettingsRootTab, SettingsServerTab};
    use std::collections::HashMap;

    #[derive(Default)]
    struct StubRootState {
        visible_panel: Option<RevealNodeId>,
        controls: HashMap<(RevealNodeId, Option<String>), RevealNodeId>,
        rects: HashMap<RevealNodeId, bool>,
        rows: HashMap<RevealNodeId, RevealNodeId>,
        search_inputs: HashMap<RevealNodeId, RevealNodeId>,
        attrs: HashMap<(RevealNodeId, String), String>,
        scroll_tops: Vec<(RevealNodeId, f64)>,
        scrolled_into_view: Vec<(RevealNodeId, ScrollIntoViewOptions)>,
        replayed: Vec<(RevealNodeId, String)>,
        focused: Vec<(RevealNodeId, bool)>,
        mutation_listener: Option<MutationCallback>,
        animation_listener: Option<AnimationEndCallback>,
    }

    #[derive(Default)]
    struct StubRoot {
        state: Mutex<StubRootState>,
    }

    impl StubRoot {
        fn trigger_mutation(&self) {
            let cb = self.state.lock().unwrap().mutation_listener.clone();
            if let Some(cb) = cb {
                cb();
            }
        }

        fn trigger_animation_end(&self, target: RevealNodeId, animation_name: &str) {
            let cb = self.state.lock().unwrap().animation_listener.clone();
            if let Some(cb) = cb {
                cb(&RevealAnimationEvent {
                    target,
                    animation_name: animation_name.to_owned(),
                });
            }
        }

        fn attr(&self, node: RevealNodeId, name: &str) -> Option<String> {
            self.state
                .lock()
                .unwrap()
                .attrs
                .get(&(node, name.to_owned()))
                .cloned()
        }
    }

    impl SettingsRevealRoot for StubRoot {
        fn visible_panel(&self) -> Option<RevealNodeId> {
            self.state.lock().unwrap().visible_panel
        }

        fn query_control(
            &self,
            panel: RevealNodeId,
            target: Option<&str>,
        ) -> Option<RevealNodeId> {
            self.state
                .lock()
                .unwrap()
                .controls
                .get(&(panel, target.map(str::to_owned)))
                .copied()
        }

        fn has_client_rects(&self, control: RevealNodeId) -> bool {
            self.state
                .lock()
                .unwrap()
                .rects
                .get(&control)
                .copied()
                .unwrap_or(false)
        }

        fn closest_settings_row(&self, control: RevealNodeId) -> Option<RevealNodeId> {
            self.state.lock().unwrap().rows.get(&control).copied()
        }

        fn query_tab_search_input(&self, panel: RevealNodeId) -> Option<RevealNodeId> {
            self.state
                .lock()
                .unwrap()
                .search_inputs
                .get(&panel)
                .copied()
        }

        fn set_scroll_top(&self, panel: RevealNodeId, scroll_top: f64) {
            self.state.lock().unwrap().scroll_tops.push((panel, scroll_top));
        }

        fn scroll_into_view(&self, row: RevealNodeId, options: ScrollIntoViewOptions) {
            self.state
                .lock()
                .unwrap()
                .scrolled_into_view
                .push((row, options));
        }

        fn get_attribute(&self, node: RevealNodeId, name: &str) -> Option<String> {
            self.state
                .lock()
                .unwrap()
                .attrs
                .get(&(node, name.to_owned()))
                .cloned()
        }

        fn set_attribute(&self, node: RevealNodeId, name: &str, value: &str) {
            self.state
                .lock()
                .unwrap()
                .attrs
                .insert((node, name.to_owned()), value.to_owned());
        }

        fn remove_attribute(&self, node: RevealNodeId, name: &str) {
            self.state
                .lock()
                .unwrap()
                .attrs
                .remove(&(node, name.to_owned()));
        }

        fn replay_animations(&self, row: RevealNodeId, animation_name: &str) {
            self.state
                .lock()
                .unwrap()
                .replayed
                .push((row, animation_name.to_owned()));
        }

        fn focus(&self, node: RevealNodeId, prevent_scroll: bool) {
            self.state.lock().unwrap().focused.push((node, prevent_scroll));
        }

        fn add_animation_end_listener(&self, listener: AnimationEndCallback) -> RevealCleanup {
            self.state.lock().unwrap().animation_listener = Some(listener);
            Box::new(|| {})
        }

        fn observe_mutations(&self, on_mutation: MutationCallback) -> RevealCleanup {
            self.state.lock().unwrap().mutation_listener = Some(on_mutation);
            Box::new(|| {})
        }
    }

    #[test]
    fn reveals_async_target_row_focuses_non_root_and_restores_on_animation_end() {
        let root = Arc::new(StubRoot::default());
        let view = SettingsView::Server {
            server: "local".to_owned(),
            tab: SettingsServerTab::General,
            subtab: None,
            target: Some("settings-shell".to_owned()),
            search_activation: Some(1),
        };

        let handle = reveal_settings_search(root.clone(), view);
        assert!(handle.is_observing());
        assert_eq!(handle.revealed_row(), None);

        // Mount panel + control asynchronously with pre-existing tabindex="0".
        {
            let mut s = root.state.lock().unwrap();
            s.visible_panel = Some(10);
            s.controls
                .insert((10, Some("settings-shell".to_owned())), 20);
            s.rects.insert(20, true);
            s.rows.insert(20, 30);
            s.attrs.insert((30, "tabindex".to_owned()), "0".to_owned());
        }
        root.trigger_mutation();

        assert!(!handle.is_observing());
        assert_eq!(handle.revealed_row(), Some(30));
        assert_eq!(root.attr(30, "data-search-target").as_deref(), Some("row"));
        assert_eq!(root.attr(30, "tabindex").as_deref(), Some("-1"));

        {
            let s = root.state.lock().unwrap();
            assert_eq!(s.scrolled_into_view, vec![(30, REVEAL_SCROLL_OPTIONS)]);
            assert_eq!(
                s.replayed,
                vec![(30, SETTINGS_SEARCH_REVEAL_ANIMATION.to_owned())]
            );
            assert_eq!(s.focused, vec![(30, true)]);
        }

        // Unrelated animation does not clear the target.
        root.trigger_animation_end(30, "other-animation");
        assert_eq!(handle.revealed_row(), Some(30));

        // Matching animation end restores original tabindex and clears data-search-target.
        root.trigger_animation_end(30, SETTINGS_SEARCH_REVEAL_ANIMATION);
        assert_eq!(handle.revealed_row(), None);
        assert_eq!(root.attr(30, "data-search-target"), None);
        assert_eq!(root.attr(30, "tabindex").as_deref(), Some("0"));
    }

    #[test]
    fn reveals_header_scrolls_to_top_and_focuses_tab_search_input_on_non_root() {
        let root = Arc::new(StubRoot::default());
        {
            let mut s = root.state.lock().unwrap();
            s.visible_panel = Some(1);
            s.controls.insert((1, None), 2);
            s.rects.insert(2, true);
            s.search_inputs.insert(1, 99);
        }

        let handle = reveal_settings_search(
            root.clone(),
            SettingsView::Server {
                server: "remote".to_owned(),
                tab: SettingsServerTab::Models,
                subtab: None,
                target: None,
                search_activation: Some(2),
            },
        );
        assert_eq!(handle.revealed_row(), Some(2));
        assert_eq!(root.attr(2, "data-search-target").as_deref(), Some("header"));
        // Tab search input receives focus instead of row, so row tabindex is untouched.
        assert_eq!(root.attr(2, "tabindex"), None);
        {
            let s = root.state.lock().unwrap();
            assert_eq!(s.scroll_tops, vec![(1, 0.0)]);
            assert_eq!(s.focused, vec![(99, true)]);
        }

        handle.dispose();
        assert!(handle.is_disposed());
        assert_eq!(root.attr(2, "data-search-target"), None);
    }

    #[test]
    fn root_view_does_not_steal_focus_and_disposing_before_flush_is_a_noop() {
        let root = Arc::new(StubRoot::default());
        {
            let mut s = root.state.lock().unwrap();
            s.visible_panel = Some(1);
            s.controls.insert((1, Some("settings-theme".to_owned())), 2);
            s.rects.insert(2, true);
        }

        // Disposing before flush prevents any reveal work.
        let deferred = create_settings_search_reveal(
            root.clone(),
            SettingsView::Root {
                tab: SettingsRootTab::Appearance.into(),
                subtab: None,
                target: Some("settings-theme".to_owned()),
                search_activation: Some(1),
            },
        );
        deferred.dispose();
        deferred.flush();
        assert_eq!(deferred.revealed_row(), None);
        assert!(root.state.lock().unwrap().scrolled_into_view.is_empty());

        // Active root reveal highlights without focusing.
        let handle = reveal_settings_search(
            root.clone(),
            SettingsView::Root {
                tab: SettingsRootTab::Appearance.into(),
                subtab: None,
                target: Some("settings-theme".to_owned()),
                search_activation: Some(2),
            },
        );
        assert_eq!(handle.revealed_row(), Some(2));
        assert!(root.state.lock().unwrap().focused.is_empty());
        assert_eq!(root.attr(2, "tabindex"), None);
    }
}
