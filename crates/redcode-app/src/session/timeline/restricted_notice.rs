//! 1:1 port of `packages/app/src/session/timeline/restricted-notice.tsx`.
//!
//! Headless restricted-message notice model, `redcode.vault` `withhold` RPC builder/action,
//! and one-time System One flag announcer (Rule 6: no DOM/JSX; Rule 8: English-only).

use crate::runtime::i18n::language::LanguageContext;
use crate::schema::session_message::User as SessionMessageUser;
use crate::schema::vault::{self, Moved, Restricted, RestrictedState};
use crate::shell::notifications::toast::{
    AppToastOptions, ToastAction, ToastActionCallback, ToastVariant, show_toast,
};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Duration (ms) for one-time sensitive-message toast announcements (`duration: 12_000`).
pub const RESTRICTED_ANNOUNCEMENT_DURATION_MS: u64 = 12_000;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type MetadataAccessor = Arc<dyn Fn() -> Option<Map<String, Value>> + Send + Sync>;
pub type ToastDispatcher = Arc<dyn Fn(AppToastOptions) + Send + Sync>;

/// Decodes `metadata.restricted` into [`vault::Restricted`], matching `restrictedMessages`.
pub fn restricted_messages(metadata: Option<&Map<String, Value>>) -> Restricted {
    let Some(raw) = metadata.and_then(|meta| meta.get("restricted")) else {
        return Restricted::new();
    };
    serde_json::from_value::<Restricted>(raw.clone()).unwrap_or_default()
}

/// Decodes `message.metadata.vault` into [`vault::Moved`], matching `decodeMoved`.
pub fn moved_vault_entries(metadata: Option<&Map<String, Value>>) -> Moved {
    let Some(raw) = metadata.and_then(|meta| meta.get("vault")) else {
        return Moved::new();
    };
    serde_json::from_value::<Moved>(raw.clone()).unwrap_or_default()
}

/// Payload for `redcode.vault` `withhold` RPC input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultWithholdInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
}

/// Location header payload for `redcode.vault` `withhold` RPC calls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultWithholdLocation {
    pub directory: String,
}

/// Full RPC request passed to `server.api.rpc.call(...)` when withholding a restricted message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultWithholdRpcRequest {
    #[serde(rename = "rpcID")]
    pub rpc_id: String,
    pub method: String,
    pub input: VaultWithholdInput,
    pub location: VaultWithholdLocation,
}

/// Server RPC surface required by [`RestrictedNotice`].
pub trait VaultRpcClient: Send + Sync {
    fn call(&self, request: VaultWithholdRpcRequest) -> BoxFuture<Result<(), String>>;
}

/// Headless rendered view state for the dim lines under a user message (`RestrictedNotice`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestrictedNoticeView {
    pub moved_notice: Option<String>,
    pub sensitive_notice: Option<String>,
    pub remove_label: Option<String>,
    pub withheld_notice: Option<String>,
}

/// Props for [`RestrictedNotice`].
pub struct RestrictedNoticeProps {
    pub message: SessionMessageUser,
    pub session_id: String,
    pub directory: String,
    pub metadata: MetadataAccessor,
    pub language: LanguageContext,
    pub rpc: Arc<dyn VaultRpcClient>,
    pub on_toast: Option<ToastDispatcher>,
}

/// Headless controller for the dim lines under a user message: what the vault replaced,
/// and whether System One marked the message as restricted, with the user's own action
/// to remove it from context (`RestrictedNotice`).
#[derive(Clone)]
pub struct RestrictedNotice {
    message: SessionMessageUser,
    session_id: String,
    directory: String,
    metadata: MetadataAccessor,
    language: LanguageContext,
    rpc: Arc<dyn VaultRpcClient>,
    on_toast: ToastDispatcher,
}

impl RestrictedNotice {
    pub fn new(props: RestrictedNoticeProps) -> Self {
        let on_toast = props.on_toast.unwrap_or_else(|| {
            Arc::new(|options| {
                let _ = show_toast(options);
            })
        });
        Self {
            message: props.message,
            session_id: props.session_id,
            directory: props.directory,
            metadata: props.metadata,
            language: props.language,
            rpc: props.rpc,
            on_toast,
        }
    }

