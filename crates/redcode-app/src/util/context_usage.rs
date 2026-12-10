//! 1:1 port of `packages/util/src/context-usage.ts`.
//!
//! How full a session's context window is, read from its projected messages the same way in every
//! surface. The reading is the last assistant step that reported usage after the latest completed
//! compaction and before the revert boundary: a compaction starts a new window, and reverted steps
//! are no longer in it.

use serde::{Deserialize, Serialize};

/// Token cache usage inside a [`Tokens`] report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CacheTokens {
    pub read: f64,
    pub write: f64,
}

/// Token usage one assistant step reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub input: f64,
    pub output: f64,
    pub reasoning: f64,
    pub cache: CacheTokens,
}

/// The model a step ran on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub id: String,
}

/// The fields of a session message the reading uses.
pub trait Message {
    fn id(&self) -> &str;
    fn message_type(&self) -> &str;
    /// A compaction's state; only a completed compaction starts a new window.
    fn status(&self) -> Option<&str> {
        None
    }
    fn tokens(&self) -> Option<&Tokens> {
        None
    }
    fn model(&self) -> Option<&ModelRef> {
        None
    }
}

/// An assistant step that reported usage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured<'a, M> {
    pub message: &'a M,
    pub tokens: &'a Tokens,
    pub model: Option<&'a ModelRef>,
}

/// Context window usage reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage<M = ()> {
    /// The step the reading comes from.
    pub message: M,
    /// Every token of that step: input, output, reasoning and both cache counts.
    pub tokens: f64,
    /// The context window the percentage is of, when the model's window is known.
    pub limit: Option<f64>,
    /// `tokens` as a rounded percentage of `limit`; over 100 when the step overflowed the believed window.
    pub percent: Option<i64>,
}

/// The last assistant step with usage inside the current window, or nothing when no step reported
/// usage since the latest completed compaction. `boundary` is the revert boundary's message id:
/// the reading stops before it, and a boundary that is not in the list gives no reading.
pub fn last_measured<'a, M: Message>(
    messages: &'a [M],
    boundary: Option<&str>,
) -> Option<Measured<'a, M>> {
    let end = match boundary {
        Some(b) if !b.is_empty() => messages.iter().position(|m| m.id() == b)?,
        _ => messages.len(),
    };
    let compaction_index = messages[..end]
        .iter()
        .rposition(|m| m.message_type() == "compaction" && m.status() == Some("completed"));
    let start = compaction_index.map_or(0, |idx| idx + 1);
    messages[start..end].iter().rev().find_map(|m| {
        if m.message_type() != "assistant" {
            return None;
        }
        let tokens = m.tokens()?;
        Some(Measured {
            message: m,
            tokens,
            model: m.model(),
        })
    })
}

/// The current window's usage. `limit` looks up the context window of the step's model; zero or
/// nothing means the window is unknown, which leaves `limit` and `percent` out. A step that
/// reported no tokens gives no reading.
pub fn read<'a, M: Message>(
    messages: &'a [M],
    mut limit: impl FnMut(&ModelRef) -> Option<f64>,
    boundary: Option<&str>,
) -> Option<Usage<Measured<'a, M>>> {
    let measured = last_measured(messages, boundary)?;
    let tokens = measured.tokens.input
        + measured.tokens.output
        + measured.tokens.reasoning
        + measured.tokens.cache.read
        + measured.tokens.cache.write;
    if tokens <= 0.0 {
        return None;
    }
    let window = measured
        .model
        .and_then(&mut limit)
        .filter(|&w| w != 0.0 && !w.is_nan());
    let percent = window.map(|w| ((tokens / w) * 100.0 + 0.5).floor() as i64);
    Some(Usage {
        message: measured,
        tokens,
        limit: window,
        percent,
    })
}

/// The reading is over the window the model is believed to have.
pub fn over<M>(usage: &Usage<M>) -> bool {
    usage.percent.is_some_and(|percent| percent > 100)
}

