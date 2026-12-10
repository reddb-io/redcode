//! 1:1 port of `packages/app/src/session/timeline/search-controller.ts`.

use crate::schema::session_message::{AssistantContent, Info};
use crate::session_ui::timeline::projection::content_entries;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineSearchRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSearchMatch {
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub role: TimelineSearchRole,
    #[serde(rename = "revealID")]
    pub reveal_id: String,
    #[serde(rename = "partID")]
    pub part_id: String,
    pub occurrence: usize,
    pub text: String,
}

pub const HIGHLIGHT_HIT: &str = "timeline-search-hit";
pub const HIGHLIGHT_ACTIVE: &str = "timeline-search-hit-active";
pub const TEXT_SELECTORS: &str = r#"[data-slot="text-part-body"], [data-slot="user-message-text"]"#;

/// Range match inside a rendered text part body for highlight APIs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextHighlightRange {
    pub part_id: String,
    pub start: usize,
    pub end: usize,
    pub active: bool,
}

/// Collects every case-insensitive occurrence of `query` across user and assistant text parts.
pub fn collect_timeline_search_matches(
    messages: &[Info],
    raw_query: &str,
) -> Vec<TimelineSearchMatch> {
    let value = raw_query.trim().to_lowercase();
    if value.is_empty() {
        return Vec::new();
    }

    let mut result = Vec::new();
    let mut reveal_id = String::new();

    for message in messages {
        match message {
            Info::User(user) => {
                reveal_id = user.id.as_str().to_owned();
                let part_id = format!("{}:text:0", user.id.as_str());
                collect_matches_in_text(
                    &mut result,
                    user.id.as_str(),
                    TimelineSearchRole::User,
                    &reveal_id,
                    &part_id,
                    &user.text,
                    &value,
                );
            }
            Info::Shell(shell) => {
                reveal_id = shell.id.as_str().to_owned();
            }
            Info::Assistant(assistant) => {
                for entry in content_entries(assistant) {
                    let AssistantContent::Text(text_part) = entry.content else {
                        continue;
                    };
                    collect_matches_in_text(
                        &mut result,
                        assistant.id.as_str(),
                        TimelineSearchRole::Assistant,
                        &reveal_id,
                        &entry.id,
                        &text_part.text,
                        &value,
                    );
                }
            }
            _ => {}
        }
    }

    result
}

fn collect_matches_in_text(
    out: &mut Vec<TimelineSearchMatch>,
    message_id: &str,
    role: TimelineSearchRole,
    reveal_id: &str,
    part_id: &str,
    text: &str,
    lower_query: &str,
) {
    if text.is_empty() || lower_query.is_empty() {
        return;
    }
    let lower = text.to_lowercase();
    let mut from = 0usize;
    let mut occurrence = 0usize;

    while let Some(rel) = lower[from..].find(lower_query) {
        out.push(TimelineSearchMatch {
            message_id: message_id.to_owned(),
            role,
            reveal_id: reveal_id.to_owned(),
            part_id: part_id.to_owned(),
            occurrence,
            text: text.to_owned(),
        });
        occurrence += 1;
        from += rel + lower_query.len();
    }
}

/// Computes highlight ranges across rendered text bodies (host-independent mirror of `collectRanges`).
pub fn collect_highlight_ranges(
    parts: &[(&str, &str)],
    query: &str,
    active_part_id: Option<&str>,
    active_occurrence: Option<usize>,
) -> Vec<TextHighlightRange> {
    let lower_query = query.to_lowercase();
    if lower_query.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();

    for &(part_id, body_text) in parts {
        let is_active_part = active_part_id == Some(part_id);
        let lower_value = body_text.to_lowercase();
        let mut from = 0usize;
        let mut occurrence_in_part = 0usize;

        while let Some(rel) = lower_value[from..].find(&lower_query) {
            let at = from + rel;
            ranges.push(TextHighlightRange {
                part_id: part_id.to_owned(),
                start: at,
                end: at + lower_query.len(),
                active: is_active_part && active_occurrence == Some(occurrence_in_part),
            });
            occurrence_in_part += 1;
            from = at + lower_query.len();
        }
    }

    ranges
}

pub trait TimelineSearchHost {
    fn session_id(&self) -> Option<String>;
    fn messages(&self, session_id: &str) -> Vec<Info>;
    fn reveal_message(&mut self, reveal_id: &str, part_id: Option<&str>);
    fn pause_auto_scroll(&mut self);
}

#[derive(Clone, Debug)]
pub struct TimelineSearchController {
    value: String,
    active: usize,
    visible: bool,
    focus_tick: u64,
    matches: Vec<TimelineSearchMatch>,
}

impl Default for TimelineSearchController {
    fn default() -> Self {
        Self::new()
    }
}

