//! 1:1 port of `packages/app/src/session/usage-exceeded-dialogs.tsx`.
//!
//! Pure headless usage-exceeded and upsell dialog state machine and persistence schema (Rule 6).

use crate::runtime::persistence::storage::{Persist, PersistTarget};
use crate::schema::session_error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const GO_UPSELL_FREE_TIER_LAST_SEEN_AT: &str = "go_upsell_last_seen_at";
pub const GO_UPSELL_FREE_TIER_DONT_SHOW: &str = "go_upsell_dont_show";
pub const GO_UPSELL_ACCOUNT_RATE_LIMIT_LAST_SEEN_AT: &str =
    "go_upsell_account_rate_limit_last_seen_at";
pub const GO_UPSELL_ACCOUNT_RATE_LIMIT_DONT_SHOW: &str = "go_upsell_account_rate_limit_dont_show";
pub const GO_UPSELL_WINDOW_MS: f64 = 86_400_000.0; // 24 hrs
pub const GO_UPSELL_PROVIDERS: [&str; 2] = ["opencode", "opencode-go"];
pub const CHATGPT_USAGE_LIMIT_WINDOW_MS: f64 = 86_400_000.0; // 24 hrs

pub const CHATGPT_USAGE_LIMIT_MESSAGE: &str = "ChatGPT usage limit reached. Try again after your allowance resets; check ChatGPT Settings → Usage for details.";

pub fn is_chatgpt_usage_limit(error: &session_error::Error) -> bool {
    error.message == CHATGPT_USAGE_LIMIT_MESSAGE
}

pub fn go_upsell_persist_target() -> PersistTarget {
    Persist::global("go-upsell")
}

pub fn chatgpt_usage_limit_persist_target() -> PersistTarget {
    Persist::global("chatgpt-usage-limit")
}

fn decode_nullable_finite(value: Option<&Value>, initial: Option<f64>) -> Option<f64> {
    match value {
        None => initial,
        Some(Value::Null) => None,
        Some(v) => match v.as_f64().filter(|n| n.is_finite()) {
            Some(n) => Some(n),
            None => initial,
        },
    }
}

