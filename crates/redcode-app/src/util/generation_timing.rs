//! 1:1 port of `packages/util/src/generation-timing.ts`.

use crate::runtime::i18n::numbers::format_max_fraction;

/// A rate over a shorter window than this is mostly noise.
pub const MIN_WINDOW_MS: f64 = 300.0;
/// A rate over fewer tokens than this is mostly noise.
pub const MIN_TOKENS: f64 = 20.0;
/// Characters per token when judging whether reasoning streamed; English prose averages about 4.
pub const CHARS_PER_TOKEN: f64 = 4.0;
/// Streamed reasoning below this share of the reported reasoning was a summary, not the reasoning.
pub const MIN_REASONING_SHARE: f64 = 0.5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessageTime {
    pub created: f64,
    pub first: Option<f64>,
    pub streamed: Option<f64>,
    pub completed: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MessageTokens {
    pub output: f64,
    pub reasoning: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentPart {
    pub r#type: String,
    pub text: Option<String>,
    pub completed: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub time: MessageTime,
    pub tokens: Option<MessageTokens>,
    pub content: Vec<ContentPart>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Request dispatch to the first streamed block.
    pub latency: f64,
    /// Tokens per second over the generation window, when there is a real rate to show.
    pub speed: Option<f64>,
    /// The provider reported reasoning that did not stream, so the rate covers the visible output alone.
    pub hidden: bool,
    /// The step is over: the values describe the past.
    pub done: bool,
}

/// The step's timing, or nothing when no output arrived.
pub fn step(message: &Message) -> Option<Step> {
    let first = message.time.first?;
    let hidden = reasoning_hidden(message);
    Some(Step {
        latency: (first - message.time.created).max(0.0),
        speed: compute_speed(message, hidden),
        hidden,
        done: message.time.completed.is_some(),
    })
}

/// True when the provider counted reasoning that did not stream (or streamed only a summary).
pub fn reasoning_hidden(message: &Message) -> bool {
    let reasoning = message.tokens.map_or(0.0, |t| t.reasoning);
    if reasoning <= 0.0 {
        return false;
    }
    let streamed: usize = message
        .content
        .iter()
        .filter(|part| part.r#type == "reasoning")
        .map(|part| part.text.as_deref().map_or(0, |t| t.encode_utf16().count()))
        .sum();
    (streamed as f64) < reasoning * CHARS_PER_TOKEN * MIN_REASONING_SHARE
}

fn compute_speed(message: &Message, hidden: bool) -> Option<f64> {
    let first = message.time.first?;
    let end = message.time.streamed?;
    let toks = message.tokens?;
    let tokens = if hidden {
        toks.output
    } else {
        toks.output + toks.reasoning
    };
    let start = if hidden {
        let mut max_start = first;
        for part in &message.content {
            if part.r#type == "reasoning"
                && let Some(c) = part.completed
                && c > max_start
            {
                max_start = c;
            }
        }
        end.min(max_start)
    } else {
        first
    };
    let window = end - start;
    if tokens < MIN_TOKENS || window < MIN_WINDOW_MS {
        return None;
    }
    Some(tokens / (window / 1000.0))
}

pub fn format_latency(ms: f64, _locale: Option<&str>) -> String {
    if ms < 1000.0 {
        format!("{}ms", format_max_fraction(ms, 0))
    } else {
        let digits = if ms < 10_000.0 { 1 } else { 0 };
        format!("{}s", format_max_fraction(ms / 1000.0, digits))
    }
}

pub fn format_rate(tokens_per_second: f64, _locale: Option<&str>) -> String {
    let digits = if tokens_per_second < 10.0 { 1 } else { 0 };
    format!("{} tk/s", format_max_fraction(tokens_per_second, digits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(output: f64, reasoning: f64) -> Option<MessageTokens> {
        Some(MessageTokens { output, reasoning })
    }

    #[test]
    fn measures_latency_from_dispatch_and_speed_over_the_streamed_window() {
        let s = step(&Message {
            time: MessageTime {
                created: 1_000.0,
                first: Some(1_800.0),
                streamed: Some(3_800.0),
                completed: Some(5_000.0),
            },
            tokens: tokens(200.0, 0.0),
            content: vec![ContentPart {
                r#type: "text".into(),
                text: Some("answer".into()),
                completed: None,
            }],
        });
        assert_eq!(
            s,
            Some(Step {
                latency: 800.0,
                speed: Some(100.0),
                hidden: false,
                done: true,
            })
        );
    }

    #[test]
    fn keeps_tool_runs_after_the_stream_out_of_the_rate() {
        let s = step(&Message {
            time: MessageTime {
                created: 0.0,
                first: Some(500.0),
                streamed: Some(1_000.0),
                completed: Some(60_000.0),
            },
            tokens: tokens(100.0, 0.0),
            content: vec![ContentPart {
                r#type: "text".into(),
                text: Some("x".into()),
                completed: None,
            }],
        });
        assert_eq!(s.and_then(|v| v.speed), Some(200.0));
    }

    #[test]
    fn rates_the_visible_output_alone_when_reasoning_did_not_stream() {
        let s = step(&Message {
            time: MessageTime {
                created: 0.0,
                first: Some(5_000.0),
                streamed: Some(5_500.0),
                completed: Some(5_600.0),
            },
            tokens: tokens(80.0, 1_200.0),
            content: vec![
                ContentPart {
                    r#type: "reasoning".into(),
                    text: Some("Checked the config.".into()),
                    completed: Some(5_100.0),
                },
                ContentPart {
                    r#type: "text".into(),
                    text: Some("Done.".into()),
                    completed: None,
                },
            ],
        })
        .unwrap();
        assert!(s.hidden);
        assert_eq!(s.speed, Some(200.0));
    }

    #[test]
    fn counts_reasoning_that_streamed_as_generation() {
        assert!(!reasoning_hidden(&Message {
            time: MessageTime {
                created: 0.0,
                ..Default::default()
            },
            tokens: tokens(10.0, 10.0),
            content: vec![ContentPart {
                r#type: "reasoning".into(),
                text: Some("x".repeat(40)),
                completed: None,
            }],
        }));
    }

    #[test]
    fn shows_no_rate_for_too_few_tokens_too_short_a_window_or_missing_usage() {
        let base = MessageTime {
            created: 0.0,
            first: Some(100.0),
            streamed: Some(2_100.0),
            completed: None,
        };
        assert_eq!(
            step(&Message {
                time: base.clone(),
                tokens: tokens(5.0, 0.0),
                content: vec![],
            })
            .and_then(|v| v.speed),
            None
        );
        assert_eq!(
            step(&Message {
                time: MessageTime {
                    streamed: Some(200.0),
                    ..base.clone()
                },
                tokens: tokens(500.0, 0.0),
                content: vec![],
            })
            .and_then(|v| v.speed),
            None
        );
        assert_eq!(
            step(&Message {
                time: base,
                tokens: None,
                content: vec![],
            }),
            Some(Step {
                latency: 100.0,
                speed: None,
                hidden: false,
                done: false,
            })
        );
    }

    #[test]
    fn measures_nothing_before_the_first_block_arrives() {
        assert_eq!(
            step(&Message {
                time: MessageTime {
                    created: 0.0,
                    ..Default::default()
                },
                tokens: None,
                content: vec![],
            }),
            None
        );
    }

    #[test]
    fn formats_latency_and_rate_compactly() {
        assert_eq!(format_latency(850.0, Some("en-US")), "850ms");
        assert_eq!(format_latency(1_234.0, Some("en-US")), "1.2s");
        assert_eq!(format_latency(12_345.0, Some("en-US")), "12s");
        assert_eq!(format_rate(84.4, Some("en-US")), "84 tk/s");
        assert_eq!(format_rate(7.25, Some("en-US")), "7.3 tk/s");
    }
}
