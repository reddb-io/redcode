//! 1:1 port of `packages/app/src/session/use-session-hash-scroll.ts`.
//!
//! Pure headless hash-scroll coordination state machine (Rule 6).

use crate::schema::session_message::User as SessionMessageUser;
use crate::session::message_id_from_hash::message_id_from_hash;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollBehavior {
    Auto,
    #[default]
    Smooth,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HashScrollLocation {
    pub pathname: String,
    pub search: String,
    pub hash: String,
    pub reveal: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ElementScrollGeometry {
    pub element_top: f64,
    pub root_top: f64,
    pub root_scroll_top: f64,
    pub sticky_height: f64,
}

pub fn compute_scroll_top(geometry: ElementScrollGeometry) -> f64 {
    (geometry.element_top - geometry.root_top + geometry.root_scroll_top - geometry.sticky_height)
        .max(0.0)
}

/// Host abstraction for `useSessionHashScroll` signals, router, and scroller operations.
pub trait SessionHashScrollHost {
    fn session_key(&self) -> String;
    fn session_id(&self) -> Option<String>;
    fn messages_ready(&self) -> bool;
    fn visible_user_messages(&self) -> Vec<SessionMessageUser>;
    fn history_more(&self) -> bool;
    fn history_loading(&self) -> bool;
    fn load_more(&mut self, session_id: &str);
    fn current_message_id(&self) -> Option<String>;
    fn pending_message(&self) -> Option<String>;
    fn set_pending_message(&mut self, value: Option<String>);
    fn set_active_message(&mut self, message: Option<SessionMessageUser>);
    fn follow_unpin(&mut self);
    fn follow_to_bottom(&mut self);
    fn has_scroller(&self) -> bool;
    fn anchor(&self, id: &str) -> String;
    fn reveal_message(&mut self, _id: &str) {}
    fn schedule_scroll_state(&mut self);
    fn consume_pending_message(&mut self, key: &str) -> Option<String>;
    fn location(&self) -> HashScrollLocation;
    fn navigate_replace(&mut self, url: &str);
    fn element_geometry(&self, element_id: &str) -> Option<ElementScrollGeometry>;
    fn scroll_to(&mut self, top: f64, behavior: ScrollBehavior);
}

#[derive(Clone, Debug)]
enum FrameTask {
    ApplyHash(ScrollBehavior),
    Seek {
        id: String,
        behavior: ScrollBehavior,
        left: usize,
    },
    ScrollToMessage {
        message: SessionMessageUser,
        behavior: ScrollBehavior,
    },
}

/// Stateful controller mirroring `useSessionHashScroll`.
#[derive(Clone, Debug, Default)]
pub struct SessionHashScrollController {
    pending_key: String,
    clearing: bool,
    frames: VecDeque<FrameTask>,
}

impl SessionHashScrollController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&mut self) {
        self.frames.clear();
    }

    pub fn pending_frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn flush_next_frame<H: SessionHashScrollHost>(&mut self, host: &mut H) -> bool {
        let Some(task) = self.frames.pop_front() else {
            return false;
        };
        match task {
            FrameTask::ApplyHash(behavior) => self.apply_hash(host, behavior),
            FrameTask::Seek { id, behavior, left } => {
                let _ = self.seek(host, &id, behavior, left);
            }
            FrameTask::ScrollToMessage { message, behavior } => {
                self.scroll_to_message(host, message, behavior);
            }
        }
        true
    }

    pub fn flush_all_frames<H: SessionHashScrollHost>(&mut self, host: &mut H) {
        while self.flush_next_frame(host) {}
    }

    pub fn clear_message_hash<H: SessionHashScrollHost>(&mut self, host: &mut H) {
        self.cancel();
        let key = host.session_key();
        let _ = host.consume_pending_message(&key);

        if host.pending_message().is_some() {
            host.set_pending_message(None);
        }

        let loc = host.location();
        if loc.hash.is_empty() {
            return;
        }
        self.clearing = true;
        host.navigate_replace(&format!("{}{}", loc.pathname, loc.search));
    }

    fn update_hash<H: SessionHashScrollHost>(&mut self, host: &mut H, id: &str) {
        let hash = format!("#{}", host.anchor(id));
        let loc = host.location();
        if loc.hash == hash {
            return;
        }
        self.clearing = false;
        host.navigate_replace(&format!("{}{}{}", loc.pathname, loc.search, hash));
    }

    fn scroll_to_element<H: SessionHashScrollHost>(
        &self,
        host: &mut H,
        element_id: &str,
        behavior: ScrollBehavior,
    ) -> bool {
        if !host.has_scroller() {
            return false;
        }
        let Some(geometry) = host.element_geometry(element_id) else {
            return false;
        };
        let top = compute_scroll_top(geometry);
        host.scroll_to(top, behavior);
        true
    }

    fn seek<H: SessionHashScrollHost>(
        &mut self,
        host: &mut H,
        id: &str,
        behavior: ScrollBehavior,
        left: usize,
    ) -> bool {
        host.reveal_message(id);
        let anchor_id = host.anchor(id);
        if host.element_geometry(&anchor_id).is_some() {
            return self.scroll_to_element(host, &anchor_id, behavior);
        }
        if left == 0 {
            return false;
        }
        self.frames.push_back(FrameTask::Seek {
            id: id.to_string(),
            behavior,
            left: left - 1,
        });
        false
    }

    pub fn scroll_to_message<H: SessionHashScrollHost>(
        &mut self,
        host: &mut H,
        message: SessionMessageUser,
        behavior: ScrollBehavior,
    ) {
        self.cancel();

        if host.current_message_id().as_deref() != Some(message.id.as_str()) {
            host.set_active_message(Some(message.clone()));
        }
        host.reveal_message(message.id.as_str());

        let _ = self.seek(host, message.id.as_str(), behavior, 4);
        self.update_hash(host, message.id.as_str());
    }

    pub fn apply_hash<H: SessionHashScrollHost>(
        &mut self,
        host: &mut H,
        behavior: ScrollBehavior,
    ) {
        let loc = host.location();
        let hash = loc
            .hash
            .chars()
            .next()
            .map(|ch| &loc.hash[ch.len_utf8()..])
            .unwrap_or("");

        if hash.is_empty() {
            // A route that opens the session on a tool call leaves the scroll to the timeline, which reveals the call.
            if loc.reveal.as_deref().is_some_and(|r| !r.is_empty()) {
                return;
            }

            host.follow_to_bottom();
            if host.has_scroller() {
                host.schedule_scroll_state();
            }
            return;
        }

        if let Some(message_id) = message_id_from_hash(hash) {
            host.follow_unpin();
            if let Some(msg) = host
                .visible_user_messages()
                .into_iter()
                .find(|m| m.id.as_str() == message_id)
            {
                self.scroll_to_message(host, msg, behavior);
            }
            return;
        }

        if host.element_geometry(hash).is_some() {
            host.follow_unpin();
            self.scroll_to_element(host, hash, behavior);
            return;
        }

        host.follow_to_bottom();
        if host.has_scroller() {
            host.schedule_scroll_state();
        }
    }

    /// Mirrors the first `createEffect`: schedules `applyHash("auto")` when hash/readiness changes.
    pub fn on_hash_change<H: SessionHashScrollHost>(&mut self, host: &mut H) {
        let loc = host.location();
        if loc.hash.is_empty() {
            self.clearing = false;
        }
        if host.session_id().is_none() || !host.messages_ready() {
            return;
        }
        self.cancel();
        self.frames
            .push_back(FrameTask::ApplyHash(ScrollBehavior::Auto));
    }

    /// Mirrors the second `createEffect`: resolves pending message or hash target into `scrollToMessage`.
    pub fn on_pending_or_messages_change<H: SessionHashScrollHost>(&mut self, host: &mut H) {
        if host.session_id().is_none() || !host.messages_ready() {
            return;
        }
        let visible = host.visible_user_messages();
        let mut target_id = host.pending_message();

        if target_id.is_none() {
            let key = host.session_key();
            if self.pending_key != key {
                self.pending_key = key.clone();
                if let Some(next) = host.consume_pending_message(&key) {
                    host.set_pending_message(Some(next.clone()));
                    target_id = Some(next);
                }
            }
        }

        if target_id.is_none() && !self.clearing {
            target_id = message_id_from_hash(&host.location().hash);
        }

        let Some(target_id) = target_id else {
            return;
        };

        let pending = host.pending_message().as_deref() == Some(target_id.as_str());
        let Some(msg) = visible.into_iter().find(|m| m.id.as_str() == target_id) else {
            return;
        };

        if pending {
            host.set_pending_message(None);
        }

        if host.current_message_id().as_deref() == Some(target_id.as_str()) && !pending {
            return;
        }

        host.follow_unpin();
        self.cancel();
        self.frames.push_back(FrameTask::ScrollToMessage {
            message: msg,
            behavior: ScrollBehavior::Auto,
        });
    }

    /// Mirrors the third `createEffect`: loads older history pages while target message is missing.
    pub fn on_history_needed<H: SessionHashScrollHost>(&mut self, host: &mut H) {
        let Some(session_id) = host.session_id() else {
            return;
        };
        if !host.messages_ready() {
            return;
        }
        let visible = host.visible_user_messages();
        let mut target_id = host.pending_message();

        if target_id.is_none() && !self.clearing {
            target_id = message_id_from_hash(&host.location().hash);
        }

        let Some(target_id) = target_id else {
            return;
        };

        if visible.iter().any(|m| m.id.as_str() == target_id) {
            return;
        }

        if !host.history_more() || host.history_loading() {
            return;
        }

        host.load_more(&session_id);
    }
}