impl TimelineSearchController {
    pub fn new() -> Self {
        Self {
            value: String::new(),
            active: 0,
            visible: false,
            focus_tick: 0,
            matches: Vec::new(),
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn query(&self) -> String {
        self.value.trim().to_lowercase()
    }

    pub fn focus_tick(&self) -> u64 {
        self.focus_tick
    }

    pub fn matches(&self) -> &[TimelineSearchMatch] {
        &self.matches
    }

    pub fn count(&self) -> usize {
        self.matches.len()
    }

    pub fn active_index(&self) -> usize {
        if self.matches.is_empty() || self.active >= self.matches.len() {
            0
        } else {
            self.active
        }
    }

    pub fn active_match(&self) -> Option<&TimelineSearchMatch> {
        self.matches.get(self.active_index())
    }

    pub fn active_part_id(&self) -> Option<&str> {
        self.active_match().map(|m| m.part_id.as_str())
    }

    pub fn active_occurrence(&self) -> Option<usize> {
        self.active_match().map(|m| m.occurrence)
    }

    pub fn open(&mut self) {
        self.visible = true;
        self.focus_tick += 1;
    }

    pub fn close(&mut self) {
        self.value.clear();
        self.active = 0;
        self.visible = false;
        self.matches.clear();
    }

    pub fn refresh<H: TimelineSearchHost>(&mut self, host: &H) {
        let q = self.query();
        if q.is_empty() {
            self.matches.clear();
            return;
        }
        let Some(session_id) = host.session_id() else {
            self.matches.clear();
            return;
        };
        let messages = host.messages(&session_id);
        self.matches = collect_timeline_search_matches(&messages, &q);
    }

    pub fn set_value<H: TimelineSearchHost>(&mut self, host: &mut H, value: impl Into<String>) {
        self.value = value.into();
        self.refresh(host);
        self.active = 0;

        if self.value.trim().is_empty() {
            return;
        }
        let Some(first) = self.matches.first().cloned() else {
            return;
        };
        host.pause_auto_scroll();
        host.reveal_message(&first.reveal_id, Some(&first.part_id));
    }

    pub fn move_by<H: TimelineSearchHost>(&mut self, host: &mut H, delta: isize) {
        self.refresh(host);
        let len = self.matches.len();
        if len == 0 {
            return;
        }
        let current = self.active_index() as isize;
        let next = (current + delta).rem_euclid(len as isize) as usize;
        self.active = next;
        if let Some(matched) = self.matches.get(next).cloned() {
            host.pause_auto_scroll();
            host.reveal_message(&matched.reveal_id, Some(&matched.part_id));
        }
    }
}

pub fn create_timeline_search_controller() -> TimelineSearchController {
    TimelineSearchController::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{
        self, Assistant, AssistantText, AssistantTime, CreatedTime, User,
    };

    struct FakeHost {
        session: Option<String>,
        messages: Vec<Info>,
        revealed: Vec<(String, Option<String>)>,
        paused: usize,
    }

    impl TimelineSearchHost for FakeHost {
        fn session_id(&self) -> Option<String> {
            self.session.clone()
        }

        fn messages(&self, _session_id: &str) -> Vec<Info> {
            self.messages.clone()
        }

        fn reveal_message(&mut self, reveal_id: &str, part_id: Option<&str>) {
            self.revealed
                .push((reveal_id.to_owned(), part_id.map(str::to_owned)));
        }

        fn pause_auto_scroll(&mut self) {
            self.paused += 1;
        }
    }

    #[test]
    fn searches_across_user_and_assistant_messages_and_wraps_navigation() {
        let messages = vec![
            Info::User(User {
                id: session_message::ID::make("u1"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: "Hello world".to_owned(),
                files: None,
                agents: None,
                skills: None,
            }),
            Info::Assistant(Box::new(Assistant {
                id: session_message::ID::make("a1"),
                metadata: None,
                agent: agent::ID::make("build"),
                model: model::Ref {
                    id: model::ID::make("m"),
                    provider_id: provider::ID::make("p"),
                    connection: None,
                    variant: None,
                },
                content: vec![AssistantContent::Text(AssistantText {
                    text: "world says HELLO again world".to_owned(),
                    state: None,
                })],
                snapshot: None,
                finish: None,
                raw_finish: None,
                provider_state: None,
                cost: None,
                cost_assessment: None,
                tokens: None,
                error: None,
                retry: None,
                time: AssistantTime {
                    created: DateTimeUtcFromMillis(2),
                    first: None,
                    streamed: None,
                    completed: None,
                },
            })),
        ];

        let mut host = FakeHost {
            session: Some("ses_1".to_owned()),
            messages,
            revealed: Vec::new(),
            paused: 0,
        };
        let mut ctrl = create_timeline_search_controller();
        ctrl.open();
        assert!(ctrl.visible());
        assert_eq!(ctrl.focus_tick(), 1);

        ctrl.set_value(&mut host, "world");
        assert_eq!(ctrl.count(), 3);
        assert_eq!(ctrl.active_index(), 0);
        assert_eq!(ctrl.active_part_id(), Some("u1:text:0"));
        assert_eq!(ctrl.active_occurrence(), Some(0));

        ctrl.move_by(&mut host, -1);
        assert_eq!(ctrl.active_index(), 2);
        assert_eq!(ctrl.active_part_id(), Some("a1:text:0"));
        assert_eq!(ctrl.active_occurrence(), Some(1));
        assert_eq!(host.paused, 2);

        let ranges = collect_highlight_ranges(
            &[("u1:text:0", "Hello world"), ("a1:text:0", "world says HELLO again world")],
            "world",
            ctrl.active_part_id(),
            ctrl.active_occurrence(),
        );
        assert_eq!(ranges.len(), 3);
        assert!(!ranges[0].active);
        assert!(!ranges[1].active);
        assert!(ranges[2].active);

        ctrl.close();
        assert!(!ctrl.visible());
        assert_eq!(ctrl.count(), 0);
    }
}