    pub fn moved(&self) -> Moved {
        moved_vault_entries(self.message.metadata.as_ref())
    }

    pub fn state(&self) -> Option<RestrictedState> {
        let meta = (self.metadata)();
        restricted_messages(meta.as_ref())
            .get(self.message.id.as_str())
            .copied()
    }

    pub fn visible(&self) -> bool {
        !self.moved().is_empty() || self.state().is_some()
    }

    /// Computes the headless display lines for this message, or `None` when nothing should render.
    pub fn view(&self) -> Option<RestrictedNoticeView> {
        let moved = self.moved();
        let state = self.state();
        if moved.is_empty() && state.is_none() {
            return None;
        }

        let moved_notice = if moved.is_empty() {
            None
        } else {
            let references = moved
                .iter()
                .map(|item| vault::reference(&item.name))
                .collect::<Vec<_>>()
                .join(", ");
            let mut params = UiI18nParams::new();
            params.insert(
                "references".to_owned(),
                UiI18nParamValue::String(references),
            );
            Some(
                self.language
                    .plural("session.vault.moved", moved.len() as u64, Some(&params)),
            )
        };

        let (sensitive_notice, remove_label) = if state == Some(RestrictedState::Sensitive) {
            (
                Some(self.language.t("session.restricted.sensitive", None)),
                Some(self.language.t("session.restricted.remove", None)),
            )
        } else {
            (None, None)
        };

        let withheld_notice = if state == Some(RestrictedState::Withheld) {
            let mut params = UiI18nParams::new();
            params.insert(
                "placeholder".to_owned(),
                UiI18nParamValue::String(vault::WITHHELD.to_owned()),
            );
            Some(
                self.language
                    .t("session.restricted.withheld", Some(&params)),
            )
        } else {
            None
        };

        Some(RestrictedNoticeView {
            moved_notice,
            sensitive_notice,
            remove_label,
            withheld_notice,
        })
    }

    /// Builds the `redcode.vault` `withhold` RPC request payload for this message.
    pub fn withhold_request(&self) -> VaultWithholdRpcRequest {
        VaultWithholdRpcRequest {
            rpc_id: vault::definition().id,
            method: "withhold".to_owned(),
            input: VaultWithholdInput {
                session_id: self.session_id.clone(),
                message_id: self.message.id.as_str().to_owned(),
            },
            location: VaultWithholdLocation {
                directory: self.directory.clone(),
            },
        }
    }

    /// Calls `redcode.vault` `withhold`, emitting an error toast on failure.
    pub async fn withhold(&self) -> Result<(), String> {
        let request = self.withhold_request();
        match self.rpc.call(request).await {
            Ok(()) => Ok(()),
            Err(cause) => {
                (self.on_toast)(AppToastOptions {
                    variant: Some(ToastVariant::Error),
                    title: Some(self.language.t("common.requestFailed", None)),
                    description: (!cause.is_empty()).then_some(cause.clone()),
                    ..AppToastOptions::default()
                });
                Err(cause)
            }
        }
    }

    /// Emits the persistent confirmation toast asking whether to remove the sensitive message.
    /// When `on_remove` is `None`, clicking the primary action spawns [`Self::withhold`] if a
    /// Tokio runtime is active.
    pub fn confirm(&self, on_remove: Option<ToastActionCallback>) -> AppToastOptions {
        let mut params = UiI18nParams::new();
        params.insert(
            "placeholder".to_owned(),
            UiI18nParamValue::String(vault::WITHHELD.to_owned()),
        );

        let remove_cb = on_remove.unwrap_or_else(|| {
            let notice = self.clone();
            Arc::new(move || {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let notice = notice.clone();
                    handle.spawn(async move {
                        let _ = notice.withhold().await;
                    });
                }
            })
        });

