//! 1:1 port of `packages/app/src/session/commands/fork.ts`.

use crate::composer::prompt::{
    ExtractPromptOptions, PromptAttachment, PromptAttachmentSource, PromptSource,
    PromptSourceAgent, PromptSourceSkill, extract_prompt_context, extract_prompt_from_message,
};
use crate::composer::request::MentionSpan;
use crate::composer::schema::ContextItem;
use crate::composer::state::{ComposerState, PromptScope, create_composer_state};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::persistence::storage::PersistencePlatformHost;
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::ServerScope;
use crate::schema::prompt::FileSource;
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_message::{self, Info as SessionMessageInfo, User as SessionMessageUser};
use crate::shell::tabs::tabs::{SessionTab, Tab, TabsController};
use crate::util::encode::base64_encode;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ToastCallback = Arc<dyn Fn(String, String) + Send + Sync>;

/// Parameters passed to `serverSDK.api.session.fork({ sessionID, before })`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForkSessionRequest {
    pub session_id: String,
    pub before: Option<String>,
}

/// Data store surface required by [`use_fork_from_message`].
pub trait ForkSessionData: Send + Sync {
    fn message_get(&self, session_id: &str, message_id: &str) -> Option<SessionMessageInfo>;
    fn remember_session(&self, session: SessionInfo);
}

/// Server SDK surface required by [`use_fork_from_message`].
pub trait ForkSessionApi: Send + Sync {
    fn fork(&self, request: ForkSessionRequest) -> BoxFuture<Result<SessionInfo, String>>;
}

/// Inputs for [`use_fork_from_message`].
pub struct ForkFromMessageInput {
    pub data: Arc<dyn ForkSessionData>,
    pub api: Arc<dyn ForkSessionApi>,
    pub directory: DirectoryAccessor,
    pub language: LanguageContext,
    pub server_key: ServerKey,
    pub server_scope: ServerScope,
    pub tabs: Arc<Mutex<TabsController>>,
    pub persistence_host: Option<Arc<PersistencePlatformHost>>,
    pub on_toast: ToastCallback,
}

fn user_message_to_prompt_source(message: &SessionMessageUser) -> PromptSource {
    let files = message
        .files
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|file| PromptAttachment {
            data: Some(file.data.as_str().to_owned()),
            uri: None,
            mime: file.mime.clone(),
            source: match &file.source {
                FileSource::Inline => PromptAttachmentSource::Inline,
                FileSource::Uri { uri } => PromptAttachmentSource::Uri { uri: uri.clone() },
            },
            name: file.name.clone(),
            description: file.description.clone(),
            mention: file.mention.as_ref().map(|m| MentionSpan {
                text: m.text.clone(),
                start: m.start,
                end: m.end,
            }),
        })
        .collect();

    let agents = message
        .agents
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|agent| PromptSourceAgent {
            name: agent.name.clone(),
            mention: agent.mention.as_ref().map(|m| MentionSpan {
                text: m.text.clone(),
                start: m.start,
                end: m.end,
            }),
        })
        .collect();

    let skills = message
        .skills
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|skill| PromptSourceSkill {
            id: skill.id.0.clone(),
            name: skill.name.0.clone(),
            mention: skill.mention.as_ref().map(|m| MentionSpan {
                text: m.text.clone(),
                start: m.start,
                end: m.end,
            }),
        })
        .collect();

    PromptSource {
        id: message.id.as_str().to_owned(),
        text: message.text.clone(),
        files,
        agents,
        skills,
        metadata: message.metadata.clone(),
    }
}

/// Command handler returned by [`use_fork_from_message`] that forks the complete session
/// or branches before a user prompt while restoring that prompt as a draft in the new tab.
#[derive(Clone)]
pub struct ForkFromMessage {
    data: Arc<dyn ForkSessionData>,
    api: Arc<dyn ForkSessionApi>,
    directory: DirectoryAccessor,
    language: LanguageContext,
    server_key: ServerKey,
    server_scope: ServerScope,
    tabs: Arc<Mutex<TabsController>>,
    persistence_host: Option<Arc<PersistencePlatformHost>>,
    on_toast: ToastCallback,
}

impl ForkFromMessage {
    pub fn new(input: ForkFromMessageInput) -> Self {
        Self {
            data: input.data,
            api: input.api,
            directory: input.directory,
            language: input.language,
            server_key: input.server_key,
            server_scope: input.server_scope,
            tabs: input.tabs,
            persistence_host: input.persistence_host,
            on_toast: input.on_toast,
        }
    }

    /// Forks the complete session or branches before `message_id`.
    pub async fn fork(&self, session_id: &str, message_id: Option<&str>) {
        self.execute(session_id, message_id, None::<fn()>).await;
    }

