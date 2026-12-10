//! 1:1 port of `packages/util/src/design-round-summary.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteStatus {
    Open,
    Resolved,
    Partial,
    Unresolved,
    Accepted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteActor {
    Agent,
    Reviewer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundStage {
    Received,
    Fixing,
    Published,
    Recorded,
}

pub trait NoteShape {
    fn round(&self) -> u64;
    fn status(&self) -> NoteStatus;
    fn is_addressed(&self) -> bool {
        false
    }
    fn by(&self) -> Option<NoteActor> {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundInput {
    pub number: u64,
    pub revision: String,
    pub published: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DesignShape<Note> {
    pub revision: Option<String>,
    pub ended: bool,
    pub end_requested: bool,
    pub rounds: Vec<RoundInput>,
    pub notes: Vec<Note>,
}

impl<Note> Default for DesignShape<Note> {
    fn default() -> Self {
        Self {
            revision: None,
            ended: false,
            end_requested: false,
            rounds: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// A revision and its number in the design's history (R7); `ordinal` is 0 when the revision list lacks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionRef {
    pub id: String,
    pub ordinal: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundSummary<Note> {
    pub number: u64,
    pub stage: RoundStage,
    /// The revision under review when the round opened.
    pub opened: RevisionRef,
    /// The revision the agent published as the round's answer, once there is one.
    pub published: Option<RevisionRef>,
    pub notes: Vec<Note>,
    pub total: usize,
    /// Notes still without an outcome.
    pub open: usize,
    /// Notes the agent marked addressed or that have an outcome (an outcome keeps the mark).
    pub addressed: usize,
    /// Notes with an outcome.
    pub recorded: usize,
    pub resolved: usize,
    pub partial: usize,
    pub unresolved: usize,
    pub accepted: usize,
    /// Outcomes the reviewer recorded from the review page (always unresolved or accepted).
    pub reviewer: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignRoundSummary<Note> {
    pub rounds: Vec<RoundSummary<Note>>,
    pub latest: Option<RoundSummary<Note>>,
    pub pending: Vec<RoundSummary<Note>>,
    pub answered: Option<RoundSummary<Note>>,
    /// Notes without an outcome across every round: the rule approval and ending the review use.
    pub open: usize,
    pub revision: Option<RevisionRef>,
    /// The reviewer sent Send & end with notes: the review ends by itself once every note has an outcome.
    pub end_requested: bool,
    pub ended: bool,
}

/// The rounds of one design, oldest first, with the views the surfaces share.
pub fn design_round_summary<Note: NoteShape + Clone>(
    design: &DesignShape<Note>,
    revisions: Option<&[&str]>,
) -> DesignRoundSummary<Note> {
    let rev_slice = revisions.unwrap_or(&[]);
    let make_ref = |id: &str| RevisionRef {
        id: id.to_owned(),
        ordinal: revision_ordinal(rev_slice, id),
    };

    let rounds: Vec<RoundSummary<Note>> = design
        .rounds
        .iter()
        .map(|round| {
            let notes: Vec<Note> = design
                .notes
                .iter()
                .filter(|note| note.round() == round.number)
                .cloned()
                .collect();
            let count = |pred: fn(&Note) -> bool| notes.iter().filter(|n| pred(n)).count();
            let addressed = count(|n| n.status() != NoteStatus::Open || n.is_addressed());
            let recorded = count(|n| n.status() != NoteStatus::Open);
            let total = notes.len();
            let stage = if round.published.as_deref().is_some_and(|p| !p.is_empty()) {
                if recorded == total {
                    RoundStage::Recorded
                } else {
                    RoundStage::Published
                }
            } else if addressed > 0 {
                RoundStage::Fixing
            } else {
                RoundStage::Received
            };
            RoundSummary {
                number: round.number,
                stage,
                opened: make_ref(&round.revision),
                published: round
                    .published
                    .as_deref()
                    .filter(|p| !p.is_empty())
                    .map(&make_ref),
                total,
                open: total - recorded,
                addressed,
                recorded,
                resolved: count(|n| n.status() == NoteStatus::Resolved),
                partial: count(|n| n.status() == NoteStatus::Partial),
                unresolved: count(|n| n.status() == NoteStatus::Unresolved),
                accepted: count(|n| n.status() == NoteStatus::Accepted),
                reviewer: count(|n| {
                    n.status() != NoteStatus::Open && n.by() == Some(NoteActor::Reviewer)
                }),
                notes,
            }
        })
        .collect();

    let latest = rounds.last().cloned();
    let pending: Vec<RoundSummary<Note>> = rounds
        .iter()
        .filter(|round| round.open > 0)
        .rev()
        .cloned()
        .collect();
    let answered = latest
        .as_ref()
        .filter(|r| r.total > 0 && r.open == 0)
        .cloned();
    let open = rounds.iter().map(|round| round.open).sum();
    let revision = design
        .revision
        .as_deref()
        .filter(|r| !r.is_empty())
        .map(&make_ref);

    DesignRoundSummary {
        rounds,
        latest,
        pending,
        answered,
        open,
        revision,
        end_requested: !design.ended && design.end_requested,
        ended: design.ended,
    }
}

/// A revision's number in its design's history (R7): its position in the immutable revision list
/// the server returns newest first, so no counter is stored. 0 for a revision the list does not hold.
pub fn revision_ordinal<S: AsRef<str>>(revisions: &[S], id: &str) -> usize {
    revisions
        .iter()
        .position(|rev| rev.as_ref() == id)
        .map_or(0, |index| revisions.len() - index)
}

#[derive(Clone, Debug, Default)]
pub struct AnnouncedToolState {
    pub status: String,
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default)]
pub struct AnnouncedTool {
    pub name: String,
    pub state: AnnouncedToolState,
}

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// The revision ordinals the agent's own tool results announced in a transcript.
pub fn announced_ordinals<'a>(
    tools: impl IntoIterator<Item = &'a AnnouncedTool>,
) -> BTreeMap<String, i64> {
    let mut map = BTreeMap::new();
    for tool in tools {
        if tool.name != "design_preview" && tool.name != "design_history" {
            continue;
        }
        if tool.state.status != "completed" {
            continue;
        }
        let Some(meta) = tool.state.metadata.as_ref() else {
            continue;
        };
        let Some(revision) = meta.get("revision").and_then(Value::as_str) else {
            continue;
        };
        let Some(ordinal_val) = meta.get("ordinal") else {
            continue;
        };
        let ordinal = if let Some(i) = ordinal_val.as_i64() {
            if (i as f64).abs() <= MAX_SAFE_INTEGER {
                Some(i)
            } else {
                None
            }
        } else if let Some(f) = ordinal_val.as_f64() {
            if f.is_finite() && f.fract() == 0.0 && f.abs() <= MAX_SAFE_INTEGER {
                Some(f as i64)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(ord) = ordinal {
            map.insert(revision.to_owned(), ord);
        }
    }
    map
}

/// The outcome counts of a round as one phrase, zero counts left out:
/// `12 resolved · 1 partial · 1 unresolved`.
pub fn outcome_tally<Note>(round: &RoundSummary<Note>) -> String {
    let counts = [
        ("resolved", round.resolved),
        ("partial", round.partial),
        ("unresolved", round.unresolved),
        ("accepted", round.accepted),
    ];
    counts
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(status, count)| format!("{count} {status}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestNote {
        round: u64,
        status: NoteStatus,
        addressed: bool,
        by: Option<NoteActor>,
    }

    impl NoteShape for TestNote {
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

    fn note(round: u64, status: NoteStatus) -> TestNote {
        TestNote {
            round,
            status,
            addressed: false,
            by: None,
        }
    }

    #[test]
    fn names_each_stage_from_the_document_alone() {
        let stage = |published: Option<&str>, notes: Vec<TestNote>| {
            design_round_summary(
                &DesignShape {
                    revision: Some("rev_1".into()),
                    rounds: vec![RoundInput {
                        number: 1,
                        revision: "rev_1".into(),
                        published: published.map(str::to_owned),
                    }],
                    notes,
                    ..DesignShape::default()
                },
                None,
            )
            .latest
            .map(|r| r.stage)
        };

        assert_eq!(stage(None, vec![note(1, NoteStatus::Open)]), Some(RoundStage::Received));
        assert_eq!(
            stage(
                None,
                vec![
                    TestNote {
                        addressed: true,
                        ..note(1, NoteStatus::Open)
                    },
                    note(1, NoteStatus::Open),
                ]
            ),
            Some(RoundStage::Fixing)
        );
        assert_eq!(
            stage(
                Some("rev_2"),
                vec![note(1, NoteStatus::Resolved), note(1, NoteStatus::Open)]
            ),
            Some(RoundStage::Published)
        );
        assert_eq!(
            stage(
                Some("rev_2"),
                vec![note(1, NoteStatus::Resolved), note(1, NoteStatus::Accepted)]
            ),
            Some(RoundStage::Recorded)
        );
    }

    #[test]
    fn counts_outcomes_and_keeps_a_finished_round_with_partial_and_unresolved_notes_visible() {
        let revisions = ["rev_3", "rev_2", "rev_1"];
        let summary = design_round_summary(
            &DesignShape {
                revision: Some("rev_3".into()),
                rounds: vec![
                    RoundInput {
                        number: 1,
                        revision: "rev_1".into(),
                        published: Some("rev_2".into()),
                    },
                    RoundInput {
                        number: 2,
                        revision: "rev_2".into(),
                        published: Some("rev_3".into()),
                    },
                ],
                notes: vec![
                    note(1, NoteStatus::Resolved),
                    note(2, NoteStatus::Resolved),
                    note(2, NoteStatus::Resolved),
                    note(2, NoteStatus::Partial),
                    note(2, NoteStatus::Unresolved),
                    TestNote {
                        by: Some(NoteActor::Reviewer),
                        ..note(2, NoteStatus::Accepted)
                    },
                ],
                ..DesignShape::default()
            },
            Some(&revisions),
        );

        assert!(summary.pending.is_empty());
        assert_eq!(summary.open, 0);
        let answered = summary.answered.as_ref().expect("answered round");
        assert_eq!(answered.number, 2);
        assert_eq!(answered.total, 5);
        assert_eq!(answered.open, 0);
        assert_eq!(answered.recorded, 5);
        assert_eq!(answered.resolved, 2);
        assert_eq!(answered.partial, 1);
        assert_eq!(answered.unresolved, 1);
        assert_eq!(answered.accepted, 1);
        assert_eq!(answered.reviewer, 1);
        assert_eq!(
            answered.opened,
            RevisionRef {
                id: "rev_2".into(),
                ordinal: 2
            }
        );
        assert_eq!(
            answered.published,
            Some(RevisionRef {
                id: "rev_3".into(),
                ordinal: 3
            })
        );
        assert_eq!(
            outcome_tally(answered),
            "2 resolved · 1 partial · 1 unresolved · 1 accepted"
        );
        assert_eq!(
            summary.revision,
            Some(RevisionRef {
                id: "rev_3".into(),
                ordinal: 3
            })
        );
    }

    #[test]
    fn lists_rounds_with_open_notes_newest_first_and_has_no_answered_round_while_the_newest_is_open()
    {
        let summary = design_round_summary(
            &DesignShape {
                revision: Some("rev_2".into()),
                rounds: vec![
                    RoundInput {
                        number: 1,
                        revision: "rev_1".into(),
                        published: Some("rev_2".into()),
                    },
                    RoundInput {
                        number: 2,
                        revision: "rev_2".into(),
                        published: None,
                    },
                ],
                notes: vec![
                    note(1, NoteStatus::Open),
                    note(1, NoteStatus::Resolved),
                    TestNote {
                        addressed: true,
                        ..note(2, NoteStatus::Open)
                    },
                    note(2, NoteStatus::Open),
                ],
                ..DesignShape::default()
            },
            None,
        );
        let pending_nums: Vec<u64> = summary.pending.iter().map(|r| r.number).collect();
        assert_eq!(pending_nums, vec![2, 1]);
        assert_eq!(summary.pending[0].open, 2);
        assert_eq!(summary.pending[0].addressed, 1);
        assert_eq!(summary.pending[0].recorded, 0);
        assert!(summary.answered.is_none());
        assert_eq!(summary.open, 3);
        assert_eq!(
            summary.revision,
            Some(RevisionRef {
                id: "rev_2".into(),
                ordinal: 0
            })
        );
    }

    #[test]
    fn reports_a_pending_end_only_while_the_review_is_open() {
        let base = DesignShape::<TestNote> {
            revision: Some("rev_1".into()),
            ..DesignShape::default()
        };
        assert!(
            design_round_summary(
                &DesignShape {
                    end_requested: true,
                    ..base.clone()
                },
                None
            )
            .end_requested
        );
        let ended = design_round_summary(
            &DesignShape {
                end_requested: true,
                ended: true,
                ..base.clone()
            },
            None,
        );
        assert!(!ended.end_requested);
        assert!(ended.ended);

        let idle = design_round_summary(&base, None);
        assert!(!idle.end_requested);
        assert!(!idle.ended);
        assert!(idle.latest.is_none());

        assert!(
            design_round_summary(&DesignShape::<TestNote>::default(), None)
                .revision
                .is_none()
        );
    }

    #[test]
    fn revision_ordinal_counts_from_the_oldest_revision() {
        let revisions = ["rev_3", "rev_2", "rev_1"];
        assert_eq!(revision_ordinal(&revisions, "rev_3"), 3);
        assert_eq!(revision_ordinal(&revisions, "rev_1"), 1);
        assert_eq!(revision_ordinal(&revisions, "rev_9"), 0);
    }

    #[test]
    fn announced_ordinals_reads_completed_design_preview_and_design_history_results() {
        let tool = |name: &str, status: &str, meta: Value| AnnouncedTool {
            name: name.into(),
            state: AnnouncedToolState {
                status: status.into(),
                metadata: meta.as_object().cloned(),
            },
        };
        let tools = [
            tool(
                "design_preview",
                "completed",
                json!({ "designID": "design_a", "revision": "rev_1", "ordinal": 1 }),
            ),
            tool(
                "design_history",
                "completed",
                json!({ "designID": "design_a", "revision": "rev_2", "ordinal": 2 }),
            ),
            tool(
                "design_preview",
                "running",
                json!({ "revision": "rev_3", "ordinal": 3 }),
            ),
            tool(
                "design_preview",
                "completed",
                json!({ "revision": "rev_4", "ordinal": "4" }),
            ),
            tool(
                "read",
                "completed",
                json!({ "revision": "rev_5", "ordinal": 5 }),
            ),
        ];
        let ordinals = announced_ordinals(&tools);
        let pairs: Vec<(&str, i64)> = ordinals.iter().map(|(k, &v)| (k.as_str(), v)).collect();
        assert_eq!(pairs, vec![("rev_1", 1), ("rev_2", 2)]);
    }
}
