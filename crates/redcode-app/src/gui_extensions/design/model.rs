//! 1:1 port of `packages/gui-extensions/src/design/model.ts`.
//!
//! Coordinates opening a session's Design review: prefers the desktop workspace when available,
//! holds pending browser-pane requests until the browser provider attaches, opens in the browser
//! pane when attached, and falls back to an external/system browser launch with localized notice
//! toasts and Basic Auth header encoding.

use crate::gui_extensions::design::state::{
    DesignReviewBrowser, DesignReviewSession, open_design_review_pane,
};
use crate::gui_extensions::sdk::core::{ParamValue, Params};
use crate::gui_extensions::sdk::{AbortSignal, Live};
use crate::util::base64::bytes_to_base64;
use crate::util::design_review::{
    FetchRequest, FetchResponse, Notice, NoticeCode, NoticeVariant, OpenDesignReviewInput,
    ReviewEndpoint, open_design_review,
};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Boxed `Send` future returned by async design review fetch operations.
pub type DesignFetchFuture = Pin<Box<dyn Future<Output = Result<FetchResponse, String>> + Send>>;

/// Callback invoked when a toast action is clicked.
pub type ToastActionCallback = Arc<dyn Fn() + Send + Sync>;

/// Optional callback invoked while a review request is held waiting for a pending browser pane.
pub type DesignWaitingCallback = Arc<dyn Fn(&DesignSessionRef) + Send + Sync>;

/// Optional workspace handler returning `true` when it opened the review itself.
pub type DesignWorkspaceHandler = Arc<dyn Fn(&DesignSessionRef) -> bool + Send + Sync>;

/// Notice code to i18n key lookup (`noticeKeys` in `design/model.ts`).
pub const fn notice_key(code: NoticeCode) -> &'static str {
    match code {
        NoticeCode::Unreachable => "notice.unreachable",
        NoticeCode::BrowserDisabled => "notice.browserDisabled",
        NoticeCode::AlreadyOpen => "notice.alreadyOpen",
        NoticeCode::Pending => "notice.pending",
        NoticeCode::Opened => "notice.opened",
        NoticeCode::LaunchFailed => "notice.launchFailed",
    }
}

/// Session details needed by [`DesignReviewOpener`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignSessionRef {
    pub id: String,
    pub server_url: String,
    pub server_password: Option<String>,
    pub server_compatible: bool,
}

impl DesignReviewSession for DesignSessionRef {
    fn id(&self) -> &str {
        &self.id
    }

    fn server_url(&self) -> &str {
        &self.server_url
    }
}

/// Pre-opened browser tab handle for web external launches (`window.open("", "_blank")`).
pub trait BrowserPopupTab: Send + Sync {
    fn is_closed(&self) -> bool;
    fn clear_opener(&self);
    fn navigate(&self, url: &str);
    fn close(&self);
}

/// Action button attached to a [`DesignToast`].
#[derive(Clone)]
pub struct DesignToastAction {
    pub label: String,
    pub on_click: ToastActionCallback,
}

/// Toast notification emitted after an external design review launch produces a [`Notice`].
#[derive(Clone)]
pub struct DesignToast {
    pub title: Option<String>,
    pub description: String,
    pub actions: Vec<DesignToastAction>,
}

/// Host context surface required by [`create_design_review`].
pub trait DesignReviewContext<B>: Send + Sync
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    fn is_desktop(&self) -> bool;
    fn signal(&self) -> AbortSignal;
    fn layout_narrow(&self) -> bool;
    fn browser(&self) -> Live<B>;
    fn t(&self, key: &str, params: Option<&Params>) -> String;
    fn open_external(&self, url: &str);
    fn open_blank_tab(&self) -> Option<Arc<dyn BrowserPopupTab>>;
    fn fetch(&self, request: FetchRequest) -> DesignFetchFuture;
    fn show_toast(&self, toast: DesignToast);
}

/// Options accepted by [`create_design_review`].
#[derive(Clone, Default)]
pub struct DesignReviewOptions {
    pub waiting: Option<DesignWaitingCallback>,
    pub workspace: Option<DesignWorkspaceHandler>,
}

struct DesignReviewInner<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    ctx: Arc<dyn DesignReviewContext<B>>,
    options: DesignReviewOptions,
    held: Mutex<Option<DesignSessionRef>>,
    last_browser_generation: Mutex<Option<u64>>,
}