pub fn use_session_hash_scroll() -> SessionHashScrollController {
    SessionHashScrollController::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{self, CreatedTime};
    use std::collections::HashMap;

    fn user_message(id: &str) -> SessionMessageUser {
        SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: id.to_string(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    #[derive(Default)]
    struct MockHost {
        session_key: String,
        session_id: Option<String>,
        messages_ready: bool,
        visible: Vec<SessionMessageUser>,
        history_more: bool,
        history_loading: bool,
        loaded_sessions: Vec<String>,
        current_message_id: Option<String>,
        pending_message: Option<String>,
        consumed_pending: HashMap<String, String>,
        unpins: usize,
        to_bottoms: usize,
        has_scroller: bool,
        scheduled_scroll_state: usize,
        revealed: Vec<String>,
        location: HashScrollLocation,
        navigated: Vec<String>,
        geometries: HashMap<String, ElementScrollGeometry>,
        scrolls: Vec<(f64, ScrollBehavior)>,
    }

    impl SessionHashScrollHost for MockHost {
        fn session_key(&self) -> String {
            self.session_key.clone()
        }

        fn session_id(&self) -> Option<String> {
            self.session_id.clone()
        }

        fn messages_ready(&self) -> bool {
            self.messages_ready
        }

        fn visible_user_messages(&self) -> Vec<SessionMessageUser> {
            self.visible.clone()
        }

        fn history_more(&self) -> bool {
            self.history_more
        }

        fn history_loading(&self) -> bool {
            self.history_loading
        }

        fn load_more(&mut self, session_id: &str) {
            self.loaded_sessions.push(session_id.to_string());
        }

        fn current_message_id(&self) -> Option<String> {
            self.current_message_id.clone()
        }

        fn pending_message(&self) -> Option<String> {
            self.pending_message.clone()
        }

        fn set_pending_message(&mut self, value: Option<String>) {
            self.pending_message = value;
        }

        fn set_active_message(&mut self, message: Option<SessionMessageUser>) {
            self.current_message_id = message.map(|m| m.id.as_str().to_string());
        }

        fn follow_unpin(&mut self) {
            self.unpins += 1;
        }

        fn follow_to_bottom(&mut self) {
            self.to_bottoms += 1;
        }

        fn has_scroller(&self) -> bool {
            self.has_scroller
        }

        fn anchor(&self, id: &str) -> String {
            format!("message-{id}")
        }

        fn reveal_message(&mut self, id: &str) {
            self.revealed.push(id.to_string());
        }

        fn schedule_scroll_state(&mut self) {
            self.scheduled_scroll_state += 1;
        }

        fn consume_pending_message(&mut self, key: &str) -> Option<String> {
            self.consumed_pending.remove(key)
        }

        fn location(&self) -> HashScrollLocation {
            self.location.clone()
        }

        fn navigate_replace(&mut self, url: &str) {
            self.navigated.push(url.to_string());
            if let Some((_, hash)) = url.split_once('#') {
                self.location.hash = format!("#{hash}");
            } else {
                self.location.hash.clear();
            }
        }

        fn element_geometry(&self, element_id: &str) -> Option<ElementScrollGeometry> {
            self.geometries.get(element_id).copied()
        }

        fn scroll_to(&mut self, top: f64, behavior: ScrollBehavior) {
            self.scrolls.push((top, behavior));
        }
    }

    #[test]
    fn reads_the_message_id_from_hash() {
        let cases = [
            ("#message-abc123", Some("abc123")),
            ("message-42", Some("42")),
            ("#review-panel", None),
        ];

        for (hash, expected) in cases {
            assert_eq!(message_id_from_hash(hash).as_deref(), expected);
        }
    }

    #[test]
    fn seeks_and_scrolls_to_hashed_message_and_loads_missing_history() {
        let mut host = MockHost {
            session_key: "local:ses_1".to_string(),
            session_id: Some("ses_1".to_string()),
            messages_ready: true,
            visible: vec![user_message("msg_1")],
            history_more: true,
            has_scroller: true,
            location: HashScrollLocation {
                pathname: "/server/local/session/ses_1".to_string(),
                search: String::new(),
                hash: "#message-msg_older".to_string(),
                reveal: None,
            },
            ..MockHost::default()
        };
        let mut ctrl = use_session_hash_scroll();

        ctrl.on_history_needed(&mut host);
        assert_eq!(host.loaded_sessions, vec!["ses_1"]);

        host.visible.push(user_message("msg_older"));
        host.geometries.insert(
            "message-msg_older".to_string(),
            ElementScrollGeometry {
                element_top: 240.0,
                root_top: 40.0,
                root_scroll_top: 100.0,
                sticky_height: 50.0,
            },
        );
        ctrl.on_pending_or_messages_change(&mut host);
        ctrl.flush_all_frames(&mut host);

        assert_eq!(host.unpins, 1);
        assert_eq!(host.scrolls, vec![(250.0, ScrollBehavior::Auto)]);
        assert_eq!(host.current_message_id.as_deref(), Some("msg_older"));

        ctrl.clear_message_hash(&mut host);
        assert_eq!(host.navigated, vec!["/server/local/session/ses_1"]);
        assert!(host.location.hash.is_empty());
    }

    #[test]
    fn respects_reveal_state_when_hash_is_empty() {
        let mut host = MockHost {
            session_key: "local:ses_1".to_string(),
            session_id: Some("ses_1".to_string()),
            messages_ready: true,
            has_scroller: true,
            location: HashScrollLocation {
                pathname: "/server/local/session/ses_1".to_string(),
                search: String::new(),
                hash: String::new(),
                reveal: Some("tool_call_1".to_string()),
            },
            ..MockHost::default()
        };
        let mut ctrl = use_session_hash_scroll();

        ctrl.apply_hash(&mut host, ScrollBehavior::Auto);
        assert_eq!(host.to_bottoms, 0);
        assert_eq!(host.scheduled_scroll_state, 0);

        host.location.reveal = None;
        ctrl.apply_hash(&mut host, ScrollBehavior::Auto);
        assert_eq!(host.to_bottoms, 1);
        assert_eq!(host.scheduled_scroll_state, 1);
    }
}
