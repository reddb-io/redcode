//! 1:1 port of `packages/gui-extensions/src/sdk/solid.ts`.
//!
//! Headless Rust equivalents of the SolidJS extension contexts (`ExtensionContext`,
//! `LifetimeContext`, `PanelContext`, `DrawerContext`), hooks (`use_extension`,
//! `bind_extension`, `use_panel`, `use_drawer`), and idle scheduler (`on_idle`).

use super::context::Context;
use super::core::OnceCleanup;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Default delay used by [`on_idle`], matching the 200ms fallback timeout in `solid.ts`.
pub const IDLE_TIMEOUT_MS: u64 = 200;

thread_local! {
    static EXTENSION_SLOT: RefCell<Option<Arc<dyn Context>>> = const { RefCell::new(None) };
    static LIFETIME_SLOT: RefCell<Option<LifetimeState>> = const { RefCell::new(None) };
    static PANEL_SLOT: RefCell<Option<PanelFrame>> = const { RefCell::new(None) };
    static DRAWER_SLOT: RefCell<Option<DrawerValue>> = const { RefCell::new(None) };
}

struct SlotGuard<T: 'static> {
    slot: &'static std::thread::LocalKey<RefCell<Option<T>>>,
    previous: Option<T>,
}

impl<T: 'static> Drop for SlotGuard<T> {
    fn drop(&mut self) {
        self.slot.with(|cell| {
            *cell.borrow_mut() = self.previous.take();
        });
    }
}

fn with_slot<T: 'static, R>(
    slot: &'static std::thread::LocalKey<RefCell<Option<T>>>,
    next: Option<T>,
    run: impl FnOnce() -> R,
) -> R {
    let previous = slot.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), next));
    let _guard = SlotGuard { slot, previous };
    run()
}

/// The host provides this around every contribution it renders and in the extension's setup.
/// Read it with [`use_extension`].
pub struct ExtensionContext;

impl ExtensionContext {
    pub const ID: &'static str = "extension";

    /// Returns the currently bound extension context, if any.
    pub fn current() -> Option<Arc<dyn Context>> {
        EXTENSION_SLOT.with(|cell| cell.borrow().clone())
    }

    /// Runs `run` with `context` bound as the active extension context, restoring the previous one on exit.
    pub fn provide<R>(context: Arc<dyn Context>, run: impl FnOnce() -> R) -> R {
        with_slot(&EXTENSION_SLOT, Some(context), run)
    }

    /// Runs `run` with no active extension context.
    pub fn clear<R>(run: impl FnOnce() -> R) -> R {
        with_slot(&EXTENSION_SLOT, None, run)
    }
}

/// Shared lifetime flag stored in [`LifetimeContext`].
#[derive(Clone, Debug, Default)]
pub struct LifetimeState {
    ended: Arc<AtomicBool>,
}

impl LifetimeState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the scope has ended.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    /// Marks the scope as ended.
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
    }
}

/// Marks a scope that ends before the extension does, such as a `createKeyed` run.
/// The host disposes at once a registration made in a scope that already ended. Host-internal.
pub struct LifetimeContext;

impl LifetimeContext {
    pub const ID: &'static str = "lifetime";

    pub fn current() -> Option<LifetimeState> {
        LIFETIME_SLOT.with(|cell| cell.borrow().clone())
    }

    pub fn provide<R>(state: LifetimeState, run: impl FnOnce() -> R) -> R {
        with_slot(&LIFETIME_SLOT, Some(state), run)
    }

    pub fn clear<R>(run: impl FnOnce() -> R) -> R {
        with_slot(&LIFETIME_SLOT, None, run)
    }
}

/// Returns the extension's context inside a contribution: the same object setup receives.
///
/// Fails with `"useExtension must run inside an extension contribution"` outside an extension
/// contribution. A component returned by a contract must be bound with [`bind_extension`] in
/// the provider's setup; otherwise it reads the consuming extension's context.
pub fn use_extension() -> Result<Arc<dyn Context>, String> {
    ExtensionContext::current()
        .ok_or_else(|| "useExtension must run inside an extension contribution".to_owned())
}

