//! 1:1 port of `packages/app/src/session/timeline/interaction.ts`.
//!
//! Pure headless timeline scroll/follow/navigation/history interaction state machine
//! (Rule 6: no DOM `HTMLDivElement`, `ResizeObserver`, `window.getSelection`, or `requestAnimationFrame`).

use crate::schema::session_message::{Info as SessionMessageInfo, User as SessionMessageUser};
use crate::session::session_ownership::{CapturedOwnership, SessionOwnership};
use crate::session::timeline::model::{TimelineModel, TimelineModelHost, create_timeline_model};
use crate::session::use_session_hash_scroll::{
    ElementScrollGeometry, HashScrollLocation, ScrollBehavior, SessionHashScrollController,
    SessionHashScrollHost, use_session_hash_scroll,
};
use anyhow::Result;
use std::collections::HashSet;
use std::sync::Arc;

pub type RevealMessageFn = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;
pub type ScrollToEndFn = Arc<dyn Fn() + Send + Sync>;

/// Scroll overflow and jump-to-bottom indicator state (`state.scroll`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimelineScrollState {
    pub overflow: bool,
    pub jump: bool,
}

/// Follow-bottom state scoped by session key (`state.follow`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineFollowState {
    pub session_key: String,
    pub pinned: bool,
}

/// Snapshot of the scroller container's geometry and scroll position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollerMetrics {
    pub scroll_top: f64,
    pub scroll_height: f64,
    pub client_height: f64,
    pub bounding_top: f64,
    pub bounding_bottom: f64,
}

/// Rendered bounding box of a `[data-message-id]` element inside the scroller.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageRect {
    pub id: String,
    pub top: f64,
    pub bottom: f64,
}

/// Route location state read by the timeline interaction controller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineLocation {
    pub key: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
    pub reveal: Option<String>,
}

/// Anchor element ID for a user message (`anchor(id)`).
pub fn timeline_anchor(id: &str) -> String {
    format!("message-{id}")
}

/// Distance from bottom beyond which the jump-to-bottom control appears (`jumpThreshold`).
pub fn jump_threshold(client_height: f64) -> f64 {
    400.0_f64.max(client_height)
}

/// Pure cursor calculation matching `cursor()` in `interaction.ts`.
pub fn compute_timeline_cursor(
    scroller_top: f64,
    scroller_bottom: f64,
    items: &[MessageRect],
    fallback: Option<&str>,
) -> Option<String> {
    let line = scroller_top + 100.0;
    let list: Vec<&MessageRect> = items.iter().filter(|item| !item.id.is_empty()).collect();

    let shown: Vec<&MessageRect> = list
        .iter()
        .copied()
        .filter(|item| item.bottom > scroller_top && item.top < scroller_bottom)
        .collect();

    if let Some(hit) = shown
        .iter()
        .find(|item| item.top <= line && item.bottom >= line)
    {
        return Some(hit.id.clone());
    }

    if let Some(near) = shown.iter().min_by(|a, b| {
        let a_distance = (a.top - line).abs();
        let b_distance = (b.top - line).abs();
        a_distance
            .total_cmp(&b_distance)
            .then_with(|| a.top.total_cmp(&b.top))
    }) {
        return Some(near.id.clone());
    }

    list.iter()
        .rev()
        .find(|item| item.top <= line)
        .or_else(|| list.first())
        .map(|item| item.id.clone())
        .or_else(|| fallback.map(str::to_owned))
}

/// Host surface connecting [`SessionTimelineInteraction`] to session routing, layout,
/// and headless scroller geometry.
pub trait SessionTimelineInteractionHost {
    fn session_key(&self) -> String;
    fn session_id(&self) -> Option<String>;
    fn ownership(&self) -> SessionOwnership;
    fn location(&self) -> TimelineLocation;
    fn scroller_metrics(&self) -> Option<ScrollerMetrics>;
    fn visible_message_rects(&self) -> Vec<MessageRect>;
    fn element_geometry(&self, element_id: &str) -> Option<ElementScrollGeometry>;
    fn scroll_to(&mut self, top: f64, behavior: ScrollBehavior);
    fn navigate_replace(&mut self, url: &str);
    fn consume_pending_message(&mut self, key: &str) -> Option<String>;
}

struct InteractionState {
    message_id: Option<String>,
    pending_message: Option<String>,
    scroll: TimelineScrollState,
    follow: TimelineFollowState,
    scroller_attached: bool,
    dock_attached: bool,
    dock_height: i64,
    revealed: Option<String>,
    scroll_mark: u64,
    message_mark: u64,
    scroll_state_frame: bool,
    fill_frame: bool,
    history_continuation_owner: Option<CapturedOwnership>,
    history_requests: HashSet<String>,
    reveal_message: RevealMessageFn,
    scroll_to_end: ScrollToEndFn,
}