/// Sanitizes an in-memory nullable numeric timestamp against finite constraints (`Schema.NullOr(Schema.Finite)`).
pub fn recover_nullable_finite(value: Option<f64>, initial: Option<f64>) -> Option<f64> {
    match value {
        None => None,
        Some(n) if n.is_finite() => Some(n),
        Some(_) => initial,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GoUpsellState {
    pub go_upsell_last_seen_at: Option<f64>,
    pub go_upsell_dont_show: Option<f64>,
    pub go_upsell_account_rate_limit_last_seen_at: Option<f64>,
    pub go_upsell_account_rate_limit_dont_show: Option<f64>,
}

impl GoUpsellState {
    pub fn decode_with_initial(raw: &Value, initial: &Self) -> Self {
        let obj = raw.as_object();
        Self {
            go_upsell_last_seen_at: decode_nullable_finite(
                obj.and_then(|m| m.get(GO_UPSELL_FREE_TIER_LAST_SEEN_AT)),
                initial.go_upsell_last_seen_at,
            ),
            go_upsell_dont_show: decode_nullable_finite(
                obj.and_then(|m| m.get(GO_UPSELL_FREE_TIER_DONT_SHOW)),
                initial.go_upsell_dont_show,
            ),
            go_upsell_account_rate_limit_last_seen_at: decode_nullable_finite(
                obj.and_then(|m| m.get(GO_UPSELL_ACCOUNT_RATE_LIMIT_LAST_SEEN_AT)),
                initial.go_upsell_account_rate_limit_last_seen_at,
            ),
            go_upsell_account_rate_limit_dont_show: decode_nullable_finite(
                obj.and_then(|m| m.get(GO_UPSELL_ACCOUNT_RATE_LIMIT_DONT_SHOW)),
                initial.go_upsell_account_rate_limit_dont_show,
            ),
        }
    }

    pub fn decode(raw: &Value) -> Self {
        Self::decode_with_initial(raw, &Self::default())
    }

    pub fn last_seen_at(&self, kind: GoUpsellKind) -> Option<f64> {
        match kind {
            GoUpsellKind::FreeTierLimit => self.go_upsell_last_seen_at,
            GoUpsellKind::AccountRateLimit => self.go_upsell_account_rate_limit_last_seen_at,
        }
    }

    pub fn set_last_seen_at(&mut self, kind: GoUpsellKind, timestamp: Option<f64>) {
        match kind {
            GoUpsellKind::FreeTierLimit => self.go_upsell_last_seen_at = timestamp,
            GoUpsellKind::AccountRateLimit => {
                self.go_upsell_account_rate_limit_last_seen_at = timestamp
            }
        }
    }

    pub fn dont_show(&self, kind: GoUpsellKind) -> Option<f64> {
        match kind {
            GoUpsellKind::FreeTierLimit => self.go_upsell_dont_show,
            GoUpsellKind::AccountRateLimit => self.go_upsell_account_rate_limit_dont_show,
        }
    }

    pub fn set_dont_show(&mut self, kind: GoUpsellKind, timestamp: Option<f64>) {
        match kind {
            GoUpsellKind::FreeTierLimit => self.go_upsell_dont_show = timestamp,
            GoUpsellKind::AccountRateLimit => {
                self.go_upsell_account_rate_limit_dont_show = timestamp
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatGptUsageLimitState {
    pub last_seen_at: Option<f64>,
}

impl ChatGptUsageLimitState {
    pub fn decode_with_initial(raw: &Value, initial: &Self) -> Self {
        let obj = raw.as_object();
        Self {
            last_seen_at: decode_nullable_finite(
                obj.and_then(|m| m.get("lastSeenAt")),
                initial.last_seen_at,
            ),
        }
    }

    pub fn decode(raw: &Value) -> Self {
        Self::decode_with_initial(raw, &Self::default())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRetryAction {
    pub provider: String,
    pub reason: String,
    pub title: String,
    pub message: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Busy,
    Retry {
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<SessionRetryAction>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoUpsellKind {
    FreeTierLimit,
    AccountRateLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoUpsellKeys {
    pub kind: GoUpsellKind,
    pub last_seen_at: &'static str,
    pub dont_show: &'static str,
}

pub fn go_upsell_keys(status: &SessionStatus) -> Option<GoUpsellKeys> {
    let SessionStatus::Retry {
        action: Some(action),
    } = status
    else {
        return None;
    };

    if !GO_UPSELL_PROVIDERS.contains(&action.provider.as_str()) {
        return None;
    }

    match action.reason.as_str() {
        "free_tier_limit" => Some(GoUpsellKeys {
            kind: GoUpsellKind::FreeTierLimit,
            last_seen_at: GO_UPSELL_FREE_TIER_LAST_SEEN_AT,
            dont_show: GO_UPSELL_FREE_TIER_DONT_SHOW,
        }),
        "account_rate_limit" => Some(GoUpsellKeys {
            kind: GoUpsellKind::AccountRateLimit,
            last_seen_at: GO_UPSELL_ACCOUNT_RATE_LIMIT_LAST_SEEN_AT,
            dont_show: GO_UPSELL_ACCOUNT_RATE_LIMIT_DONT_SHOW,
        }),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsageExceededDialogRequest {
    ChatGptUsageLimit,
    GoUpsell {
        kind: GoUpsellKind,
        title: String,
        description: String,
        action_label: String,
        link: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsageExceededFollowUp {
    OpenProviderConnect { provider_id: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct UsageExceededEventContext<'a> {
    pub active_session_id: Option<&'a str>,
    pub dialog_active: bool,
    pub now_ms: f64,
}

/// Headless controller mirroring `useUsageExceededDialogs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageExceededDialogsController {
    pub go_upsell_state: GoUpsellState,
    pub chatgpt_usage_limit: ChatGptUsageLimitState,
}

impl UsageExceededDialogsController {
    pub fn new(
        go_upsell_state: GoUpsellState,
        chatgpt_usage_limit: ChatGptUsageLimitState,
    ) -> Self {
        Self {
            go_upsell_state,
            chatgpt_usage_limit,
        }
    }

    pub fn on_step_failed(
        &mut self,
        session_id: &str,
        error: &session_error::Error,
        ctx: &UsageExceededEventContext<'_>,
    ) -> Option<UsageExceededDialogRequest> {
        if ctx.active_session_id != Some(session_id) {
            return None;
        }
        if !is_chatgpt_usage_limit(error) || ctx.dialog_active {
            return None;
        }
        if let Some(seen) = self.chatgpt_usage_limit.last_seen_at
            && seen != 0.0
            && ctx.now_ms - seen < CHATGPT_USAGE_LIMIT_WINDOW_MS
        {
            return None;
        }

        self.chatgpt_usage_limit.last_seen_at = Some(ctx.now_ms);
        Some(UsageExceededDialogRequest::ChatGptUsageLimit)
    }

    pub fn on_session_status(
        &self,
        session_id: &str,
        status: &SessionStatus,
        ctx: &UsageExceededEventContext<'_>,
        t_dynamic: impl Fn(&str, &str) -> String,
    ) -> Option<UsageExceededDialogRequest> {
        if ctx.active_session_id != Some(session_id) || ctx.dialog_active {
            return None;
        }
        let SessionStatus::Retry {
            action: Some(action),
        } = status
        else {
            return None;
        };
        let keys = go_upsell_keys(status)?;

        if let Some(seen) = self.go_upsell_state.last_seen_at(keys.kind)
            && seen != 0.0
            && ctx.now_ms - seen < GO_UPSELL_WINDOW_MS
        {
            return None;
        }
        if self
            .go_upsell_state
            .dont_show(keys.kind)
            .is_some_and(|v| v != 0.0)
        {
            return None;
        }

        match keys.kind {
            GoUpsellKind::FreeTierLimit => Some(UsageExceededDialogRequest::GoUpsell {
                kind: GoUpsellKind::FreeTierLimit,
                title: t_dynamic("dialog.usageExceeded.freeTier.title", &action.title),
                description: t_dynamic(
                    "dialog.usageExceeded.freeTier.description",
                    &action.message,
                ),
                action_label: t_dynamic(
                    "dialog.usageExceeded.freeTier.actionLabel",
                    &action.label,
                ),
                link: action.link.clone(),
            }),
            GoUpsellKind::AccountRateLimit => Some(UsageExceededDialogRequest::GoUpsell {
                kind: GoUpsellKind::AccountRateLimit,
                title: t_dynamic(
                    "dialog.usageExceeded.accountRateLimit.title",
                    &action.title,
                ),
                description: t_dynamic(
                    "dialog.usageExceeded.accountRateLimit.description",
                    &action.message,
                ),
                action_label: t_dynamic(
                    "dialog.usageExceeded.accountRateLimit.actionLabel",
                    &action.label,
                ),
                link: action.link.clone(),
            }),
        }
    }

    pub fn on_go_upsell_closed(
        &mut self,
        kind: GoUpsellKind,
        dont_show_again: bool,
        now_ms: f64,
    ) -> Option<UsageExceededFollowUp> {
        self.go_upsell_state.set_last_seen_at(kind, Some(now_ms));
        if dont_show_again {
            self.go_upsell_state.set_dont_show(kind, Some(now_ms));
            return None;
        }
        if kind == GoUpsellKind::FreeTierLimit {
            return Some(UsageExceededFollowUp::OpenProviderConnect {
                provider_id: "opencode-go".to_string(),
            });
        }
        None
    }
}

pub fn use_usage_exceeded_dialogs(
    go_upsell_state: GoUpsellState,
    chatgpt_usage_limit: ChatGptUsageLimitState,
) -> UsageExceededDialogsController {
    UsageExceededDialogsController::new(go_upsell_state, chatgpt_usage_limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_error(kind: &str, message: &str, status: Option<u16>) -> session_error::Error {
        session_error::Error {
            r#type: kind.to_string(),
            message: message.to_string(),
            status,
            response: None,
            provider: None,
            model: None,
            url: None,
        }
    }

    #[test]
    fn defaults_unseen_prompts() {
        assert_eq!(
            GoUpsellState::decode(&json!({})),
            GoUpsellState {
                go_upsell_last_seen_at: None,
                go_upsell_dont_show: None,
                go_upsell_account_rate_limit_last_seen_at: None,
                go_upsell_account_rate_limit_dont_show: None,
            }
        );
    }

    #[test]
    fn preserves_timestamps_while_recovering_malformed_siblings() {
        let mut decoded = GoUpsellState::decode(&json!({
            "go_upsell_last_seen_at": 123,
            "go_upsell_dont_show": "true",
            "go_upsell_account_rate_limit_last_seen_at": "Infinity",
            "go_upsell_account_rate_limit_dont_show": 456,
        }));
        // Also verify direct non-finite f64 recovery matching JS `Infinity`.
        decoded.go_upsell_account_rate_limit_last_seen_at =
            recover_nullable_finite(Some(f64::INFINITY), None);

        assert_eq!(
            decoded,
            GoUpsellState {
                go_upsell_last_seen_at: Some(123.0),
                go_upsell_dont_show: None,
                go_upsell_account_rate_limit_last_seen_at: None,
                go_upsell_account_rate_limit_dont_show: Some(456.0),
            }
        );
    }

    #[test]
    fn matches_chatgpt_usage_limit_errors() {
        let message = CHATGPT_USAGE_LIMIT_MESSAGE;
        let cases = [
            (make_error("provider.rate-limit", message, Some(429)), true),
            (make_error("provider.unknown", message, None), true),
            (
                make_error("provider.rate-limit", "Rate limit exceeded", Some(429)),
                false,
            ),
            (
                make_error("provider.rate-limit", "ChatGPT usage limit reached", None),
                false,
            ),
        ];

        for (failure, expected) in cases {
            assert_eq!(is_chatgpt_usage_limit(&failure), expected);
        }
    }

    #[test]
    fn coordinates_upsell_cooldowns_and_provider_connect_followup() {
        let mut controller =
            use_usage_exceeded_dialogs(GoUpsellState::default(), ChatGptUsageLimitState::default());

        let status = SessionStatus::Retry {
            action: Some(SessionRetryAction {
                provider: "opencode".to_string(),
                reason: "free_tier_limit".to_string(),
                title: "Free tier limit reached".to_string(),
                message: "Upgrade to continue".to_string(),
                label: "Upgrade".to_string(),
                link: Some("https://opencode.ai/go".to_string()),
            }),
        };

        let ctx = UsageExceededEventContext {
            active_session_id: Some("ses_1"),
            dialog_active: false,
            now_ms: 100_000.0,
        };
        let req = controller
            .on_session_status("ses_1", &status, &ctx, |_k, v| v.to_string())
            .expect("should prompt free tier upsell");
        assert_eq!(
            req,
            UsageExceededDialogRequest::GoUpsell {
                kind: GoUpsellKind::FreeTierLimit,
                title: "Free tier limit reached".to_string(),
                description: "Upgrade to continue".to_string(),
                action_label: "Upgrade".to_string(),
                link: Some("https://opencode.ai/go".to_string()),
            }
        );

        let followup =
            controller.on_go_upsell_closed(GoUpsellKind::FreeTierLimit, false, 100_000.0);
        assert_eq!(
            followup,
            Some(UsageExceededFollowUp::OpenProviderConnect {
                provider_id: "opencode-go".to_string(),
            })
        );

        // Suppressed within the 24h window.
        let within_window = UsageExceededEventContext {
            active_session_id: Some("ses_1"),
            dialog_active: false,
            now_ms: 100_000.0 + GO_UPSELL_WINDOW_MS - 1.0,
        };
        assert_eq!(
            controller.on_session_status("ses_1", &status, &within_window, |_k, v| v.to_string()),
            None
        );

        // Allowed again after 24h, then permanently silenced by dont_show_again.
        let after_window = UsageExceededEventContext {
            active_session_id: Some("ses_1"),
            dialog_active: false,
            now_ms: 100_000.0 + GO_UPSELL_WINDOW_MS,
        };
        assert!(
            controller
                .on_session_status("ses_1", &status, &after_window, |_k, v| v.to_string())
                .is_some()
        );
        assert_eq!(
            controller.on_go_upsell_closed(GoUpsellKind::FreeTierLimit, true, after_window.now_ms),
            None
        );
        let far_later = UsageExceededEventContext {
            active_session_id: Some("ses_1"),
            dialog_active: false,
            now_ms: after_window.now_ms + GO_UPSELL_WINDOW_MS * 10.0,
        };
        assert_eq!(
            controller.on_session_status("ses_1", &status, &far_later, |_k, v| v.to_string()),
            None
        );
    }
}