impl<B> DesignReviewInner<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    fn describe(&self, notice: &Notice) -> String {
        let Some(code) = notice.code else {
            return notice.message.clone();
        };
        let mut params = BTreeMap::new();
        params.insert(
            "url".to_owned(),
            ParamValue::from(notice.url.as_deref().unwrap_or("")),
        );
        if let Some(variable) = notice.variable.as_deref().filter(|v| !v.is_empty()) {
            params.insert("variable".to_owned(), ParamValue::from(variable));
        }
        let text = self.ctx.t(notice_key(code), Some(&params));
        if let Some(network) = notice.network.as_deref().filter(|n| !n.is_empty()) {
            let mut net_params = BTreeMap::new();
            net_params.insert("network".to_owned(), ParamValue::from(network));
            format!("{text}\n{}", self.ctx.t("notice.network", Some(&net_params)))
        } else {
            text
        }
    }

    fn flush_held_on_browser(&self) -> bool {
        let mut browser = self.ctx.browser();
        let next_generation = match &browser {
            Live::Active { generation, .. } => Some(*generation),
            Live::Pending | Live::Inactive { .. } => None,
        };

        let should_run = {
            let mut guard = self.last_browser_generation.lock().unwrap();
            if *guard == next_generation {
                false
            } else {
                *guard = next_generation;
                next_generation.is_some()
            }
        };

        if !should_run {
            return false;
        }

        let held = self.held.lock().unwrap().take();
        if let Some(session) = held {
            return open_design_review_pane(&mut browser, &session);
        }
        false
    }
}

/// Opener returned by [`create_design_review`] (`DesignReviewOpener`).
pub struct DesignReviewOpener<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    inner: Arc<DesignReviewInner<B>>,
}

impl<B> Clone for DesignReviewOpener<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<B> DesignReviewOpener<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    /// Processes a change in `ctx.uses.browser` (mirrors `createKeyed(ctx.uses.browser, ...)`).
    ///
    /// When the browser provider transitions to a new active generation, any held session request
    /// is cleared and opened in the browser pane.
    pub fn on_browser_update(&self) -> bool {
        self.inner.flush_held_on_browser()
    }

    /// Returns the currently held session waiting for a pending browser provider, if any.
    pub fn held_session(&self) -> Option<DesignSessionRef> {
        self.inner.held.lock().unwrap().clone()
    }

    /// Opens the review in the desktop workspace when available, with the browser pane or system
    /// browser fallback (`open`).
    pub async fn open(&self, session: DesignSessionRef) {
        if let Some(workspace) = self.inner.options.workspace.as_ref()
            && workspace(&session)
        {
            return;
        }
        let mut browser = self.inner.ctx.browser();
        if matches!(browser, Live::Pending)
            && session.server_compatible
            && !self.inner.ctx.layout_narrow()
        {
            *self.inner.held.lock().unwrap() = Some(session.clone());
            if let Some(waiting) = self.inner.options.waiting.as_ref() {
                waiting(&session);
            }
            return;
        }
        if open_design_review_pane(&mut browser, &session) {
            return;
        }
        self.external(session).await;
    }

    /// Opens the full review in a system browser (or a pre-opened popup tab on the web), also on
    /// the desktop (`external`).
    pub async fn external(&self, session: DesignSessionRef) {
        let desktop = self.inner.ctx.is_desktop();
        let tab = if desktop {
            None
        } else {
            self.inner.ctx.open_blank_tab()
        };
        let sent = Arc::new(AtomicBool::new(false));

        let mut headers = BTreeMap::new();
        if let Some(password) = session.server_password.as_deref().filter(|p| !p.is_empty()) {
            let encoded = bytes_to_base64(format!("opencode:{password}").as_bytes());
            headers.insert("Authorization".to_owned(), format!("Basic {encoded}"));
        }
        let endpoint = ReviewEndpoint {
            url: session.server_url.clone(),
            headers,
        };

        let ctx_fetch = Arc::clone(&self.inner.ctx);
        let ctx_launch = Arc::clone(&self.inner.ctx);
        let tab_launch = tab.clone();
        let sent_launch = Arc::clone(&sent);

        let notice = open_design_review(
            OpenDesignReviewInput {
                session_id: &session.id,
                endpoint: &endpoint,
                explicit: true,
                disabled_by: None,
                report_opened: false,
            },
            move |req| ctx_fetch.fetch(req),
            move |url| {
                let ctx_launch = Arc::clone(&ctx_launch);
                let tab_launch = tab_launch.clone();
                let sent_launch = Arc::clone(&sent_launch);
                async move {
                    if desktop {
                        ctx_launch.open_external(&url);
                        return Ok(());
                    }
                    let Some(popup) = tab_launch else {
                        return Err("The browser blocked the review tab".to_owned());
                    };
                    if popup.is_closed() {
                        return Err("The browser blocked the review tab".to_owned());
                    }
                    popup.clear_opener();
                    popup.navigate(&url);
                    sent_launch.store(true, Ordering::SeqCst);
                    Ok(())
                }
            },
        )
        .await;

        if let Some(popup) = tab
            && !sent.load(Ordering::SeqCst)
        {
            popup.close();
        }

        let Some(notice) = notice else {
            return;
        };
        if self.inner.ctx.signal().is_aborted() {
            return;
        }

        let title = if notice.variant == NoticeVariant::Error {
            Some(self.inner.ctx.t("review.failed", None))
        } else {
            None
        };
        let description = self.inner.describe(&notice);
        let actions = if let Some(url) = notice.url.clone().filter(|u| !u.is_empty()) {
            let ctx_action = Arc::clone(&self.inner.ctx);
            let label = self.inner.ctx.t("review.open", None);
            vec![DesignToastAction {
                label,
                on_click: Arc::new(move || ctx_action.open_external(&url)),
            }]
        } else {
            Vec::new()
        };

        self.inner.ctx.show_toast(DesignToast {
            title,
            description,
            actions,
        });
    }
}