impl InteractionState {
    fn pinned(&self, session_key: &str) -> bool {
        self.follow.session_key != session_key || self.follow.pinned
    }

    fn pin(&mut self, session_key: String) {
        self.follow = TimelineFollowState {
            session_key,
            pinned: true,
        };
    }

    fn unpin(&mut self, session_key: String, metrics: Option<ScrollerMetrics>) {
        if !self.scroller_attached {
            return;
        }
        let Some(metrics) = metrics else {
            return;
        };
        if metrics.scroll_height - metrics.client_height <= 1.0 {
            return;
        }
        self.follow = TimelineFollowState {
            session_key,
            pinned: false,
        };
    }

    fn set_active_message(&mut self, message: Option<SessionMessageUser>) {
        self.message_mark = self.scroll_mark;
        self.message_id = message.map(|m| m.id.as_str().to_owned());
    }
}

struct HashScrollBridge<'a, M: TimelineModelHost, H: SessionTimelineInteractionHost> {
    timeline: &'a TimelineModel<M>,
    state: &'a mut InteractionState,
    host: &'a mut H,
    load_older_requested: &'a mut bool,
}

impl<M: TimelineModelHost, H: SessionTimelineInteractionHost> SessionHashScrollHost
    for HashScrollBridge<'_, M, H>
{
    fn session_key(&self) -> String {
        self.host.session_key()
    }

    fn session_id(&self) -> Option<String> {
        self.host.session_id()
    }

    fn messages_ready(&self) -> bool {
        self.timeline.ready()
    }

    fn visible_user_messages(&self) -> Vec<SessionMessageUser> {
        self.timeline.visible_user_messages()
    }

    fn history_more(&self) -> bool {
        self.timeline.more()
    }

    fn history_loading(&self) -> bool {
        self.timeline.loading()
    }

    fn load_more(&mut self, _session_id: &str) {
        *self.load_older_requested = true;
    }

    fn current_message_id(&self) -> Option<String> {
        self.state.message_id.clone()
    }

    fn pending_message(&self) -> Option<String> {
        self.state.pending_message.clone()
    }

    fn set_pending_message(&mut self, value: Option<String>) {
        self.state.pending_message = value;
    }

    fn set_active_message(&mut self, message: Option<SessionMessageUser>) {
        self.state.set_active_message(message);
    }

    fn follow_unpin(&mut self) {
        let key = self.host.session_key();
        let metrics = self.host.scroller_metrics();
        self.state.unpin(key, metrics);
    }

    fn follow_to_bottom(&mut self) {
        let key = self.host.session_key();
        self.state.pin(key);
        (self.state.scroll_to_end)();
    }

    fn has_scroller(&self) -> bool {
        self.state.scroller_attached
    }

    fn anchor(&self, id: &str) -> String {
        timeline_anchor(id)
    }

    fn reveal_message(&mut self, id: &str) {
        (self.state.reveal_message)(id, None);
    }

    fn schedule_scroll_state(&mut self) {
        self.state.scroll_state_frame = true;
    }

    fn consume_pending_message(&mut self, key: &str) -> Option<String> {
        self.host.consume_pending_message(key)
    }

    fn location(&self) -> HashScrollLocation {
        let loc = self.host.location();
        HashScrollLocation {
            pathname: loc.pathname,
            search: loc.search,
            hash: loc.hash,
            reveal: loc.reveal,
        }
    }

    fn navigate_replace(&mut self, url: &str) {
        self.host.navigate_replace(url);
    }

    fn element_geometry(&self, element_id: &str) -> Option<ElementScrollGeometry> {
        self.host.element_geometry(element_id)
    }

    fn scroll_to(&mut self, top: f64, behavior: ScrollBehavior) {
        self.host.scroll_to(top, behavior);
    }
}

/// Headless timeline interaction controller mirroring `createSessionTimelineInteraction`.
pub struct SessionTimelineInteraction<M: TimelineModelHost> {
    pub timeline: TimelineModel<M>,
    state: InteractionState,
    hash_scroll: SessionHashScrollController,
}

impl<M: TimelineModelHost> SessionTimelineInteraction<M> {
    pub fn new(initial_session_key: impl Into<String>, timeline_host: Arc<M>) -> Self {
        Self {
            timeline: create_timeline_model(timeline_host),
            state: InteractionState {
                message_id: None,
                pending_message: None,
                scroll: TimelineScrollState::default(),
                follow: TimelineFollowState {
                    session_key: initial_session_key.into(),
                    pinned: true,
                },
                scroller_attached: false,
                dock_attached: false,
                dock_height: 0,
                revealed: None,
                scroll_mark: 0,
                message_mark: 0,
                scroll_state_frame: false,
                fill_frame: false,
                history_continuation_owner: None,
                history_requests: HashSet::new(),
                reveal_message: Arc::new(|_, _| {}),
                scroll_to_end: Arc::new(|| {}),
            },
            hash_scroll: use_session_hash_scroll(),
        }
    }