/// A component closure bound to a providing extension's [`Context`].
pub type BoundComponent<P, R> = Arc<dyn Fn(P) -> R + Send + Sync>;

/// Binds one contract component to the providing extension's context (`bindExtension`).
///
/// Call during setup, then provide the returned component: [`use_extension`] inside it reads
/// the provider, not the extension that renders it. Fails outside an extension's owner.
pub fn bind_extension<P, R, F>(component: F) -> Result<BoundComponent<P, R>, String>
where
    P: 'static,
    R: 'static,
    F: Fn(P) -> R + Send + Sync + 'static,
{
    let context = use_extension()?;
    Ok(Arc::new(move |props: P| {
        ExtensionContext::provide(Arc::clone(&context), || component(props))
    }))
}

/// The inner sidebar preference every side panel shares, as `PanelFrame::sidebar`.
pub trait PanelSidebar: Send + Sync {
    /// The inner sidebar is open. Reactive.
    fn opened(&self) -> bool;
    /// Its width in CSS pixels. Reactive.
    fn width(&self) -> f64;
    /// False until the stored width loads, so the first layout does not animate.
    fn transition(&self) -> bool;
    /// Stores a new width in CSS pixels.
    fn resize(&self, width: f64);
    /// Opens or closes the inner sidebar.
    fn toggle(&self);
}

/// Where a panel render is placed (`PanelFrame.placement`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelPlacement {
    /// The side region, or a dock beside the timeline.
    #[default]
    Side,
    /// A dock stacked below the timeline.
    Bottom,
    /// A narrow-screen view (`Panel.mobile`), or a dock embedded in one.
    Mobile,
}

pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type PlacementAccessor = Arc<dyn Fn() -> PanelPlacement + Send + Sync>;
pub type OpenTabsAccessor = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub type ToolbarSlotAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Where a panel render is shown. Read it with [`use_panel`].
#[derive(Clone)]
pub struct PanelFrame {
    /// Region open and this tab selected.
    pub visible: BoolAccessor,
    /// Kept on screen while the region animates closed.
    pub present: BoolAccessor,
    /// Where the render is placed (`side`, `bottom`, or `mobile`).
    pub placement: PlacementAccessor,
    /// Leave room at the end of a header for the host's region toggle.
    pub reserve: BoolAccessor,
    /// Plays size animations; false while the user drags a region edge.
    pub animate: BoolAccessor,
    /// Optional host slot identifier for a dock panel's tab strip.
    pub toolbar: Option<ToolbarSlotAccessor>,
    /// Shared inner sidebar preference for side panels.
    pub sidebar: Arc<dyn PanelSidebar>,
    /// This extension's tab ids stored in the session's side strip.
    pub open: OpenTabsAccessor,
}

impl PanelFrame {
    pub fn is_visible(&self) -> bool {
        (self.visible)()
    }

    pub fn is_present(&self) -> bool {
        (self.present)()
    }

    pub fn current_placement(&self) -> PanelPlacement {
        (self.placement)()
    }

    pub fn reserves_header_space(&self) -> bool {
        (self.reserve)()
    }

    pub fn animates(&self) -> bool {
        (self.animate)()
    }

    pub fn toolbar_slot(&self) -> Option<String> {
        self.toolbar.as_ref().and_then(|get| get())
    }

    pub fn open_tabs(&self) -> Vec<String> {
        (self.open)()
    }
}

/// The host provides this around panel renders. Read it with [`use_panel`].
pub struct PanelContext;

impl PanelContext {
    pub const ID: &'static str = "panel";

    pub fn current() -> Option<PanelFrame> {
        PANEL_SLOT.with(|cell| cell.borrow().clone())
    }

