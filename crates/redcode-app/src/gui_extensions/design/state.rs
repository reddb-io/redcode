//! 1:1 port of `packages/gui-extensions/src/design/state.ts`.

use crate::gui_extensions::sdk::Live;
use crate::schema::session_message::{AssistantContent, Info as SessionMessageInfo, ToolState};
use crate::util::design_review::{DesignReviewUrlOptions, design_review_url};
use crate::util::design_round_summary::{
    DesignRoundSummary, DesignShape, NoteActor, NoteShape, NoteStatus, RoundInput, RoundSummary,
    design_round_summary,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub trait DesignReviewSession {
    fn id(&self) -> &str;
    fn server_url(&self) -> &str;
}

pub trait DesignReviewBrowser<S> {
    fn attached(&self, session: &S) -> bool;
    fn open(&mut self, session: &S, url: String);
}

/// Opens a session's Design review beside it in the desktop's browser pane, at the review's stable address in its
/// simplified form, and says whether it did.
pub fn open_design_review_pane<S, B>(browser: &mut Live<B>, session: &S) -> bool
where
    S: DesignReviewSession,
    B: DesignReviewBrowser<S>,
{
    let Live::Active { value, .. } = browser else {
        return false;
    };
    if !value.attached(session) {
        return false;
    }
    let url = design_review_url(
        session.server_url(),
        session.id(),
        Some(DesignReviewUrlOptions {
            embed: true,
            canvas: false,
        }),
    );
    value.open(session, url);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesignStatusBucket {
    Draft,
    Review,
    Approved,
    Closed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignStatusInput<'a> {
    pub revision: Option<&'a str>,
    pub approved_revision: Option<&'a str>,
    pub ended: bool,
}

/// Where a design stands in its review: the same buckets the terminal's Design list shows.
pub fn design_status(design: &DesignStatusInput<'_>) -> DesignStatusBucket {
    if design.ended {
        return DesignStatusBucket::Closed;
    }
    if let Some(rev) = design.revision.filter(|r| !r.is_empty()) {
        if design.approved_revision == Some(rev) {
            return DesignStatusBucket::Approved;
        }
        return DesignStatusBucket::Review;
    }
    DesignStatusBucket::Draft
}

/// The newest completed `design_preview` call, so the Design tab opens once per new preview.
pub fn latest_design_preview(messages: &[SessionMessageInfo]) -> Option<String> {
    for message in messages.iter().rev() {
        let SessionMessageInfo::Assistant(assistant) = message else {
            continue;
        };
        for content in assistant.content.iter().rev() {
            if let AssistantContent::Tool(tool) = content
                && tool.name == "design_preview"
                && matches!(tool.state, ToolState::Completed(_))
            {
                return Some(tool.id.clone());
            }
        }
    }
    None
}

/// Changes after which the session's designs are worth reading again: finished Design tool calls
/// and the prompts that record browser feedback or an approval.
pub fn design_activity(messages: &[SessionMessageInfo]) -> usize {
    messages.iter().fold(0usize, |count, message| match message {
        SessionMessageInfo::Assistant(assistant) => {
            count
                + assistant
                    .content
                    .iter()
                    .filter(|content| {
                        matches!(
                            content,
                            AssistantContent::Tool(tool)
                                if tool.name.starts_with("design_")
                                    && matches!(tool.state, ToolState::Completed(_))
                        )
                    })
                    .count()
        }
        SessionMessageInfo::User(user) => {
            let source = user
                .metadata
                .as_ref()
                .and_then(|m| m.get("source"))
                .and_then(Value::as_str);
            if matches!(source, Some("design.feedback" | "design.approval")) {
                count + 1
            } else {
                count
            }
        }
        SessionMessageInfo::Synthetic(syn) => {
            let source = syn
                .metadata
                .as_ref()
                .and_then(|m| m.get("source"))
                .and_then(Value::as_str);
            if matches!(source, Some("design.feedback" | "design.approval")) {
                count + 1
            } else {
                count
            }
        }
        _ => count,
    })
}

fn attention_rank(status: NoteStatus) -> u8 {
    match status {
        NoteStatus::Open => 0,
        NoteStatus::Unresolved => 1,
        NoteStatus::Partial => 2,
        NoteStatus::Accepted => 3,
        NoteStatus::Resolved => 4,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignNoteItem {
    pub target: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignNote {
    pub feedback: String,
    pub index: usize,
    pub round: u64,
    pub item: DesignNoteItem,
    pub status: NoteStatus,
    pub updated: u64,
    pub addressed: bool,
    pub by: Option<NoteActor>,
}

impl NoteShape for DesignNote {
    fn round(&self) -> u64 {
        self.round
    }
    fn status(&self) -> NoteStatus {
        self.status
    }
    fn is_addressed(&self) -> bool {
        self.addressed
    }
    fn by(&self) -> Option<NoteActor> {
        self.by
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignReviewView<Note> {
    pub summary: DesignRoundSummary<Note>,
    pub round: Option<RoundSummary<Note>>,
    pub earlier: usize,
    pub notes: Vec<Note>,
}

pub fn design_review<Note: NoteShape + Clone>(
    design: &DesignShape<Note>,
    revisions: Option<&[&str]>,
) -> DesignReviewView<Note> {
    let summary = design_round_summary(design, revisions);
    let round = summary.latest.clone();
    let earlier = summary.open - round.as_ref().map_or(0, |r| r.open);
    let mut notes = round.as_ref().map(|r| r.notes.clone()).unwrap_or_default();
    notes.sort_by_key(|note| attention_rank(note.status()));

    DesignReviewView {
        summary,
        round,
        earlier,
        notes,
    }
}

pub fn make_round_input(number: u64, revision: &str, published: Option<&str>) -> RoundInput {
    RoundInput {
        number,
        revision: revision.to_string(),
        published: published.map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{
        self, Assistant, AssistantTime, AssistantTool, AssistantToolTime, CreatedTime,
        Synthetic as MsgSynthetic, ToolStateCompleted, ToolStateRunning, User,
    };
    use crate::schema::tool;
    use crate::util::design_round_summary::RevisionRef;
    use serde_json::{Map, json};

    fn assistant(id: &str, tools: &[(&str, &str, bool)]) -> SessionMessageInfo {
        SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("design"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content: tools
                .iter()
                .map(|&(tool_id, name, done)| {
                    AssistantContent::Tool(Box::new(AssistantTool {
                        id: tool_id.to_string(),
                        name: name.to_string(),
                        executed: None,
                        provider_state: None,
                        provider_result_state: None,
                        time: AssistantToolTime {
                            created: DateTimeUtcFromMillis(1),
                            ran: None,
                            completed: None,
                        },
                        state: if done {
                            ToolState::Completed(ToolStateCompleted {
                                input: Map::new(),
                                content: vec![tool::Content::Text(tool::TextContent {
                                    text: "ok".to_string(),
                                })],
                                metadata: None,
                            })
                        } else {
                            ToolState::Running(ToolStateRunning {
                                input: Map::new(),
                                metadata: Map::new(),
                            })
                        },
                    }))
                })
                .collect(),
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
            retry: None,
            error: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(1),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    #[test]
    fn design_status_uses_terminal_buckets() {
        assert_eq!(
            design_status(&DesignStatusInput {
                revision: None,
                approved_revision: None,
                ended: false
            }),
            DesignStatusBucket::Draft
        );
        assert_eq!(
            design_status(&DesignStatusInput {
                revision: Some("rev_1"),
                approved_revision: None,
                ended: false
            }),
            DesignStatusBucket::Review
        );
        assert_eq!(
            design_status(&DesignStatusInput {
                revision: Some("rev_2"),
                approved_revision: Some("rev_1"),
                ended: false
            }),
            DesignStatusBucket::Review
        );
        assert_eq!(
            design_status(&DesignStatusInput {
                revision: Some("rev_2"),
                approved_revision: Some("rev_2"),
                ended: false
            }),
            DesignStatusBucket::Approved
        );
        assert_eq!(
            design_status(&DesignStatusInput {
                revision: Some("rev_2"),
                approved_revision: Some("rev_2"),
                ended: true
            }),
            DesignStatusBucket::Closed
        );
    }

    #[test]
    fn latest_design_preview_returns_newest_finished_preview() {
        let messages = vec![
            assistant("a1", &[("call_1", "design_preview", true)]),
            assistant(
                "a2",
                &[
                    ("call_2", "design_preview", true),
                    ("call_3", "design_preview", false),
                    ("call_4", "read", true),
                ],
            ),
        ];
        assert_eq!(latest_design_preview(&messages).as_deref(), Some("call_2"));
        assert_eq!(latest_design_preview(&[]), None);
    }

    #[test]
    fn design_activity_counts_finished_design_tools_and_design_prompts() {
        let mut feedback_meta = Map::new();
        feedback_meta.insert("source".to_string(), json!("design.feedback"));
        let mut approval_meta = Map::new();
        approval_meta.insert("source".to_string(), json!("design.approval"));

        let messages = vec![
            assistant(
                "a1",
                &[
                    ("call_1", "design_document", true),
                    ("call_2", "design_preview", false),
                    ("call_3", "bash", true),
                ],
            ),
            SessionMessageInfo::User(User {
                id: session_message::ID::make("u1"),
                metadata: Some(feedback_meta),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(2),
                },
                text: "feedback".to_string(),
                files: None,
                agents: None,
                skills: None,
            }),
            SessionMessageInfo::Synthetic(MsgSynthetic {
                id: session_message::ID::make("s1"),
                metadata: Some(approval_meta),
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(3),
                },
                text: "approved".to_string(),
                description: None,
            }),
            SessionMessageInfo::User(User {
                id: session_message::ID::make("u2"),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis(4),
                },
                text: "hello".to_string(),
                files: None,
                agents: None,
                skills: None,
            }),
        ];
        assert_eq!(design_activity(&messages), 3);
    }

    fn note(round: u64, index: usize, status: NoteStatus) -> DesignNote {
        DesignNote {
            feedback: format!("msg_{round}"),
            index,
            round,
            item: DesignNoteItem {
                target: format!("#n{index}"),
                text: format!("Note {index}"),
            },
            status,
            updated: 1,
            addressed: false,
            by: None,
        }
    }

    #[test]
    fn design_review_summarizes_newest_round_orders_notes_and_names_revision() {
        let revisions = ["rev_3", "rev_2", "rev_1"];
        let review = design_review(
            &DesignShape {
                revision: Some("rev_3".to_string()),
                ended: false,
                end_requested: true,
                rounds: vec![
                    make_round_input(1, "rev_1", Some("rev_2")),
                    make_round_input(2, "rev_2", Some("rev_3")),
                ],
                notes: vec![
                    note(1, 1, NoteStatus::Open),
                    note(2, 1, NoteStatus::Resolved),
                    note(2, 2, NoteStatus::Partial),
                    note(2, 3, NoteStatus::Unresolved),
                    note(2, 4, NoteStatus::Accepted),
                ],
            },
            Some(&revisions),
        );

        let round = review.round.as_ref().unwrap();
        assert_eq!(round.number, 2);
        assert_eq!(round.resolved, 1);
        assert_eq!(round.partial, 1);
        assert_eq!(round.unresolved, 1);
        assert_eq!(round.accepted, 1);
        assert_eq!(round.open, 0);

        let statuses: Vec<NoteStatus> = review.notes.iter().map(|n| n.status).collect();
        assert_eq!(
            statuses,
            vec![
                NoteStatus::Unresolved,
                NoteStatus::Partial,
                NoteStatus::Accepted,
                NoteStatus::Resolved,
            ]
        );
        assert_eq!(review.earlier, 1);
        assert_eq!(
            review.summary.revision,
            Some(RevisionRef {
                id: "rev_3".to_string(),
                ordinal: 3
            })
        );
        assert!(review.summary.end_requested);

        let empty = design_review(&DesignShape::<DesignNote>::default(), None);
        assert!(empty.round.is_none());
        assert!(empty.notes.is_empty());
        assert_eq!(empty.earlier, 0);
    }

    struct TestSession {
        id: String,
        url: String,
    }

    impl DesignReviewSession for TestSession {
        fn id(&self) -> &str {
            &self.id
        }
        fn server_url(&self) -> &str {
            &self.url
        }
    }

    struct MockBrowserPane {
        attached: bool,
        opened: Vec<String>,
    }

    impl DesignReviewBrowser<TestSession> for MockBrowserPane {
        fn attached(&self, _session: &TestSession) -> bool {
            self.attached
        }
        fn open(&mut self, _session: &TestSession, url: String) {
            self.opened.push(url);
        }
    }

    #[test]
    fn open_design_review_pane_opens_only_when_active_and_attached() {
        let session = TestSession {
            id: "ses_a".to_string(),
            url: "http://127.0.0.1:4096".to_string(),
        };

        let mut active_attached = Live::Active {
            value: MockBrowserPane {
                attached: true,
                opened: Vec::new(),
            },
            generation: 1,
        };
        assert!(open_design_review_pane(&mut active_attached, &session));
        if let Live::Active { value, .. } = active_attached {
            assert_eq!(
                value.opened,
                vec!["http://127.0.0.1:4096/design/session/ses_a/review?embed=1"]
            );
        }

        let mut detached = Live::Active {
            value: MockBrowserPane {
                attached: false,
                opened: Vec::new(),
            },
            generation: 1,
        };
        assert!(!open_design_review_pane(&mut detached, &session));

        let mut pending: Live<MockBrowserPane> = Live::Pending;
        assert!(!open_design_review_pane(&mut pending, &session));

        let mut inactive: Live<MockBrowserPane> = Live::Inactive {
            reason: "disabled".to_string(),
        };
        assert!(!open_design_review_pane(&mut inactive, &session));
    }
}
