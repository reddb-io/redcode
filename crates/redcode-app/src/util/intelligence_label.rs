//! 1:1 port of `packages/util/src/intelligence-label.ts`.
//!
//! What the S1 / S2 indicator says about a session, in the same words in every surface.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// What the session's latest dual evaluation says, when it is worth saying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Unavailable,
    Inconclusive,
    NeedsRevision,
}

/// Indicator state shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Offline,
    Setup,
    Observing,
    Unavailable,
    Unsure,
    Flagged,
}

/// Indicator tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Warning,
    Info,
    Muted,
}

/// The indicator's words, the same in the TUI and the desktop.
pub fn labels(state: State) -> &'static str {
    match state {
        State::Offline => "S1/S2 offline",
        State::Setup => "S1/S2 setup",
        State::Observing => "S1 observing",
        State::Unavailable => "S1 unavailable",
        State::Unsure => "S1 unsure",
        State::Flagged => "S1 flagged answer",
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OutcomeInput<'a> {
    pub mode: Option<&'a str>,
    pub history_failed: bool,
    pub decision: Option<&'a str>,
}

/// The latest dual evaluation's outcome, in words that do not read as an outage unless S1 truly
/// was unreachable. Nothing outside dual mode: observation never intervenes, and single mode has
/// no S1.
pub fn outcome(input: OutcomeInput<'_>) -> Option<Outcome> {
    if input.mode != Some("dual") {
        return None;
    }
    if input.history_failed {
        return Some(Outcome::Unavailable);
    }
    match input.decision {
        Some("unavailable") => Some(Outcome::Unavailable),
        Some("inconclusive") => Some(Outcome::Inconclusive),
        Some("needs_revision") => Some(Outcome::NeedsRevision),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StateInput<'a> {
    pub failed: bool,
    pub onboarding: Option<&'a str>,
    pub mode: Option<&'a str>,
    pub outcome: Option<Outcome>,
}

/// What the indicator says, or nothing. `onboarding` is the roles' setup state, `None` while the
/// status loads, which says nothing yet.
pub fn state(input: StateInput<'_>) -> Option<State> {
    if input.failed {
        return Some(State::Offline);
    }
    let onboarding = input.onboarding?;
    if onboarding != "completed" {
        return Some(State::Setup);
    }
    if input.mode == Some("observe") {
        return Some(State::Observing);
    }
    match input.outcome {
        Some(Outcome::Unavailable) => Some(State::Unavailable),
        Some(Outcome::Inconclusive) => Some(State::Unsure),
        Some(Outcome::NeedsRevision) => Some(State::Flagged),
        None => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ToneInput {
    pub failed: bool,
    pub outcome: Option<Outcome>,
}

/// Only a real outage takes the warning tone: a flagged or unsure answer is S1 working, not S1 broken.
pub fn tone(input: ToneInput) -> Tone {
    if input.failed || input.outcome == Some(Outcome::Unavailable) {
        return Tone::Warning;
    }
    if input.outcome.is_some() {
        return Tone::Info;
    }
    Tone::Muted
}

/// The gate and classification answers the scored label reads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answerish {
    pub r#type: String,
    pub noul: Option<f64>,
    pub confidence: Option<f64>,
}

/// How sure the latest evaluation speaks: the weakest answer's certainty — one minus the worst
/// gate probability, or the lowest answer confidence. `None` when the answers hold nothing to read.
pub fn sureness(answers: Option<&BTreeMap<String, Answerish>>) -> Option<f64> {
    let answers = answers?;
    let mut min_value: Option<f64> = None;
    for answer in answers.values() {
        let value = if answer.r#type == "noul" {
            answer.noul.map(|n| 1.0 - n)
        } else {
            answer.confidence
        };
        if let Some(v) = value {
            min_value = Some(match min_value {
                Some(cur) => cur.min(v),
                None => v,
            });
        }
    }
    min_value
}

/// The scored words for an inconclusive verdict: the margin S1 actually had, instead of a bare
/// "unsure". The same words in the TUI and the desktop.
pub fn scored(state: State, sureness: Option<f64>) -> String {
    if state == State::Unsure
        && let Some(s) = sureness
    {
        let pct = (s * 100.0 + 0.5).floor() as i64;
        return format!("S1 {pct}% sure");
    }
    labels(state).to_owned()
}

/// The workspace state an evaluation read, as one short line per subject: what the review actually
/// saw, shown beside its verdict. Unknown shapes stay quiet instead of guessing.
pub fn read_digest(read: Option<&Value>) -> Option<String> {
    let map = read?.as_object()?;
    let mut parts = Vec::new();
    for (subject, slice) in map {
        if let Some(text) = slice.as_str() {
            parts.push(format!("{subject}: {text}"));
            continue;
        }
        let Some(record) = slice.as_object() else {
            continue;
        };
        let mut bits = Vec::new();
        if let Some(files) = record.get("files").and_then(Value::as_array) {
            bits.push(format!("{} files", files.len()));
        }
        if let Some(todos) = record.get("todos").and_then(Value::as_object) {
            let counts: Vec<String> = todos
                .iter()
                .filter_map(|(status, count)| {
                    let n = count.as_f64()?;
                    if n > 0.0 {
                        let rendered = if n.fract() == 0.0 {
                            format!("{}", n as i64)
                        } else {
                            format!("{n}")
                        };
                        Some(format!("{rendered} {status}"))
                    } else {
                        None
                    }
                })
                .collect();
            if counts.is_empty() {
                bits.push("no tasks".to_owned());
            } else {
                bits.push(counts.join(", "));
            }
        }
        if let Some(goal) = record.get("goal").and_then(Value::as_str) {
            bits.push(format!("goal {goal}"));
        }
        if !bits.is_empty() {
            parts.push(format!("{subject}: {}", bits.join(", ")));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

/// The S1 evaluator's transport as people know it, such as `OpenRouter`; an unknown transport as written.
pub fn transport_name(transport: &str) -> String {
    match transport {
        "opencode-zen" => "OpenCode Zen",
        "openrouter" => "OpenRouter",
        "typesafe" => "TypeSafe",
        "red-router" => "RedRouter",
        "cloudflare-ai-gateway" => "Cloudflare AI Gateway",
        "vercel" => "Vercel",
        "vivgrid" => "Vivgrid",
        "nano-gpt" => "NanoGPT",
        other => other,
    }
    .to_owned()
}

/// The S1 evaluator's model without its vendor path, with the JEV family named as such.
pub fn model_name(model: &str) -> String {
    let base = model.rsplit('/').next().unwrap_or(model);
    let bytes = base.as_bytes();
    if bytes.len() >= 4
        && bytes[..3].eq_ignore_ascii_case(b"jev")
        && matches!(bytes[3], b'-' | b'_' | b' ')
    {
        format!("JEV {}", &base[4..])
    } else {
        base.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_an_outcome_only_from_dual_evaluations_worth_mentioning() {
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("dual"),
                history_failed: false,
                decision: Some("needs_revision"),
            }),
            Some(Outcome::NeedsRevision)
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("dual"),
                history_failed: false,
                decision: Some("inconclusive"),
            }),
            Some(Outcome::Inconclusive)
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("dual"),
                history_failed: false,
                decision: Some("approved"),
            }),
            None
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("dual"),
                history_failed: false,
                decision: None,
            }),
            None
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("dual"),
                history_failed: true,
                decision: None,
            }),
            Some(Outcome::Unavailable)
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("observe"),
                history_failed: true,
                decision: Some("unavailable"),
            }),
            None
        );
        assert_eq!(
            outcome(OutcomeInput {
                mode: Some("single"),
                history_failed: false,
                decision: Some("needs_revision"),
            }),
            None
        );
    }

    #[test]
    fn says_expected_state_for_all_rows() {
        let rows: &[(StateInput<'_>, Option<State>)] = &[
            (
                StateInput {
                    failed: true,
                    onboarding: None,
                    mode: None,
                    outcome: None,
                },
                Some(State::Offline),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: None,
                    mode: Some("dual"),
                    outcome: None,
                },
                None,
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("pending"),
                    mode: Some("dual"),
                    outcome: Some(Outcome::Unavailable),
                },
                Some(State::Setup),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("deferred"),
                    mode: Some("single"),
                    outcome: None,
                },
                Some(State::Setup),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("observe"),
                    outcome: None,
                },
                Some(State::Observing),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("dual"),
                    outcome: Some(Outcome::Unavailable),
                },
                Some(State::Unavailable),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("dual"),
                    outcome: Some(Outcome::Inconclusive),
                },
                Some(State::Unsure),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("dual"),
                    outcome: Some(Outcome::NeedsRevision),
                },
                Some(State::Flagged),
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("dual"),
                    outcome: None,
                },
                None,
            ),
            (
                StateInput {
                    failed: false,
                    onboarding: Some("completed"),
                    mode: Some("single"),
                    outcome: None,
                },
                None,
            ),
        ];

        for &(input, expected) in rows {
            assert_eq!(state(input), expected);
        }
    }

    #[test]
    fn keeps_the_warning_tone_for_real_outages() {
        assert_eq!(
            tone(ToneInput {
                failed: true,
                outcome: None,
            }),
            Tone::Warning
        );
        assert_eq!(
            tone(ToneInput {
                failed: false,
                outcome: Some(Outcome::Unavailable),
            }),
            Tone::Warning
        );
        assert_eq!(
            tone(ToneInput {
                failed: false,
                outcome: Some(Outcome::NeedsRevision),
            }),
            Tone::Info
        );
        assert_eq!(
            tone(ToneInput {
                failed: false,
                outcome: None,
            }),
            Tone::Muted
        );
    }

    #[test]
    fn names_evaluators_as_people_know_them() {
        assert_eq!(transport_name("red-router"), "RedRouter");
        assert_eq!(transport_name("custom"), "custom");
        assert_eq!(model_name("vendor/jev-mini"), "JEV mini");
        assert_eq!(model_name("gpt-5-mini"), "gpt-5-mini");
    }

    #[test]
    fn sureness_is_the_weakest_answers_certainty() {
        let gate = Answerish {
            r#type: "noul".into(),
            noul: Some(0.3),
            confidence: None,
        };
        let sure_gate = Answerish {
            r#type: "noul".into(),
            noul: Some(0.05),
            confidence: None,
        };
        let choice = Answerish {
            r#type: "choice".into(),
            noul: None,
            confidence: Some(0.9),
        };

        assert_eq!(sureness(None), None);
        assert_eq!(sureness(Some(&BTreeMap::new())), None);

        let mut map = BTreeMap::new();
        map.insert("correctness".into(), gate.clone());
        assert_eq!(sureness(Some(&map)), Some(0.7));

        map.insert("omission".into(), sure_gate);
        assert_eq!(sureness(Some(&map)), Some(0.7));

        map.insert("route".into(), choice.clone());
        assert_eq!(sureness(Some(&map)), Some(0.7));

        let mut choice_only = BTreeMap::new();
        choice_only.insert("route".into(), choice);
        assert_eq!(sureness(Some(&choice_only)), Some(0.9));
    }

    #[test]
    fn an_inconclusive_verdict_speaks_with_the_margin_it_had() {
        assert_eq!(scored(State::Unsure, Some(0.74)), "S1 74% sure");
        assert_eq!(scored(State::Unsure, None), "S1 unsure");
        assert_eq!(scored(State::Flagged, Some(0.74)), "S1 flagged answer");
        assert_eq!(scored(State::Observing, None), "S1 observing");
    }

    #[test]
    fn the_read_digest_names_the_state_each_subject_saw_one_line_per_subject() {
        assert_eq!(read_digest(None), None);
        assert_eq!(read_digest(Some(&json!("not a record"))), None);
        assert_eq!(read_digest(Some(&json!({}))), None);

        let sample = json!({
            "work_claims": {
                "files": ["src/a.ts", "src/b.ts"],
                "todos": { "pending": 2, "in_progress": 1, "completed": 3 }
            },
            "completeness": {
                "todos": { "pending": 2, "in_progress": 1, "completed": 3 },
                "goal": "active"
            }
        });
        assert_eq!(
            read_digest(Some(&sample)).as_deref(),
            Some("work_claims: 2 files, 2 pending, 1 in_progress, 3 completed · completeness: 2 pending, 1 in_progress, 3 completed, goal active")
        );

        let str_sample = json!({ "workspace": "2 files changed · goal active" });
        assert_eq!(
            read_digest(Some(&str_sample)).as_deref(),
            Some("workspace: 2 files changed · goal active")
        );

        let empty_subject = json!({ "writing": {} });
        assert_eq!(read_digest(Some(&empty_subject)), None);
    }
}