    pub fn provide<R>(frame: PanelFrame, run: impl FnOnce() -> R) -> R {
        with_slot(&PANEL_SLOT, Some(frame), run)
    }

    pub fn clear<R>(run: impl FnOnce() -> R) -> R {
        with_slot(&PANEL_SLOT, None, run)
    }
}

/// Where the current panel render is shown. Fails outside a `Panel::render`.
pub fn use_panel() -> Result<PanelFrame, String> {
    PanelContext::current().ok_or_else(|| "usePanel must run inside a panel render".to_owned())
}

/// Content descriptor passed to [`DrawerValue::open`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawerView {
    /// The drawer's title while the content shows.
    pub title: String,
    /// Headless view descriptor for the content to show.
    pub content: String,
    /// Identifier of the trigger that receives focus when the back control returns.
    pub trigger: String,
}

pub type DrawerCloseFn = Arc<dyn Fn() + Send + Sync>;
pub type DrawerOpenFn = Arc<dyn Fn(DrawerView) + Send + Sync>;

/// Value stored in [`DrawerContext`] around a panel shown in a narrow-screen drawer.
#[derive(Clone)]
pub struct DrawerValue {
    /// Closes the drawer.
    pub close: DrawerCloseFn,
    /// Shows content in place of the drawer's view, with a back control.
    pub open: DrawerOpenFn,
}

impl DrawerValue {
    pub fn close(&self) {
        (self.close)();
    }

    pub fn open(&self, view: DrawerView) {
        (self.open)(view);
    }
}

/// The host provides this around a panel it shows in a narrow-screen drawer
/// (`MobileViewKind::Drawer`).
pub struct DrawerContext;

impl DrawerContext {
    pub const ID: &'static str = "drawer";

    pub fn current() -> Option<DrawerValue> {
        DRAWER_SLOT.with(|cell| cell.borrow().clone())
    }

    pub fn provide<R>(drawer: DrawerValue, run: impl FnOnce() -> R) -> R {
        with_slot(&DRAWER_SLOT, Some(drawer), run)
    }

    pub fn clear<R>(run: impl FnOnce() -> R) -> R {
        with_slot(&DRAWER_SLOT, None, run)
    }
}

/// The drawer showing this panel, or `None` outside one.
pub fn use_drawer() -> Option<DrawerValue> {
    DrawerContext::current()
}

/// Runs `work` after an idle delay ([`IDLE_TIMEOUT_MS`]), returning an idempotent cleanup handle
/// that cancels the scheduled work if it has not run yet (`onIdle` in `solid.ts`).
pub fn on_idle<F>(work: F) -> OnceCleanup
where
    F: FnOnce() + Send + 'static,
{
    on_idle_after(Duration::from_millis(IDLE_TIMEOUT_MS), work)
}