    pub fn ready(&self) -> bool {
        self.timeline.ready()
    }

    pub fn last_user_message(&self) -> Option<SessionMessageUser> {
        self.timeline.last_user_message()
    }

    pub fn messages(&self) -> Vec<SessionMessageInfo> {
        self.timeline.messages()
    }

    pub fn visible_user_messages(&self) -> Vec<SessionMessageUser> {
        self.timeline.visible_user_messages()
    }

    pub fn scroll(&self) -> TimelineScrollState {
        self.state.scroll
    }

    pub fn message_id(&self) -> Option<&str> {
        self.state.message_id.as_deref()
    }

    pub fn pending_message(&self) -> Option<&str> {
        self.state.pending_message.as_deref()
    }

    pub fn scroller_attached(&self) -> bool {
        self.state.scroller_attached
    }

    pub fn dock_attached(&self) -> bool {
        self.state.dock_attached
    }

    pub fn anchor(&self, id: &str) -> String {
        timeline_anchor(id)
    }

    /// Single source of truth for "follow the newest content".
    pub fn pinned<H: SessionTimelineInteractionHost>(&self, host: &H) -> bool {
        self.state.pinned(&host.session_key())
    }

    pub fn pin<H: SessionTimelineInteractionHost>(&mut self, host: &H) {
        self.state.pin(host.session_key());
    }

    pub fn unpin<H: SessionTimelineInteractionHost>(&mut self, host: &H) {
        self.state.unpin(host.session_key(), host.scroller_metrics());
    }

    pub fn set_active_message(&mut self, message: Option<SessionMessageUser>) {
        self.state.set_active_message(message);
    }

    pub fn set_reveal_message(&mut self, reveal: RevealMessageFn) {
        self.state.reveal_message = reveal;
    }

    pub fn reveal_message(&self, id: &str, part_id: Option<&str>) {
        (self.state.reveal_message)(id, part_id);
    }

    pub fn set_scroll_to_end(&mut self, scroll: ScrollToEndFn) {
        self.state.scroll_to_end = scroll;
    }

    /// The tool call the route opened the session on, revealed once per history entry.
    pub fn reveal_target<H: SessionTimelineInteractionHost>(&self, host: &H) -> Option<String> {
        let loc = host.location();
        if self.state.revealed.as_deref() == Some(loc.key.as_str()) {
            None
        } else {
            loc.reveal
        }
    }

    pub fn reveal_done<H: SessionTimelineInteractionHost>(&mut self, host: &H) {
        self.state.revealed = Some(host.location().key);
    }

    pub fn cursor<H: SessionTimelineInteractionHost>(&self, host: &H) -> Option<String> {
        if !self.state.scroller_attached {
            return self.state.message_id.clone();
        }
        let Some(metrics) = host.scroller_metrics() else {
            return self.state.message_id.clone();
        };
        let items = host.visible_message_rects();
        compute_timeline_cursor(
            metrics.bounding_top,
            metrics.bounding_bottom,
            &items,
            self.state.message_id.as_deref(),
        )
    }

    pub fn update_scroll_state(&mut self, metrics: ScrollerMetrics) {
        let max = metrics.scroll_height - metrics.client_height;
        let distance = max - metrics.scroll_top;
        let overflow = max > 1.0;
        let jump = overflow && distance > jump_threshold(metrics.client_height);
        if self.state.scroll.overflow == overflow && self.state.scroll.jump == jump {
            return;
        }
        self.state.scroll = TimelineScrollState { overflow, jump };
    }

    pub fn schedule_scroll_state(&mut self) {
        self.state.scroll_state_frame = true;
    }

    pub fn has_pending_scroll_state_frame(&self) -> bool {
        self.state.scroll_state_frame
    }

    pub fn flush_scroll_state_frame<H: SessionTimelineInteractionHost>(&mut self, host: &H) -> bool {
        if !self.state.scroll_state_frame {
            return false;
        }
        self.state.scroll_state_frame = false;
        if self.state.scroller_attached
            && let Some(metrics) = host.scroller_metrics()
        {
            self.update_scroll_state(metrics);
        }
        true
    }

    pub fn clear_message_hash<H: SessionTimelineInteractionHost>(&mut self, host: &mut H) {
        let mut load_requested = false;
        let mut bridge = HashScrollBridge {
            timeline: &self.timeline,
            state: &mut self.state,
            host,
            load_older_requested: &mut load_requested,
        };
        self.hash_scroll.clear_message_hash(&mut bridge);
    }