        let options = AppToastOptions {
            title: Some(self.language.t("session.restricted.confirm.title", None)),
            description: Some(
                self.language
                    .t("session.restricted.confirm.description", Some(&params)),
            ),
            persistent: Some(true),
            actions: Some(vec![
                ToastAction::callback(
                    self.language.t("session.restricted.remove", None),
                    remove_cb,
                ),
                ToastAction::dismiss(self.language.t("common.cancel", None)),
            ]),
            ..AppToastOptions::default()
        };
        (self.on_toast)(options.clone());
        options
    }
}

/// Convenience constructor mirroring `RestrictedNotice(props)`.
pub fn restricted_notice(props: RestrictedNoticeProps) -> RestrictedNotice {
    RestrictedNotice::new(props)
}

/// Minimal session snapshot observed by [`RestrictedAnnouncer`].
#[derive(Clone, Debug, PartialEq)]
pub struct RestrictedSessionSnapshot {
    pub id: String,
    pub metadata: Option<Map<String, Value>>,
}

/// Announces a System One sensitive flag once when it lands while a Session is open.
/// Flags a Session already had when first seen are recorded without toasting.
pub struct RestrictedAnnouncer {
    language: LanguageContext,
    on_toast: ToastDispatcher,
    seen: HashMap<String, HashSet<String>>,
}

impl RestrictedAnnouncer {
    pub fn new(language: LanguageContext, on_toast: Option<ToastDispatcher>) -> Self {
        let on_toast = on_toast.unwrap_or_else(|| {
            Arc::new(|options| {
                let _ = show_toast(options);
            })
        });
        Self {
            language,
            on_toast,
            seen: HashMap::new(),
        }
    }

    /// Processes the latest session snapshot and emits a toast only if a new `"sensitive"`
    /// flag appeared on a session that was already seen earlier.
    pub fn observe(
        &mut self,
        session: Option<&RestrictedSessionSnapshot>,
    ) -> Option<AppToastOptions> {
        let current = session?;
        let flagged: Vec<String> = restricted_messages(current.metadata.as_ref())
            .into_iter()
            .filter_map(|(message_id, value)| {
                (value == RestrictedState::Sensitive).then_some(message_id)
            })
            .collect();

        let known = self.seen.get(&current.id).cloned();
        let mut next_seen = known.clone().unwrap_or_default();
        for id in &flagged {
            next_seen.insert(id.clone());
        }
        self.seen.insert(current.id.clone(), next_seen);

        let has_new_flag = known
            .as_ref()
            .is_some_and(|prev| flagged.iter().any(|id| !prev.contains(id)));

        if !has_new_flag {
            return None;
        }

        let toast = AppToastOptions {
            description: Some(self.language.t("session.restricted.sensitive", None)),
            duration: Some(RESTRICTED_ANNOUNCEMENT_DURATION_MS),
            ..AppToastOptions::default()
        };
        (self.on_toast)(toast.clone());
        Some(toast)
    }
}