    /// Forks the session and invokes `on_forked` on success after selecting the forked tab.
    pub async fn execute<F>(&self, session_id: &str, message_id: Option<&str>, on_forked: Option<F>)
    where
        F: FnOnce(),
    {
        let normalized_message_id = message_id.filter(|id| !id.is_empty());
        let user_message = match normalized_message_id {
            Some(mid) => match self.data.message_get(session_id, mid) {
                Some(session_message::Info::User(user)) => Some(user),
                _ => return,
            },
            None => None,
        };

        let directory = (self.directory)();
        let attachment_label = self.language.t("common.attachment", None);
        let restored = user_message.as_ref().map(|msg| {
            let source = user_message_to_prompt_source(msg);
            let prompt = extract_prompt_from_message(
                &source,
                Some(ExtractPromptOptions {
                    directory: Some(&directory),
                    attachment_name: Some(&attachment_label),
                }),
            );
            let context = extract_prompt_context(&source, Some(&directory));
            (prompt, context)
        });
        let dir = base64_encode(&directory);

        let result = self
            .api
            .fork(ForkSessionRequest {
                session_id: session_id.to_owned(),
                before: normalized_message_id.map(str::to_owned),
            })
            .await;

        match result {
            Ok(forked) => {
                let forked_id = forked.id.as_str().to_owned();
                self.data.remember_session(forked);

                let tab: Tab = {
                    let mut tabs = self.tabs.lock().unwrap();
                    tabs.add_session_tab(SessionTab {
                        server: self.server_key.clone(),
                        session_id: forked_id.clone(),
                        route_session_id: None,
                        route_parent_id: None,
                    })
                };

                if let Some((prompt, context)) = restored {
                    let target: ComposerState = {
                        let mut tabs = self.tabs.lock().unwrap();
                        let scope = self.server_scope.clone();
                        let host = self.persistence_host.clone();
                        tabs.state(&tab, "prompt", move |_| {
                            create_composer_state(
                                &scope,
                                &PromptScope::Scoped {
                                    dir,
                                    id: Some(forked_id),
                                },
                                None,
                                host.as_deref(),
                            )
                        })
                        .clone()
                    };
                    let _ = target.ready();
                    target.set(prompt, None);
                    let mut combined = context.comments;
                    combined.extend(context.files.into_iter().map(ContextItem::File));
                    target.context_replace(combined);
                }

                self.tabs.lock().unwrap().select(&tab);
                if let Some(callback) = on_forked {
                    callback();
                }
            }
            Err(cause) => {
                (self.on_toast)(self.language.t("common.requestFailed", None), cause);
            }
        }
    }
}