/// `14.1K / 200K (7%)` once the window is known, `14.1K` until then. `number` formats a token
/// count, so each surface keeps its own number style and locale.
pub fn format<M>(usage: &Usage<M>, number: impl Fn(f64) -> String) -> String {
    let value = match usage.limit {
        None => number(usage.tokens),
        Some(limit) => format!("{} / {}", number(usage.tokens), number(limit)),
    };
    match usage.percent {
        None => value,
        Some(percent) => format!("{value} ({percent}%)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    enum TestMessage {
        Assistant {
            id: String,
            model: ModelRef,
            tokens: Option<Tokens>,
        },
        Compaction {
            id: String,
            status: String,
        },
        User {
            id: String,
        },
    }

    impl Message for TestMessage {
        fn id(&self) -> &str {
            match self {
                Self::Assistant { id, .. }
                | Self::Compaction { id, .. }
                | Self::User { id } => id,
            }
        }

        fn message_type(&self) -> &str {
            match self {
                Self::Assistant { .. } => "assistant",
                Self::Compaction { .. } => "compaction",
                Self::User { .. } => "user",
            }
        }

        fn status(&self) -> Option<&str> {
            match self {
                Self::Compaction { status, .. } => Some(status.as_str()),
                _ => None,
            }
        }

        fn tokens(&self) -> Option<&Tokens> {
            match self {
                Self::Assistant { tokens, .. } => tokens.as_ref(),
                _ => None,
            }
        }

        fn model(&self) -> Option<&ModelRef> {
            match self {
                Self::Assistant { model, .. } => Some(model),
                _ => None,
            }
        }
    }

    fn assistant(id: &str, input: f64) -> TestMessage {
        TestMessage::Assistant {
            id: id.into(),
            model: ModelRef {
                provider_id: "provider".into(),
                id: "model".into(),
            },
            tokens: Some(Tokens {
                input,
                output: 0.0,
                reasoning: 0.0,
                cache: CacheTokens {
                    read: 0.0,
                    write: 0.0,
                },
            }),
        }
    }

    fn window(context: f64) -> impl FnMut(&ModelRef) -> Option<f64> {
        move |model| {
            if model.provider_id == "provider" && model.id == "model" {
                Some(context)
            } else {
                None
            }
        }
    }

    fn en_us_integer(value: f64) -> String {
        let s = format!("{}", value as i64);
        let bytes = s.as_bytes();
        let mut out = String::new();
        for (i, &b) in bytes.iter().enumerate() {
            if i > 0 && (bytes.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(b as char);
        }
        out
    }

    #[test]
    fn tracks_usage_across_undo_and_redo_boundaries() {
        let messages = vec![assistant("msg_z", 10.0), assistant("msg_a", 30.0)];

        assert_eq!(last_measured(&messages, None).map(|m| m.tokens.input), Some(30.0));
        assert_eq!(
            last_measured(&messages, Some("msg_a")).map(|m| m.tokens.input),
            Some(10.0)
        );
        assert!(last_measured(&messages, Some("msg_missing")).is_none());
    }

    #[test]
    fn resets_usage_at_completed_compaction_until_the_next_assistant_reports_it() {
        let mut messages = vec![
            assistant("msg_before", 30.0),
            TestMessage::Compaction {
                id: "msg_running".into(),
                status: "running".into(),
            },
        ];

        assert_eq!(
            last_measured(&messages, None).map(|m| m.message.id()),
            Some("msg_before")
        );

        messages.push(TestMessage::Compaction {
            id: "msg_compaction".into(),
            status: "completed".into(),
        });
        assert!(last_measured(&messages, None).is_none());

        messages.push(TestMessage::User {
            id: "msg_user".into(),
        });
        messages.push(TestMessage::Assistant {
            id: "msg_unmeasured".into(),
            model: ModelRef {
                provider_id: "provider".into(),
                id: "model".into(),
            },
            tokens: None,
        });
        assert!(last_measured(&messages, None).is_none());

        messages.push(assistant("msg_after", 5.0));
        assert_eq!(last_measured(&messages, None).map(|m| m.tokens.input), Some(5.0));
    }

    #[test]
    fn reports_the_window_the_percentage_is_of() {
        let messages = vec![assistant("msg_a", 321_000.0)];

        let reading = read(&messages, window(115_200.0), None).expect("reading");
        assert_eq!(reading.tokens, 321_000.0);
        assert_eq!(reading.limit, Some(115_200.0));
        assert_eq!(reading.percent, Some(279));

        let zero_window = read(&messages, window(0.0), None).expect("zero window reading");
        assert_eq!(zero_window.tokens, 321_000.0);
        assert_eq!(zero_window.limit, None);
        assert_eq!(zero_window.percent, None);

        let unknown = read(&messages, |_| None, None).expect("unknown window");
        assert_eq!(unknown.tokens, 321_000.0);
        assert_eq!(unknown.percent, None);

        assert!(read(&[assistant("msg_empty", 0.0)], window(1_000.0), None).is_none());
    }

    #[test]
    fn is_over_only_past_the_window() {
        assert!(over(&Usage {
            message: (),
            tokens: 0.0,
            limit: None,
            percent: Some(101),
        }));
        assert!(!over(&Usage {
            message: (),
            tokens: 0.0,
            limit: None,
            percent: Some(100),
        }));
        assert!(!over(&Usage {
            message: (),
            tokens: 0.0,
            limit: None,
            percent: None,
        }));
    }

    #[test]
    fn formats_the_usage_against_its_window_with_the_surfaces_number_style() {
        assert_eq!(
            format(
                &Usage {
                    message: (),
                    tokens: 321_000.0,
                    limit: Some(115_200.0),
                    percent: Some(279),
                },
                en_us_integer,
            ),
            "321,000 / 115,200 (279%)"
        );
        assert_eq!(
            format(
                &Usage {
                    message: (),
                    tokens: 14_100.0,
                    limit: None,
                    percent: Some(1),
                },
                en_us_integer,
            ),
            "14,100 (1%)"
        );
        assert_eq!(
            format(
                &Usage {
                    message: (),
                    tokens: 14_100.0,
                    limit: None,
                    percent: None,
                },
                en_us_integer,
            ),
            "14,100"
        );
    }
}