/// Creates a [`RestrictedAnnouncer`] matching `announceRestricted`.
pub fn announce_restricted(
    language: LanguageContext,
    on_toast: Option<ToastDispatcher>,
) -> RestrictedAnnouncer {
    RestrictedAnnouncer::new(language, on_toast)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{self, CreatedTime};
    use crate::shell::notifications::toast::ToastActionOnClick;
    use serde_json::json;
    use std::sync::Mutex;

    fn make_user_message(id: &str, metadata: Option<Value>) -> SessionMessageUser {
        SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: metadata.and_then(|v| v.as_object().cloned()),
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: "secret payload".to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("session.vault.moved.one", "Moved secret to vault: {{references}}"),
            ("session.vault.moved.other", "Moved secrets to vault: {{references}}"),
            ("session.restricted.sensitive", "Flagged as restricted content."),
            ("session.restricted.remove", "Remove from context"),
            ("session.restricted.withheld", "Replaced with {{placeholder}}"),
            ("session.restricted.confirm.title", "Remove message from context?"),
            (
                "session.restricted.confirm.description",
                "Later requests will send {{placeholder}} instead.",
            ),
            ("common.cancel", "Cancel"),
        ]);
        lang
    }

    struct StubRpc {
        calls: Mutex<Vec<VaultWithholdRpcRequest>>,
        result: Mutex<Result<(), String>>,
    }

    impl StubRpc {
        fn ok() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                result: Mutex::new(Ok(())),
            }
        }

        fn err(msg: &str) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                result: Mutex::new(Err(msg.to_owned())),
            }
        }
    }

    impl VaultRpcClient for StubRpc {
        fn call(&self, request: VaultWithholdRpcRequest) -> BoxFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(request);
            let res = self.result.lock().unwrap().clone();
            Box::pin(async move { res })
        }
    }

    #[test]
    fn decodes_restricted_messages_and_ignores_invalid_shapes() {
        let valid = json!({
            "restricted": {
                "msg_1": "sensitive",
                "msg_2": "withheld"
            }
        })
        .as_object()
        .cloned()
        .unwrap();
        let decoded = restricted_messages(Some(&valid));
        assert_eq!(decoded.get("msg_1"), Some(&RestrictedState::Sensitive));
        assert_eq!(decoded.get("msg_2"), Some(&RestrictedState::Withheld));

        let invalid = json!({
            "restricted": {
                "msg_1": "unknown_state"
            }
        })
        .as_object()
        .cloned()
        .unwrap();
        assert!(restricted_messages(Some(&invalid)).is_empty());
        assert!(restricted_messages(None).is_empty());
    }

    #[test]
    fn builds_moved_sensitive_and_withheld_notice_views() {
        let lang = test_language();
        let rpc = Arc::new(StubRpc::ok());
        let session_meta = Arc::new(Mutex::new(None::<Map<String, Value>>));
        let meta_reader = Arc::clone(&session_meta);

        let message = make_user_message(
            "msg_1",
            Some(json!({
                "vault": [
                    { "name": "github-token", "kind": "token" },
                    { "name": "api-key", "kind": "secret" }
                ]
            })),
        );

        let notice = restricted_notice(RestrictedNoticeProps {
            message,
            session_id: "ses_1".to_owned(),
            directory: "/repo".to_owned(),
            metadata: Arc::new(move || meta_reader.lock().unwrap().clone()),
            language: lang,
            rpc,
            on_toast: Some(Arc::new(|_| {})),
        });

        assert!(notice.visible());
        let view = notice.view().unwrap();
        assert_eq!(
            view.moved_notice.as_deref(),
            Some("Moved secrets to vault: {vault:github-token}, {vault:api-key}")
        );
        assert!(view.sensitive_notice.is_none());
        assert!(view.remove_label.is_none());
        assert!(view.withheld_notice.is_none());

        *session_meta.lock().unwrap() = json!({
            "restricted": { "msg_1": "sensitive" }
        })
        .as_object()
        .cloned();
        let sensitive_view = notice.view().unwrap();
        assert_eq!(
            sensitive_view.sensitive_notice.as_deref(),
            Some("Flagged as restricted content.")
        );
        assert_eq!(
            sensitive_view.remove_label.as_deref(),
            Some("Remove from context")
        );
        assert!(sensitive_view.withheld_notice.is_none());

        *session_meta.lock().unwrap() = json!({
            "restricted": { "msg_1": "withheld" }
        })
        .as_object()
        .cloned();
        let withheld_view = notice.view().unwrap();
        assert!(withheld_view.sensitive_notice.is_none());
        assert_eq!(
            withheld_view.withheld_notice.as_deref(),
            Some("Replaced with [message withheld: restricted content]")
        );
    }

    #[tokio::test]
    async fn withhold_calls_vault_rpc_and_toasts_on_error_and_confirm_emits_persistent_prompt() {
        let lang = test_language();
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let rpc_ok = Arc::new(StubRpc::ok());

        let notice = restricted_notice(RestrictedNoticeProps {
            message: make_user_message("msg_9", None),
            session_id: "ses_9".to_owned(),
            directory: "/workspace".to_owned(),
            metadata: Arc::new(|| None),
            language: lang.clone(),
            rpc: Arc::clone(&rpc_ok) as Arc<dyn VaultRpcClient>,
            on_toast: Some(Arc::new(move |opts| {
                toasts_cb.lock().unwrap().push(opts);
            })),
        });

        assert!(!notice.visible());
        assert!(notice.view().is_none());

        let confirm_opts = notice.confirm(None);
        assert_eq!(confirm_opts.persistent, Some(true));
        assert_eq!(
            confirm_opts.title.as_deref(),
            Some("Remove message from context?")
        );
        assert_eq!(
            confirm_opts.description.as_deref(),
            Some("Later requests will send [message withheld: restricted content] instead.")
        );
        let actions = confirm_opts.actions.as_ref().unwrap();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].label, "Remove from context");
        assert!(matches!(actions[0].on_click, ToastActionOnClick::Callback(_)));
        assert_eq!(actions[1].label, "Cancel");
        assert!(matches!(actions[1].on_click, ToastActionOnClick::Dismiss));

        notice.withhold().await.unwrap();
        {
            let calls = rpc_ok.calls.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].rpc_id, "redcode.vault");
            assert_eq!(calls[0].method, "withhold");
            assert_eq!(calls[0].input.session_id, "ses_9");
            assert_eq!(calls[0].input.message_id, "msg_9");
            assert_eq!(calls[0].location.directory, "/workspace");
        }

        // Error path emits error toast with Request failed title + error description.
        let rpc_err = Arc::new(StubRpc::err("vault unavailable"));
        let err_toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let err_toasts_cb = Arc::clone(&err_toasts);
        let failing = restricted_notice(RestrictedNoticeProps {
            message: make_user_message("msg_9", None),
            session_id: "ses_9".to_owned(),
            directory: "/workspace".to_owned(),
            metadata: Arc::new(|| None),
            language: lang,
            rpc: rpc_err,
            on_toast: Some(Arc::new(move |opts| {
                err_toasts_cb.lock().unwrap().push(opts);
            })),
        });

        assert!(failing.withhold().await.is_err());
        let recorded = err_toasts.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].variant, Some(ToastVariant::Error));
        assert_eq!(recorded[0].title.as_deref(), Some("Request failed"));
        assert_eq!(recorded[0].description.as_deref(), Some("vault unavailable"));
    }

    #[test]
    fn announce_restricted_skips_initial_flags_and_toasts_only_new_sensitive_flags() {
        let lang = test_language();
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let mut announcer = announce_restricted(
            lang,
            Some(Arc::new(move |opts| {
                toasts_cb.lock().unwrap().push(opts);
            })),
        );

        assert!(announcer.observe(None).is_none());

        // First observation with an already-existing sensitive flag does not toast.
        let initial = RestrictedSessionSnapshot {
            id: "ses_1".to_owned(),
            metadata: json!({ "restricted": { "msg_1": "sensitive" } })
                .as_object()
                .cloned(),
        };
        assert!(announcer.observe(Some(&initial)).is_none());
        assert!(toasts.lock().unwrap().is_empty());

        // Re-observing the same flag or adding a withheld entry does not toast.
        let withheld = RestrictedSessionSnapshot {
            id: "ses_1".to_owned(),
            metadata: json!({
                "restricted": {
                    "msg_1": "sensitive",
                    "msg_2": "withheld"
                }
            })
            .as_object()
            .cloned(),
        };
        assert!(announcer.observe(Some(&withheld)).is_none());
        assert!(toasts.lock().unwrap().is_empty());

        // A newly landed sensitive flag while the session is open triggers one 12s toast.
        let newly_flagged = RestrictedSessionSnapshot {
            id: "ses_1".to_owned(),
            metadata: json!({
                "restricted": {
                    "msg_1": "sensitive",
                    "msg_3": "sensitive"
                }
            })
            .as_object()
            .cloned(),
        };
        let emitted = announcer.observe(Some(&newly_flagged)).unwrap();
        assert_eq!(
            emitted.description.as_deref(),
            Some("Flagged as restricted content.")
        );
        assert_eq!(emitted.duration, Some(RESTRICTED_ANNOUNCEMENT_DURATION_MS));
        assert_eq!(toasts.lock().unwrap().len(), 1);

        // Observing msg_3 again does not re-toast.
        assert!(announcer.observe(Some(&newly_flagged)).is_none());
        assert_eq!(toasts.lock().unwrap().len(), 1);
    }
}