/// Fork the complete session or branch before a prompt, restoring that prompt as a draft.
pub fn use_fork_from_message(input: ForkFromMessageInput) -> ForkFromMessage {
    ForkFromMessage::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::ContentPart;
    use crate::schema::agent;
    use crate::schema::location;
    use crate::schema::model;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::prompt::{Base64, FileAttachment};
    use crate::schema::provider;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time as SessionTime};
    use crate::schema::session_id::SessionID;
    use crate::schema::session_message::{Assistant, AssistantTime, CreatedTime};
    use crate::schema::token_usage;
    use crate::shell::routes::session::session_href;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(serde_json::Value::String(s.to_owned())).unwrap()
    }

    fn make_session(id: &str) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: SessionTime {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(id.to_owned()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_user_message(id: &str, text: &str) -> SessionMessageInfo {
        SessionMessageInfo::User(SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: json!({
                "displayText": text,
                "comments": [{
                    "path": "src/lib.rs",
                    "comment": "keep this comment",
                    "selection": { "startLine": 2, "startChar": 0, "endLine": 2, "endChar": 4 },
                    "origin": "review"
                }]
            })
            .as_object()
            .cloned(),
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: text.to_owned(),
            files: Some(vec![FileAttachment {
                data: Base64::parse("").unwrap(),
                mime: "text/plain".to_owned(),
                source: FileSource::Uri {
                    uri: "file:///repo/README.md".to_owned(),
                },
                name: Some("README.md".to_owned()),
                description: None,
                mention: None,
            }]),
            agents: None,
            skills: None,
        })
    }

    fn make_assistant_message(id: &str) -> SessionMessageInfo {
        SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("claude"),
                provider_id: provider::ID::make("anthropic"),
                connection: None,
                variant: None,
            },
            content: Vec::new(),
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
        }))
    }

    #[derive(Default)]
    struct StubData {
        messages: Mutex<HashMap<(String, String), SessionMessageInfo>>,
        remembered: Mutex<Vec<SessionInfo>>,
    }

    impl ForkSessionData for StubData {
        fn message_get(&self, session_id: &str, message_id: &str) -> Option<SessionMessageInfo> {
            self.messages
                .lock()
                .unwrap()
                .get(&(session_id.to_owned(), message_id.to_owned()))
                .cloned()
        }

        fn remember_session(&self, session: SessionInfo) {
            self.remembered.lock().unwrap().push(session);
        }
    }

    struct StubApi {
        response: Mutex<Result<SessionInfo, String>>,
        requests: Mutex<Vec<ForkSessionRequest>>,
    }

    impl ForkSessionApi for StubApi {
        fn fork(&self, request: ForkSessionRequest) -> BoxFuture<Result<SessionInfo, String>> {
            self.requests.lock().unwrap().push(request);
            let res = self.response.lock().unwrap().clone();
            Box::pin(async move { res })
        }
    }

    #[tokio::test]
    async fn forks_before_user_message_restores_draft_and_selects_new_tab() {
        let data = Arc::new(StubData::default());
        data.messages.lock().unwrap().insert(
            ("ses_orig".to_owned(), "msg_u1".to_owned()),
            make_user_message("msg_u1", "branch from here"),
        );
        data.messages.lock().unwrap().insert(
            ("ses_orig".to_owned(), "msg_a1".to_owned()),
            make_assistant_message("msg_a1"),
        );

        let api = Arc::new(StubApi {
            response: Mutex::new(Ok(make_session("ses_forked"))),
            requests: Mutex::new(Vec::new()),
        });
        let server_key = ServerKey::make("local");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let forker = use_fork_from_message(ForkFromMessageInput {
            data: Arc::clone(&data) as Arc<dyn ForkSessionData>,
            api: Arc::clone(&api) as Arc<dyn ForkSessionApi>,
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            server_key: server_key.clone(),
            server_scope: ServerScope::local(),
            tabs: Arc::clone(&tabs),
            persistence_host: None,
            on_toast: Arc::new(move |t, d| toasts_cb.lock().unwrap().push((t, d))),
        });

        // Non-user message IDs and missing message IDs return early without calling fork.
        forker.fork("ses_orig", Some("msg_a1")).await;
        forker.fork("ses_orig", Some("msg_missing")).await;
        assert!(api.requests.lock().unwrap().is_empty());

        // Forking before a user message remembers session, creates & selects tab, restores prompt/context, calls onForked.
        let forked_count = Arc::new(AtomicUsize::new(0));
        let forked_count_cb = Arc::clone(&forked_count);
        forker
            .execute(
                "ses_orig",
                Some("msg_u1"),
                Some(move || {
                    forked_count_cb.fetch_add(1, Ordering::SeqCst);
                }),
            )
            .await;

        assert_eq!(
            *api.requests.lock().unwrap(),
            vec![ForkSessionRequest {
                session_id: "ses_orig".to_owned(),
                before: Some("msg_u1".to_owned()),
            }]
        );
        assert_eq!(data.remembered.lock().unwrap().len(), 1);
        assert_eq!(forked_count.load(Ordering::SeqCst), 1);

        let tabs_guard = tabs.lock().unwrap();
        assert_eq!(
            tabs_guard.last_navigated(),
            Some(session_href(&server_key, "ses_forked").as_str())
        );
        let tab = &tabs_guard.store()[0];
        let composer = tabs_guard
            .state_value::<ComposerState>(tab, "prompt")
            .expect("expected restored composer state on forked tab");
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "branch from here"
        ));
        // Fork calls target.set(restored) without cursor override.
        assert_eq!(composer.cursor(), None);
        assert_eq!(composer.context_items().len(), 2);
        assert!(toasts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn forks_complete_session_without_message_and_toasts_on_api_error() {
        let data = Arc::new(StubData::default());
        let api = Arc::new(StubApi {
            response: Mutex::new(Ok(make_session("ses_full_fork"))),
            requests: Mutex::new(Vec::new()),
        });
        let server_key = ServerKey::make("local");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let forker = use_fork_from_message(ForkFromMessageInput {
            data: Arc::clone(&data) as Arc<dyn ForkSessionData>,
            api: Arc::clone(&api) as Arc<dyn ForkSessionApi>,
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            server_key,
            server_scope: ServerScope::local(),
            tabs: Arc::clone(&tabs),
            persistence_host: None,
            on_toast: Arc::new(move |t, d| toasts_cb.lock().unwrap().push((t, d))),
        });

        forker.fork("ses_orig", None).await;
        assert_eq!(
            *api.requests.lock().unwrap(),
            vec![ForkSessionRequest {
                session_id: "ses_orig".to_owned(),
                before: None,
            }]
        );
        {
            let tabs_guard = tabs.lock().unwrap();
            assert_eq!(tabs_guard.store().len(), 1);
            assert!(
                tabs_guard
                    .state_value::<ComposerState>(&tabs_guard.store()[0], "prompt")
                    .is_none()
            );
        }

        // API error triggers toast and does not invoke callback.
        *api.response.lock().unwrap() = Err("fork failed".to_owned());
        let called = Arc::new(AtomicUsize::new(0));
        let called_cb = Arc::clone(&called);
        forker
            .execute(
                "ses_orig",
                None,
                Some(move || {
                    called_cb.fetch_add(1, Ordering::SeqCst);
                }),
            )
            .await;

        assert_eq!(called.load(Ordering::SeqCst), 0);
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![("Request failed".to_owned(), "fork failed".to_owned())]
        );
    }
}