    pub fn scroll_to_message<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &mut H,
        message: SessionMessageUser,
        behavior: ScrollBehavior,
    ) {
        let mut load_requested = false;
        let mut bridge = HashScrollBridge {
            timeline: &self.timeline,
            state: &mut self.state,
            host,
            load_older_requested: &mut load_requested,
        };
        self.hash_scroll
            .scroll_to_message(&mut bridge, message, behavior);
    }

    pub fn flush_hash_scroll_frames<H: SessionTimelineInteractionHost>(&mut self, host: &mut H) {
        let mut load_requested = false;
        let mut bridge = HashScrollBridge {
            timeline: &self.timeline,
            state: &mut self.state,
            host,
            load_older_requested: &mut load_requested,
        };
        self.hash_scroll.flush_all_frames(&mut bridge);
    }

    pub fn on_hash_change<H: SessionTimelineInteractionHost>(&mut self, host: &mut H) {
        let mut load_requested = false;
        let mut bridge = HashScrollBridge {
            timeline: &self.timeline,
            state: &mut self.state,
            host,
            load_older_requested: &mut load_requested,
        };
        self.hash_scroll.on_hash_change(&mut bridge);
    }

    pub fn on_pending_or_messages_change<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &mut H,
    ) {
        let mut load_requested = false;
        let mut bridge = HashScrollBridge {
            timeline: &self.timeline,
            state: &mut self.state,
            host,
            load_older_requested: &mut load_requested,
        };
        self.hash_scroll.on_pending_or_messages_change(&mut bridge);
    }

    pub async fn on_history_needed<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &mut H,
    ) -> Result<bool> {
        let mut load_requested = false;
        {
            let mut bridge = HashScrollBridge {
                timeline: &self.timeline,
                state: &mut self.state,
                host,
                load_older_requested: &mut load_requested,
            };
            self.hash_scroll.on_history_needed(&mut bridge);
        }
        if load_requested {
            self.load_older(host).await?;
        }
        Ok(load_requested)
    }

    pub fn resume<H: SessionTimelineInteractionHost>(&mut self, host: &mut H) {
        self.state.message_id = None;
        self.pin(host);
        (self.state.scroll_to_end)();
        self.clear_message_hash(host);
        if self.state.scroller_attached {
            self.schedule_scroll_state();
        }
    }

    pub fn navigate_message<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &mut H,
        offset: isize,
    ) {
        let messages = self.timeline.visible_user_messages();
        if messages.is_empty() {
            return;
        }
        let current = if let Some(ref id) = self.state.message_id
            && !id.is_empty()
            && self.state.message_mark == self.state.scroll_mark
        {
            Some(id.clone())
        } else {
            self.cursor(host)
        };
        let base = match current.as_deref() {
            Some(cur) => messages
                .iter()
                .position(|message| message.id.as_str() == cur)
                .unwrap_or(messages.len()),
            None => messages.len(),
        };
        let target = base as isize + offset;
        if target < 0 || target > messages.len() as isize {
            return;
        }
        let target = target as usize;
        if target == messages.len() {
            self.resume(host);
            return;
        }

        self.unpin(host);
        let target_message = messages[target].clone();
        self.scroll_to_message(host, target_message, ScrollBehavior::Auto);
    }

    /// A gesture inside a nested scrollable region scrolls that region, not the timeline.
    pub fn mark_user_scroll(&mut self, inside_nested_scrollable: bool) {
        if !self.state.scroller_attached || inside_nested_scrollable {
            return;
        }
        self.state.scroll_mark += 1;
    }

    pub fn selection_interaction<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &H,
        selected_text: &str,
    ) {
        if !selected_text.is_empty() {
            self.unpin(host);
        }
    }

    pub fn set_scroll_attached(&mut self, attached: bool) {
        self.state.scroller_attached = attached;
        if !attached {
            return;
        }
        self.schedule_scroll_state();
        self.fill();
    }

    pub fn set_dock_attached(&mut self, attached: bool) {
        self.state.dock_attached = attached;
    }

    pub fn content_resized(&mut self) {
        if self.state.scroller_attached {
            self.schedule_scroll_state();
        }
        self.fill();
    }

    pub fn fill(&mut self) {
        if self.state.fill_frame {
            return;
        }
        self.state.fill_frame = true;
    }

    pub fn has_pending_fill_frame(&self) -> bool {
        self.state.fill_frame
    }

    pub async fn flush_fill_frame<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &H,
    ) -> Result<bool> {
        if !self.state.fill_frame {
            return Ok(false);
        }
        self.state.fill_frame = false;

        if host.session_id().as_deref().is_none_or(str::is_empty) || !self.timeline.ready() {
            return Ok(false);
        }
        if !self.pinned(host) || self.timeline.loading() || !self.state.scroller_attached {
            return Ok(false);
        }
        let Some(metrics) = host.scroller_metrics() else {
            return Ok(false);
        };
        if metrics.scroll_height > metrics.client_height + 1.0 || !self.timeline.more() {
            return Ok(false);
        }

        self.load_older(host).await?;
        Ok(true)
    }

    pub async fn load_older<H: SessionTimelineInteractionHost>(&mut self, host: &H) -> Result<()> {
        let owner = host.ownership().capture();
        if self.timeline.loading() || self.state.history_requests.contains(&owner.key) {
            return Ok(());
        }
        self.state.history_requests.insert(owner.key.clone());
        let before = self.timeline.messages().len();

        let result = self
            .timeline
            .load_older(None::<fn()>, None::<fn(bool)>)
            .await;
        self.state.history_requests.remove(&owner.key);
        result?;

        if !owner.current() || self.timeline.messages().len() <= before {
            return Ok(());
        }
        if self.pinned(host)
            || !self.state.scroller_attached
            || host
                .scroller_metrics()
                .is_none_or(|metrics| metrics.scroll_top >= 200.0)
            || !self.timeline.more()
        {
            return Ok(());
        }

        self.state.history_continuation_owner = Some(owner);
        Ok(())
    }

    pub fn has_pending_history_continuation(&self) -> bool {
        self.state.history_continuation_owner.is_some()
    }

    pub async fn flush_history_continuation_frame<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &H,
    ) -> Result<bool> {
        let Some(owner) = self.state.history_continuation_owner.take() else {
            return Ok(false);
        };
        if !owner.current() {
            return Ok(false);
        }
        self.on_history_scroll(host).await
    }

    pub async fn on_history_scroll<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &H,
    ) -> Result<bool> {
        if self
            .state
            .history_requests
            .contains(&host.ownership().key())
            || self.timeline.loading()
            || self.pinned(host)
            || !self.state.scroller_attached
            || host
                .scroller_metrics()
                .is_none_or(|metrics| metrics.scroll_top >= 200.0)
        {
            return Ok(false);
        }
        self.load_older(host).await?;
        Ok(true)
    }

    /// Mirrors `createEffect` watching `visibleUserMessages().at(-1)?.id`.
    pub fn on_last_visible_user_message_changed(
        &mut self,
        last_id: Option<&str>,
        previous_id: Option<&str>,
    ) {
        if let (Some(last), Some(prev)) = (last_id, previous_id)
            && !last.is_empty()
            && !prev.is_empty()
            && last > prev
        {
            self.state.message_id = None;
        }
    }

    /// Mirrors `createEffect` watching `session.identity.sessionKey`.
    pub fn on_session_key_changed<H: SessionTimelineInteractionHost>(&mut self, host: &H) {
        self.pin(host);
        self.state.message_id = None;
        self.state.pending_message = None;
        self.state.scroll = TimelineScrollState::default();
    }

    /// Mirrors `createEffect` watching `session.identity.params.id`.
    pub fn on_session_id_changed<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &H,
        id: Option<&str>,
        previous: Option<&str>,
    ) {
        if id.is_none_or(str::is_empty)
            || previous.is_none_or(str::is_empty)
            || id == previous
            || self.state.message_id.is_some()
            || self.state.pending_message.is_some()
            || !host.location().hash.is_empty()
        {
            return;
        }
        self.pin(host);
        (self.state.scroll_to_end)();
    }

    /// Mirrors `createEffect` watching `pinned`.
    pub fn on_pinned_changed<H: SessionTimelineInteractionHost>(
        &mut self,
        host: &mut H,
        value: bool,
    ) {
        if !value {
            return;
        }
        self.state.message_id = None;
        self.clear_message_hash(host);
    }

    /// Mirrors `createEffect` watching fill dependencies.
    pub fn on_fill_dependencies_changed<H: SessionTimelineInteractionHost>(&mut self, host: &H) {
        if host.session_id().as_deref().is_some_and(|id| !id.is_empty())
            && self.timeline.ready()
            && self.timeline.more()
            && !self.timeline.loading()
            && self.pinned(host)
        {
            self.fill();
        }
    }

    /// Mirrors `createResizeObserver(() => state.refs.dock, ({ height }) => ...)`.
    pub fn on_dock_resized<H: SessionTimelineInteractionHost>(&mut self, host: &H, height: f64) {
        let next = height.ceil() as i64;
        if next == self.state.dock_height {
            return;
        }
        let delta = next - self.state.dock_height;
        let stick = if self.state.scroller_attached
            && let Some(metrics) = host.scroller_metrics()
        {
            self.pinned(host)
                || (metrics.scroll_height - metrics.client_height - metrics.scroll_top)
                    < (10 + delta.max(0)) as f64
        } else {
            false
        };

        self.state.dock_height = next;
        if stick {
            (self.state.scroll_to_end)();
        }
        if self.state.scroller_attached {
            self.schedule_scroll_state();
        }
        self.fill();
    }

    /// Cancels all pending animation frames (`onCleanup`).
    pub fn dispose(&mut self) {
        self.state.history_continuation_owner = None;
        self.state.scroll_state_frame = false;
        self.state.fill_frame = false;
        self.hash_scroll.cancel();
    }
}