/// Opens the desktop workspace when available, then falls back to the session's browser pane or a
/// system browser (`createDesignReview`).
pub fn create_design_review<B>(
    ctx: Arc<dyn DesignReviewContext<B>>,
    options: Option<DesignReviewOptions>,
) -> DesignReviewOpener<B>
where
    B: DesignReviewBrowser<DesignSessionRef> + Send + 'static,
{
    let opener = DesignReviewOpener {
        inner: Arc::new(DesignReviewInner {
            ctx,
            options: options.unwrap_or_default(),
            held: Mutex::new(None),
            last_browser_generation: Mutex::new(None),
        }),
    };
    let _ = opener.on_browser_update();
    opener
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::design::i18n::en::lookup;
    use serde_json::{Value, json};
    use std::collections::VecDeque;

    const REVIEW_URL: &str = "http://127.0.0.1:4096/design/session/ses_a/review?ticket=abc";

    #[derive(Clone)]
    struct MockBrowser {
        attached: bool,
        opened: Arc<Mutex<Vec<String>>>,
    }

    impl DesignReviewBrowser<DesignSessionRef> for MockBrowser {
        fn attached(&self, _session: &DesignSessionRef) -> bool {
            self.attached
        }

        fn open(&mut self, _session: &DesignSessionRef, url: String) {
            self.opened.lock().unwrap().push(url);
        }
    }

    struct MockPopupTab {
        closed: AtomicBool,
        opener_cleared: AtomicBool,
        navigated: Mutex<Option<String>>,
    }

    impl MockPopupTab {
        fn new() -> Self {
            Self {
                closed: AtomicBool::new(false),
                opener_cleared: AtomicBool::new(false),
                navigated: Mutex::new(None),
            }
        }
    }

    impl BrowserPopupTab for MockPopupTab {
        fn is_closed(&self) -> bool {
            self.closed.load(Ordering::SeqCst)
        }

        fn clear_opener(&self) {
            self.opener_cleared.store(true, Ordering::SeqCst);
        }

        fn navigate(&self, url: &str) {
            *self.navigated.lock().unwrap() = Some(url.to_owned());
        }

        fn close(&self) {
            self.closed.store(true, Ordering::SeqCst);
        }
    }

    fn interpolate(template: &str, params: Option<&Params>) -> String {
        let mut out = template.to_owned();
        if let Some(params) = params {
            for (k, v) in params {
                let replacement = match v {
                    ParamValue::String(s) => s.clone(),
                    ParamValue::Number(n) => n.to_string(),
                    ParamValue::Bool(b) => b.to_string(),
                };
                out = out.replace(&format!("{{{{{k}}}}}"), &replacement);
            }
        }
        out
    }

    struct MockDesignContext {
        desktop: bool,
        narrow: AtomicBool,
        signal: AbortSignal,
        browser_state: Mutex<Live<MockBrowser>>,
        external_opened: Mutex<Vec<String>>,
        requests: Mutex<Vec<FetchRequest>>,
        replies: Mutex<VecDeque<Result<FetchResponse, String>>>,
        toasts: Mutex<Vec<DesignToast>>,
        next_tab: Mutex<Option<Arc<MockPopupTab>>>,
    }

    impl MockDesignContext {
        fn new(desktop: bool, browser: Live<MockBrowser>) -> Self {
            Self {
                desktop,
                narrow: AtomicBool::new(false),
                signal: AbortSignal::new(),
                browser_state: Mutex::new(browser),
                external_opened: Mutex::new(Vec::new()),
                requests: Mutex::new(Vec::new()),
                replies: Mutex::new(VecDeque::new()),
                toasts: Mutex::new(Vec::new()),
                next_tab: Mutex::new(None),
            }
        }

        fn push_json_reply(&self, body: Value) {
            self.replies.lock().unwrap().push_back(Ok(FetchResponse {
                ok: true,
                body: Some(body),
            }));
        }
    }

    impl DesignReviewContext<MockBrowser> for MockDesignContext {
        fn is_desktop(&self) -> bool {
            self.desktop
        }

        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }

        fn layout_narrow(&self) -> bool {
            self.narrow.load(Ordering::SeqCst)
        }

        fn browser(&self) -> Live<MockBrowser> {
            self.browser_state.lock().unwrap().clone()
        }

        fn t(&self, key: &str, params: Option<&Params>) -> String {
            let raw = lookup(key).unwrap_or(key);
            interpolate(raw, params)
        }

        fn open_external(&self, url: &str) {
            self.external_opened.lock().unwrap().push(url.to_owned());
        }

        fn open_blank_tab(&self) -> Option<Arc<dyn BrowserPopupTab>> {
            self.next_tab
                .lock()
                .unwrap()
                .clone()
                .map(|tab| tab as Arc<dyn BrowserPopupTab>)
        }

        fn fetch(&self, request: FetchRequest) -> DesignFetchFuture {
            self.requests.lock().unwrap().push(request);
            let reply = self
                .replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("no reply".to_owned()));
            Box::pin(async move { reply })
        }

        fn show_toast(&self, toast: DesignToast) {
            self.toasts.lock().unwrap().push(toast);
        }
    }

    fn sample_session(password: Option<&str>) -> DesignSessionRef {
        DesignSessionRef {
            id: "ses_a".to_owned(),
            server_url: "http://127.0.0.1:4096".to_owned(),
            server_password: password.map(str::to_owned),
            server_compatible: true,
        }
    }

    #[tokio::test]
    async fn workspace_handler_short_circuits_and_pending_browser_holds_request_until_attached() {
        let pane_opened = Arc::new(Mutex::new(Vec::new()));
        let waited = Arc::new(Mutex::new(Vec::new()));
        let waited_ref = Arc::clone(&waited);
        let use_workspace = Arc::new(AtomicBool::new(true));
        let use_ws_ref = Arc::clone(&use_workspace);

        let ctx = Arc::new(MockDesignContext::new(true, Live::Pending));
        let opener = create_design_review(
            ctx.clone(),
            Some(DesignReviewOptions {
                waiting: Some(Arc::new(move |s| {
                    waited_ref.lock().unwrap().push(s.id.clone());
                })),
                workspace: Some(Arc::new(move |_s| use_ws_ref.load(Ordering::SeqCst))),
            }),
        );

        // When workspace handles it, nothing is held or launched externally.
        opener.open(sample_session(None)).await;
        assert!(opener.held_session().is_none());
        assert!(waited.lock().unwrap().is_empty());

        // When workspace returns false and browser is pending + compatible + non-narrow, hold it.
        use_workspace.store(false, Ordering::SeqCst);
        opener.open(sample_session(None)).await;
        assert_eq!(opener.held_session().map(|s| s.id), Some("ses_a".to_owned()));
        assert_eq!(*waited.lock().unwrap(), vec!["ses_a"]);

        // Browser becomes active on generation 1 -> held request opens in pane once.
        *ctx.browser_state.lock().unwrap() = Live::Active {
            value: MockBrowser {
                attached: true,
                opened: Arc::clone(&pane_opened),
            },
            generation: 1,
        };
        assert!(opener.on_browser_update());
        assert!(opener.held_session().is_none());
        assert_eq!(
            *pane_opened.lock().unwrap(),
            vec!["http://127.0.0.1:4096/design/session/ses_a/review?embed=1"]
        );

        // Same generation does not re-trigger.
        assert!(!opener.on_browser_update());
    }

    #[tokio::test]
    async fn desktop_external_encodes_basic_auth_and_emits_localized_toast_with_action() {
        let ctx = Arc::new(MockDesignContext::new(
            true,
            Live::Inactive {
                reason: "disabled".to_owned(),
            },
        ));
        ctx.push_json_reply(json!({
            "outcome": "connected",
            "url": REVIEW_URL,
            "network": "http://192.168.1.5:4096/design/session/ses_a/review?ticket=abc"
        }));

        let opener = create_design_review(ctx.clone(), None);
        opener.open(sample_session(Some("secret"))).await;

        let reqs = ctx.requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(
            reqs[0].headers.get("Authorization").map(String::as_str),
            Some("Basic b3BlbmNvZGU6c2VjcmV0")
        );
        drop(reqs);

        let toasts = ctx.toasts.lock().unwrap().clone();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title, None);
        assert_eq!(
            toasts[0].description,
            format!(
                "The Design review is already open in a browser tab; switch to it there. {REVIEW_URL}\nOn another device: http://192.168.1.5:4096/design/session/ses_a/review?ticket=abc"
            )
        );
        assert_eq!(toasts[0].actions.len(), 1);
        assert_eq!(toasts[0].actions[0].label, "Open review");
        (toasts[0].actions[0].on_click)();
        assert_eq!(*ctx.external_opened.lock().unwrap(), vec![REVIEW_URL]);
    }

    #[tokio::test]
    async fn web_external_opens_tab_navigates_and_clears_opener_or_closes_unused_tab() {
        // Case 1: claim granted -> popup tab clears opener and navigates.
        let ctx = Arc::new(MockDesignContext::new(
            false,
            Live::Inactive {
                reason: "disabled".to_owned(),
            },
        ));
        let tab1 = Arc::new(MockPopupTab::new());
        *ctx.next_tab.lock().unwrap() = Some(Arc::clone(&tab1));
        ctx.push_json_reply(json!({
            "outcome": "claimed",
            "token": 1,
            "url": REVIEW_URL
        }));

        let opener = create_design_review(ctx.clone(), None);
        opener.external(sample_session(None)).await;
        assert!(tab1.opener_cleared.load(Ordering::SeqCst));
        assert_eq!(
            tab1.navigated.lock().unwrap().as_deref(),
            Some(REVIEW_URL)
        );
        assert!(!tab1.is_closed());
        assert!(ctx.toasts.lock().unwrap().is_empty());

        // Case 2: already open -> unused popup tab is closed and info toast is shown.
        let tab2 = Arc::new(MockPopupTab::new());
        *ctx.next_tab.lock().unwrap() = Some(Arc::clone(&tab2));
        ctx.push_json_reply(json!({
            "outcome": "pending",
            "url": REVIEW_URL
        }));
        opener.external(sample_session(None)).await;
        assert!(tab2.is_closed());
        assert_eq!(ctx.toasts.lock().unwrap().len(), 1);

        // Case 3: blocked popup tab on web -> claim released and error toast shown with title.
        *ctx.next_tab.lock().unwrap() = None;
        ctx.push_json_reply(json!({
            "outcome": "claimed",
            "token": 9,
            "url": REVIEW_URL
        }));
        ctx.push_json_reply(json!({ "released": true }));
        opener.external(sample_session(None)).await;
        let toasts = ctx.toasts.lock().unwrap();
        assert_eq!(toasts.len(), 2);
        assert_eq!(
            toasts[1].title.as_deref(),
            Some("Couldn’t open the Design review")
        );
        assert!(toasts[1].description.contains(REVIEW_URL));
    }
}