fn on_idle_after<F>(delay: Duration, work: F) -> OnceCleanup
where
    F: FnOnce() + Send + 'static,
{
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_task = Arc::clone(&cancelled);

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        let join = handle.spawn(async move {
            tokio::time::sleep(delay).await;
            if !cancelled_task.load(Ordering::SeqCst) {
                work();
            }
        });
        return OnceCleanup::new(move || {
            cancelled.store(true, Ordering::SeqCst);
            join.abort();
        });
    }

    let state = Arc::new((Mutex::new(false), Condvar::new()));
    let state_thread = Arc::clone(&state);
    std::thread::spawn(move || {
        let (lock, cvar) = &*state_thread;
        let guard = lock.lock().unwrap();
        let (guard, _) = cvar.wait_timeout_while(guard, delay, |aborted| !*aborted).unwrap();
        let aborted = *guard || cancelled_task.load(Ordering::SeqCst);
        drop(guard);
        if !aborted {
            work();
        }
    });

    OnceCleanup::new(move || {
        cancelled.store(true, Ordering::SeqCst);
        let (lock, cvar) = &*state;
        *lock.lock().unwrap() = true;
        cvar.notify_all();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::{
        Appearance, Desktop, DialogHandle, DialogOpenOptions, DialogRenderFn, Dialogs, FontKind,
        HostBoolFuture, HostVoidFuture, KeyEventInput, Keybinds, Layout, LinkExistsFuture, Links,
        Locale, RemoveStoreOptions, Review, Router, SaveFileInput, Screen, ServerRef, Servers,
        SessionRef, Sessions, Storage, StoreOptions, System, Workspaces, WritingDirection,
    };
    use crate::gui_extensions::sdk::core::{
        BaseContext, Build, Cleanup, Params, Persisted, Token,
    };
    use crate::gui_extensions::sdk::registries::Link;
    use crate::gui_extensions::sdk::{AbortSignal, Embeds, MountedSession, SessionScreen};
    use crate::runtime::extension::embeds::{EmbedsInput, create_embeds};
    use crate::runtime::extension::host_apis::{
        DockPlacement, OpenOptions, PanelState, ReviewAction, ReviewAnnotationSource, ReviewLens,
        ScrollOffset, WorkspaceRemovedHandler,
    };
    use crate::schema::session::Info as SessionInfo;
    use serde_json::Value;
    use std::any::Any;
    use std::sync::atomic::AtomicUsize;

    struct DummyLayout;
    impl Layout for DummyLayout {
        fn narrow(&self) -> bool {
            false
        }
        fn ready(&self) -> bool {
            false
        }
        fn open(&self, _: &str, _: &SessionRef, _: Option<OpenOptions>) {}
        fn close(&self, _: &str, _: &SessionRef) {}
        fn toggle(&self, _: &str, _: &SessionRef) {}
        fn state(&self, _: &str, _: &SessionRef) -> PanelState {
            PanelState::Closed
        }
        fn stored(&self, _: &SessionRef) -> Vec<String> {
            Vec::new()
        }
        fn side_opened(&self, _: &SessionRef) -> bool {
            false
        }
        fn side_toggle(&self, _: &SessionRef) {}
        fn sidebar_opened(&self) -> bool {
            true
        }
        fn dock_opened(&self, _: &SessionRef) -> bool {
            false
        }
        fn dock_placement(&self) -> DockPlacement {
            DockPlacement::Side
        }
        fn scroll_get(&self, _: &SessionRef, _: &str) -> Option<ScrollOffset> {
            None
        }
        fn scroll_set(&self, _: &SessionRef, _: &str, _: ScrollOffset) {}
        fn settings(&self, _: Option<&str>) {}
        fn project(&self, _: &str, _: &str) {}
    }

    struct DummySessions;
    impl Sessions for DummySessions {
        fn list(&self) -> Vec<SessionRef> {
            Vec::new()
        }
        fn current(&self) -> Option<MountedSession> {
            None
        }
        fn open(&self, _: &str, _: &SessionInfo) {}
    }

    struct DummyScreen;
    impl Screen for DummyScreen {
        fn current(&self) -> Option<SessionScreen> {
            None
        }
    }

    struct DummyPersisted;
    impl Persisted<Value> for DummyPersisted {
        fn value(&self) -> Option<Value> {
            None
        }
        fn ready(&self) -> bool {
            false
        }
        fn update(&self, _: Box<dyn FnOnce(&mut Value)>) {}
        fn set(&self, _: Value) {}
    }

    struct DummyStorage;
    impl Storage for DummyStorage {
        fn store(&self, _: &str, _: StoreOptions) -> Arc<dyn Persisted<Value> + Send + Sync> {
            Arc::new(DummyPersisted)
        }
        fn memory(&self, _: &str, initial: Value) -> Arc<Mutex<Value>> {
            Arc::new(Mutex::new(initial))
        }
        fn remove(&self, _: &str, _: Option<RemoveStoreOptions>) {}
    }

    struct DummySystem;
    impl System for DummySystem {
        fn copy(&self, _: &str) -> HostVoidFuture {
            Box::pin(async { Ok(()) })
        }
        fn save(&self, _: SaveFileInput) -> HostBoolFuture {
            Box::pin(async { Ok(true) })
        }
        fn open_external(&self, _: &str) {}
    }

    struct DummyDialogHandle;
    impl DialogHandle for DummyDialogHandle {
        fn close(&self) {}
    }

    struct DummyDialogs;
    impl Dialogs for DummyDialogs {
        fn open(&self, _: DialogRenderFn, _: Option<DialogOpenOptions>) -> Arc<dyn DialogHandle> {
            Arc::new(DummyDialogHandle)
        }
        fn active(&self) -> bool {
            false
        }
    }

    struct DummyLinks;
    impl Links for DummyLinks {
        fn open(&self, _: &Link) -> bool {
            false
        }
        fn exists(&self, _: &Link) -> LinkExistsFuture {
            Box::pin(async { false })
        }
    }

    struct DummyLocale;
    impl Locale for DummyLocale {
        fn locale(&self) -> String {
            "en".to_owned()
        }
        fn direction(&self) -> WritingDirection {
            WritingDirection::Ltr
        }
        fn set_direction(&self, _: WritingDirection) {}
    }

    struct DummyAppearance;
    impl Appearance for DummyAppearance {
        fn font(&self, _: FontKind) -> String {
            "monospace".to_owned()
        }
    }

    struct DummyRouter;
    impl Router for DummyRouter {
        fn routing(&self) -> bool {
            false
        }
        fn path(&self) -> String {
            String::new()
        }
    }

    struct DummyKeybinds;
    impl Keybinds for DummyKeybinds {
        fn keybind(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn keys(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn matches(&self, _: &str, _: &KeyEventInput) -> bool {
            false
        }
    }

    struct DummyServers;
    impl Servers for DummyServers {
        fn list(&self) -> Vec<String> {
            Vec::new()
        }
        fn get(&self, _: &str) -> Option<ServerRef> {
            None
        }
    }

    struct DummyWorkspaces;
    impl Workspaces for DummyWorkspaces {
        fn on_remove(&self, _: WorkspaceRemovedHandler) -> Cleanup {
            Box::new(|| {})
        }
    }

    struct DummyReview;
    impl Review for DummyReview {
        fn lens(&self, _: ReviewLens) -> Cleanup {
            Box::new(|| {})
        }
        fn annotations(&self, _: ReviewAnnotationSource) -> Cleanup {
            Box::new(|| {})
        }
        fn action(&self, _: ReviewAction) -> Cleanup {
            Box::new(|| {})
        }
    }

    struct FakeContext {
        id: String,
        signal: AbortSignal,
        layout: DummyLayout,
        sessions: DummySessions,
        screen: DummyScreen,
        storage: DummyStorage,
        system: DummySystem,
        dialogs: DummyDialogs,
        links: DummyLinks,
        embeds: Embeds,
        build: Build,
        locale: DummyLocale,
        appearance: DummyAppearance,
        router: DummyRouter,
        keybinds: DummyKeybinds,
        servers: DummyServers,
        workspaces: DummyWorkspaces,
        review: DummyReview,
    }

    impl FakeContext {
        #[allow(clippy::new_ret_no_self)]
        fn new(id: &str) -> Arc<dyn Context> {
            Arc::new(Self {
                id: id.to_owned(),
                signal: AbortSignal::new(),
                layout: DummyLayout,
                sessions: DummySessions,
                screen: DummyScreen,
                storage: DummyStorage,
                system: DummySystem,
                dialogs: DummyDialogs,
                links: DummyLinks,
                embeds: create_embeds(EmbedsInput {
                    bridge: None,
                    zoom: Arc::new(|| 1.0),
                    dialog: Arc::new(|| false),
                    resolve_color: None,
                    snapshot_codec: None,
                }),
                build: Build::default(),
                locale: DummyLocale,
                appearance: DummyAppearance,
                router: DummyRouter,
                keybinds: DummyKeybinds,
                servers: DummyServers,
                workspaces: DummyWorkspaces,
                review: DummyReview,
            })
        }
    }

    impl BaseContext for FakeContext {
        fn id(&self) -> &str {
            &self.id
        }
        fn t(&self, key: &str, _: Option<&Params>) -> String {
            key.to_owned()
        }
        fn plural(&self, key: &str, _: u64, _: Option<&Params>) -> String {
            key.to_owned()
        }
    }

    impl Context for FakeContext {
        fn signal(&self) -> &AbortSignal {
            &self.signal
        }
        fn provide_erased(&self, _: &Token, _: Arc<dyn Any + Send + Sync>) -> Result<Cleanup, String> {
            Ok(Box::new(|| {}))
        }
        fn layout(&self) -> &dyn Layout {
            &self.layout
        }
        fn sessions(&self) -> &dyn Sessions {
            &self.sessions
        }
        fn screen(&self) -> &dyn Screen {
            &self.screen
        }
        fn storage(&self) -> &dyn Storage {
            &self.storage
        }
        fn system(&self) -> &dyn System {
            &self.system
        }
        fn desktop(&self) -> Option<&dyn Desktop> {
            None
        }
        fn dialogs(&self) -> &dyn Dialogs {
            &self.dialogs
        }
        fn links(&self) -> &dyn Links {
            &self.links
        }
        fn embeds(&self) -> &Embeds {
            &self.embeds
        }
        fn build(&self) -> &Build {
            &self.build
        }
        fn locale(&self) -> &dyn Locale {
            &self.locale
        }
        fn appearance(&self) -> &dyn Appearance {
            &self.appearance
        }
        fn router(&self) -> &dyn Router {
            &self.router
        }
        fn keybinds(&self) -> &dyn Keybinds {
            &self.keybinds
        }
        fn servers(&self) -> &dyn Servers {
            &self.servers
        }
        fn workspaces(&self) -> &dyn Workspaces {
            &self.workspaces
        }
        fn review(&self) -> &dyn Review {
            &self.review
        }
    }

    struct StubSidebar {
        opened: Mutex<bool>,
        width: Mutex<f64>,
    }

    impl PanelSidebar for StubSidebar {
        fn opened(&self) -> bool {
            *self.opened.lock().unwrap()
        }
        fn width(&self) -> f64 {
            *self.width.lock().unwrap()
        }
        fn transition(&self) -> bool {
            true
        }
        fn resize(&self, width: f64) {
            *self.width.lock().unwrap() = width;
        }
        fn toggle(&self) {
            let mut guard = self.opened.lock().unwrap();
            *guard = !*guard;
        }
    }

    #[test]
    fn use_extension_and_bind_extension_preserve_provider_context() {
        assert_eq!(
            use_extension().err().as_deref(),
            Some("useExtension must run inside an extension contribution")
        );
        assert_eq!(
            bind_extension(|x: usize| x).err().as_deref(),
            Some("useExtension must run inside an extension contribution")
        );

        let provider = FakeContext::new("file");
        let consumer = FakeContext::new("review");

        let bound = ExtensionContext::provide(Arc::clone(&provider), || {
            assert_eq!(use_extension().unwrap().id(), "file");
            bind_extension(|suffix: &'static str| {
                format!("{}:{suffix}", use_extension().unwrap().id())
            })
            .unwrap()
        });

        // Outside any provider, bound component still sees "file".
        assert!(ExtensionContext::current().is_none());
        assert_eq!(bound("tree"), "file:tree");
        assert!(ExtensionContext::current().is_none());

        // Inside consumer "review", bound component still sees "file" and restores "review" after.
        ExtensionContext::provide(Arc::clone(&consumer), || {
            assert_eq!(use_extension().unwrap().id(), "review");
            assert_eq!(bound("item"), "file:item");
            assert_eq!(use_extension().unwrap().id(), "review");
        });
    }

    #[test]
    fn lifetime_panel_and_drawer_contexts_round_trip() {
        assert!(LifetimeContext::current().is_none());
        let state = LifetimeState::new();
        let state_clone = state.clone();
        LifetimeContext::provide(state, || {
            let current = LifetimeContext::current().unwrap();
            assert!(!current.ended());
            state_clone.end();
            assert!(current.ended());
        });
        assert!(LifetimeContext::current().is_none());

        assert_eq!(
            use_panel().err().as_deref(),
            Some("usePanel must run inside a panel render")
        );
        let sidebar = Arc::new(StubSidebar {
            opened: Mutex::new(true),
            width: Mutex::new(260.0),
        });
        let frame = PanelFrame {
            visible: Arc::new(|| true),
            present: Arc::new(|| true),
            placement: Arc::new(|| PanelPlacement::Mobile),
            reserve: Arc::new(|| false),
            animate: Arc::new(|| true),
            toolbar: Some(Arc::new(|| Some("dock-toolbar".to_owned()))),
            sidebar,
            open: Arc::new(|| vec!["main".to_owned()]),
        };

        PanelContext::provide(frame, || {
            let active = use_panel().unwrap();
            assert!(active.is_visible());
            assert!(active.is_present());
            assert_eq!(active.current_placement(), PanelPlacement::Mobile);
            assert!(!active.reserves_header_space());
            assert!(active.animates());
            assert_eq!(active.toolbar_slot().as_deref(), Some("dock-toolbar"));
            assert_eq!(active.open_tabs(), vec!["main"]);
            assert!(active.sidebar.opened());
            active.sidebar.toggle();
            assert!(!active.sidebar.opened());
            active.sidebar.resize(320.0);
            assert_eq!(active.sidebar.width(), 320.0);
        });
        assert!(use_panel().is_err());

        assert!(use_drawer().is_none());
        let closed = Arc::new(AtomicUsize::new(0));
        let opened_titles = Arc::new(Mutex::new(Vec::<String>::new()));
        let closed_cb = Arc::clone(&closed);
        let opened_cb = Arc::clone(&opened_titles);
        let drawer = DrawerValue {
            close: Arc::new(move || {
                closed_cb.fetch_add(1, Ordering::SeqCst);
            }),
            open: Arc::new(move |view: DrawerView| {
                opened_cb.lock().unwrap().push(view.title);
            }),
        };

        DrawerContext::provide(drawer, || {
            let active = use_drawer().unwrap();
            active.open(DrawerView {
                title: "Details".to_owned(),
                content: "details-view".to_owned(),
                trigger: "btn-details".to_owned(),
            });
            active.close();
        });
        assert!(use_drawer().is_none());
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        assert_eq!(opened_titles.lock().unwrap().as_slice(), &["Details"]);
    }

    #[tokio::test]
    async fn on_idle_runs_scheduled_work_and_supports_early_cancellation() {
        let ran = Arc::new(AtomicBool::new(false));
        let ran_cb = Arc::clone(&ran);
        let _keep = on_idle_after(Duration::from_millis(15), move || {
            ran_cb.store(true, Ordering::SeqCst);
        });
        assert!(!ran.load(Ordering::SeqCst));
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(ran.load(Ordering::SeqCst));

        let cancelled_ran = Arc::new(AtomicBool::new(false));
        let cancelled_cb = Arc::clone(&cancelled_ran);
        let cancel = on_idle(move || {
            cancelled_cb.store(true, Ordering::SeqCst);
        });
        cancel.call();
        cancel.call();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(!cancelled_ran.load(Ordering::SeqCst));
    }
}