pub fn create_session_timeline_interaction<M: TimelineModelHost>(
    initial_session_key: impl Into<String>,
    timeline_host: Arc<M>,
) -> SessionTimelineInteraction<M> {
    SessionTimelineInteraction::new(initial_session_key, timeline_host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{self, CreatedTime};
    use crate::session::session_ownership::create_session_ownership;
    use crate::session::timeline::model::{BoxFuture, OwnershipCurrentFn};
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn user_msg(id: &str) -> SessionMessageUser {
        SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: id.to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    struct StubTimelineHost {
        session_id: Mutex<Option<String>>,
        messages: Mutex<Vec<SessionMessageInfo>>,
        pages: Mutex<VecDeque<Vec<SessionMessageInfo>>>,
        loading: Mutex<bool>,
        load_calls: AtomicUsize,
    }

    impl StubTimelineHost {
        fn new(session_id: &str, messages: Vec<SessionMessageUser>) -> Self {
            Self {
                session_id: Mutex::new(Some(session_id.to_owned())),
                messages: Mutex::new(
                    messages
                        .into_iter()
                        .map(SessionMessageInfo::User)
                        .collect(),
                ),
                pages: Mutex::new(VecDeque::new()),
                loading: Mutex::new(false),
                load_calls: AtomicUsize::new(0),
            }
        }
    }

    impl TimelineModelHost for StubTimelineHost {
        fn session_id(&self) -> Option<String> {
            self.session_id.lock().unwrap().clone()
        }
        fn capture_current(&self) -> OwnershipCurrentFn {
            Arc::new(|| true)
        }
        fn sync_messages(&self, _session_id: &str) -> BoxFuture<Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn sync_pending(&self, _session_id: &str) -> BoxFuture<Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn message_list(&self, _session_id: &str) -> Vec<SessionMessageInfo> {
            self.messages.lock().unwrap().clone()
        }
        fn message_more(&self, _session_id: &str) -> bool {
            !self.pages.lock().unwrap().is_empty()
        }
        fn message_loading(&self, _session_id: &str) -> bool {
            *self.loading.lock().unwrap()
        }
        fn load_more_messages(&self, _session_id: &str) -> BoxFuture<Result<()>> {
            self.load_calls.fetch_add(1, Ordering::SeqCst);
            if let Some(page) = self.pages.lock().unwrap().pop_front() {
                let mut msgs = self.messages.lock().unwrap();
                for item in page.into_iter().rev() {
                    msgs.insert(0, item);
                }
            }
            Box::pin(async { Ok(()) })
        }
        fn has_input(&self, _session_id: &str, _message_id: &str) -> bool {
            false
        }
        fn has_handoff(&self, _session_id: &str) -> bool {
            false
        }
        fn history_messages(&self) -> Vec<SessionMessageInfo> {
            self.messages.lock().unwrap().clone()
        }
        fn visible_user_messages(&self) -> Vec<SessionMessageUser> {
            self.messages
                .lock()
                .unwrap()
                .iter()
                .filter_map(|m| match m {
                    SessionMessageInfo::User(u) => Some(u.clone()),
                    _ => None,
                })
                .collect()
        }
        fn last_user_message(&self) -> Option<SessionMessageUser> {
            self.visible_user_messages().pop()
        }
    }

    struct StubInteractionHost {
        session_key: Arc<Mutex<String>>,
        session_id: Option<String>,
        ownership: SessionOwnership,
        location: TimelineLocation,
        metrics: Option<ScrollerMetrics>,
        rects: Vec<MessageRect>,
        geometries: HashMap<String, ElementScrollGeometry>,
        scrolls: Vec<(f64, ScrollBehavior)>,
        navigated: Vec<String>,
        pending_messages: HashMap<String, String>,
    }

    impl StubInteractionHost {
        fn new(session_key: &str, session_id: &str) -> Self {
            let shared_key = Arc::new(Mutex::new(session_key.to_owned()));
            let key_reader = Arc::clone(&shared_key);
            let ownership = create_session_ownership(move || key_reader.lock().unwrap().clone());
            Self {
                session_key: shared_key,
                session_id: Some(session_id.to_owned()),
                ownership,
                location: TimelineLocation {
                    key: "entry-1".to_owned(),
                    pathname: format!("/server/local/session/{session_id}"),
                    search: String::new(),
                    hash: String::new(),
                    reveal: None,
                },
                metrics: Some(ScrollerMetrics {
                    scroll_top: 500.0,
                    scroll_height: 2000.0,
                    client_height: 600.0,
                    bounding_top: 0.0,
                    bounding_bottom: 600.0,
                }),
                rects: Vec::new(),
                geometries: HashMap::new(),
                scrolls: Vec::new(),
                navigated: Vec::new(),
                pending_messages: HashMap::new(),
            }
        }
    }

    impl SessionTimelineInteractionHost for StubInteractionHost {
        fn session_key(&self) -> String {
            self.session_key.lock().unwrap().clone()
        }
        fn session_id(&self) -> Option<String> {
            self.session_id.clone()
        }
        fn ownership(&self) -> SessionOwnership {
            self.ownership.clone()
        }
        fn location(&self) -> TimelineLocation {
            self.location.clone()
        }
        fn scroller_metrics(&self) -> Option<ScrollerMetrics> {
            self.metrics
        }
        fn visible_message_rects(&self) -> Vec<MessageRect> {
            self.rects.clone()
        }
        fn element_geometry(&self, element_id: &str) -> Option<ElementScrollGeometry> {
            self.geometries.get(element_id).copied()
        }
        fn scroll_to(&mut self, top: f64, behavior: ScrollBehavior) {
            self.scrolls.push((top, behavior));
        }
        fn navigate_replace(&mut self, url: &str) {
            self.navigated.push(url.to_owned());
            if let Some((_, hash)) = url.split_once('#') {
                self.location.hash = format!("#{hash}");
            } else {
                self.location.hash.clear();
            }
        }
        fn consume_pending_message(&mut self, key: &str) -> Option<String> {
            self.pending_messages.remove(key)
        }
    }

    #[test]
    fn computes_cursor_preferring_crossing_line_then_nearest_shown_then_above_line() {
        let items = vec![
            MessageRect {
                id: "m1".to_owned(),
                top: -200.0,
                bottom: -20.0,
            },
            MessageRect {
                id: "m2".to_owned(),
                top: 80.0,
                bottom: 180.0,
            },
            MessageRect {
                id: "m3".to_owned(),
                top: 220.0,
                bottom: 350.0,
            },
        ];
        // Line is at top + 100 = 100 -> m2 spans [80, 180].
        assert_eq!(
            compute_timeline_cursor(0.0, 600.0, &items, Some("fallback")).as_deref(),
            Some("m2")
        );

        // No item crosses line (100); m3 (top 130, dist 30) beats m2 (top 20, dist 80).
        let near_items = vec![
            MessageRect {
                id: "m2".to_owned(),
                top: 20.0,
                bottom: 70.0,
            },
            MessageRect {
                id: "m3".to_owned(),
                top: 130.0,
                bottom: 200.0,
            },
        ];
        assert_eq!(
            compute_timeline_cursor(0.0, 600.0, &near_items, None).as_deref(),
            Some("m3")
        );

        // Nothing shown in viewport -> last item with top <= line wins.
        let offscreen = vec![
            MessageRect {
                id: "m1".to_owned(),
                top: -300.0,
                bottom: -200.0,
            },
            MessageRect {
                id: "m2".to_owned(),
                top: -150.0,
                bottom: -10.0,
            },
            MessageRect {
                id: "m3".to_owned(),
                top: 700.0,
                bottom: 800.0,
            },
        ];
        assert_eq!(
            compute_timeline_cursor(0.0, 600.0, &offscreen, None).as_deref(),
            Some("m2")
        );

        // Empty list falls back to stored message_id.
        assert_eq!(
            compute_timeline_cursor(0.0, 600.0, &[], Some("stored")).as_deref(),
            Some("stored")
        );
    }

    #[test]
    fn manages_scroll_state_pinning_navigation_and_dock_resize() {
        let timeline_host = Arc::new(StubTimelineHost::new(
            "ses_1",
            vec![user_msg("msg_1"), user_msg("msg_2"), user_msg("msg_3")],
        ));
        let mut host = StubInteractionHost::new("local:ses_1", "ses_1");
        host.geometries.insert(
            "message-msg_2".to_owned(),
            ElementScrollGeometry {
                element_top: 300.0,
                root_top: 0.0,
                root_scroll_top: 100.0,
                sticky_height: 50.0,
            },
        );
        host.geometries.insert(
            "message-msg_3".to_owned(),
            ElementScrollGeometry {
                element_top: 600.0,
                root_top: 0.0,
                root_scroll_top: 100.0,
                sticky_height: 50.0,
            },
        );

        let scroll_to_end_calls = Arc::new(AtomicUsize::new(0));
        let scroll_end_cb = Arc::clone(&scroll_to_end_calls);
        let revealed = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
        let revealed_cb = Arc::clone(&revealed);

        let mut interaction =
            create_session_timeline_interaction("local:ses_1", Arc::clone(&timeline_host));
        interaction.set_scroll_to_end(Arc::new(move || {
            scroll_end_cb.fetch_add(1, Ordering::SeqCst);
        }));
        interaction.set_reveal_message(Arc::new(move |id, part| {
            revealed_cb
                .lock()
                .unwrap()
                .push((id.to_owned(), part.map(str::to_owned)));
        }));

        // Attach scroller -> schedules scroll state + fill frames.
        interaction.set_scroll_attached(true);
        assert!(interaction.has_pending_scroll_state_frame());
        assert!(interaction.has_pending_fill_frame());
        assert!(interaction.flush_scroll_state_frame(&host));
        // max = 1400, distance = 900 > jumpThreshold(600) = 600 -> overflow=true, jump=true
        assert_eq!(
            interaction.scroll(),
            TimelineScrollState {
                overflow: true,
                jump: true,
            }
        );

        // Unpin ignored if no overflow; allowed with overflow.
        assert!(interaction.pinned(&host));
        interaction.selection_interaction(&host, "");
        assert!(interaction.pinned(&host));
        interaction.selection_interaction(&host, "copied text");
        assert!(!interaction.pinned(&host));

        // Navigate -1 from end lands on msg_3, then -1 lands on msg_2, then +2 resumes bottom.
        interaction.pin(&host);
        interaction.navigate_message(&mut host, -1);
        assert!(!interaction.pinned(&host));
        assert_eq!(interaction.message_id(), Some("msg_3"));

        interaction.navigate_message(&mut host, -1);
        assert_eq!(interaction.message_id(), Some("msg_2"));
        assert_eq!(host.location.hash, "#message-msg_2");

        // Nested scroll does not advance scrollMark; timeline scroll does.
        interaction.mark_user_scroll(true);
        interaction.navigate_message(&mut host, 2); // index 1 + 2 = 3 == len -> resume
        assert!(interaction.pinned(&host));
        assert_eq!(interaction.message_id(), None);
        assert!(host.location.hash.is_empty());
        assert_eq!(scroll_to_end_calls.load(Ordering::SeqCst), 1);

        // Dock resize while pinned calls scrollToEnd and schedules scroll state & fill.
        interaction.on_dock_resized(&host, 120.4);
        assert_eq!(scroll_to_end_calls.load(Ordering::SeqCst), 2);
        // Same ceiled height (121) is a no-op.
        interaction.on_dock_resized(&host, 120.9);
        assert_eq!(scroll_to_end_calls.load(Ordering::SeqCst), 2);

        // Route reveal fires once per history entry key.
        host.location.reveal = Some("tool_42".to_owned());
        assert_eq!(
            interaction.reveal_target(&host).as_deref(),
            Some("tool_42")
        );
        interaction.reveal_done(&host);
        assert_eq!(interaction.reveal_target(&host), None);

        // Dispose cancels all pending frames.
        interaction.dispose();
        assert!(!interaction.has_pending_scroll_state_frame());
        assert!(!interaction.has_pending_fill_frame());
        assert!(!interaction.has_pending_history_continuation());
    }

    #[tokio::test]
    async fn fills_short_viewport_and_continues_history_scroll_near_top() {
        let timeline_host = Arc::new(StubTimelineHost::new("ses_1", vec![user_msg("msg_3")]));
        timeline_host
            .pages
            .lock()
            .unwrap()
            .push_back(vec![SessionMessageInfo::User(user_msg("msg_2"))]);
        timeline_host
            .pages
            .lock()
            .unwrap()
            .push_back(vec![SessionMessageInfo::User(user_msg("msg_1"))]);

        let mut host = StubInteractionHost::new("local:ses_1", "ses_1");
        // Short viewport (no overflow yet) triggers fill -> loads msg_2.
        host.metrics = Some(ScrollerMetrics {
            scroll_top: 0.0,
            scroll_height: 500.0,
            client_height: 600.0,
            bounding_top: 0.0,
            bounding_bottom: 600.0,
        });

        let mut interaction =
            create_session_timeline_interaction("local:ses_1", Arc::clone(&timeline_host));
        interaction.set_scroll_attached(true);
        assert!(interaction.flush_fill_frame(&host).await.unwrap());
        assert_eq!(timeline_host.load_calls.load(Ordering::SeqCst), 1);
        assert_eq!(interaction.messages().len(), 2);

        // Now with overflow and unpinned near top (scroll_top < 200), load_older queues continuation.
        host.metrics = Some(ScrollerMetrics {
            scroll_top: 50.0,
            scroll_height: 1200.0,
            client_height: 600.0,
            bounding_top: 0.0,
            bounding_bottom: 600.0,
        });
        interaction.unpin(&host);
        timeline_host
            .pages
            .lock()
            .unwrap()
            .push_back(vec![SessionMessageInfo::User(user_msg("msg_0"))]);

        assert!(interaction.on_history_scroll(&host).await.unwrap());
        assert_eq!(timeline_host.load_calls.load(Ordering::SeqCst), 2);
        assert!(interaction.has_pending_history_continuation());

        // Flushing continuation loads the next page while still near top.
        assert!(interaction.flush_history_continuation_frame(&host).await.unwrap());
        assert_eq!(timeline_host.load_calls.load(Ordering::SeqCst), 3);
        assert_eq!(interaction.messages().len(), 4);
    }
}
