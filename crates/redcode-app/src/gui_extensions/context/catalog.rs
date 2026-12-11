//! 1:1 port of `packages/gui-extensions/src/context/catalog.ts`.
//!
//! Synchronizes provider and model catalogs for the routed session's location, resolves catalog
//! model metadata matching the app's provider catalog rules, and computes context usage readings
//! via [`crate::util::context_usage::read`].

use crate::schema::model;
use crate::schema::provider;
use crate::schema::session;
use crate::schema::session_message::{self, Compaction, Info as SessionMessageInfo};
use crate::util::context_usage::{self, CacheTokens, Message, ModelRef, Tokens, Usage};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Boxed `Send` future returned by async catalog data operations.
pub type CatalogFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Location reference matching `{ directory: string }` in `catalog.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CatalogLocationRef {
    pub directory: String,
}

/// Minimal model identity accepted by [`catalog_model`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CatalogModelKey {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub id: String,
}

/// Resolved provider and optional non-deprecated model entry returned by [`catalog_model`].
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogModelEntry {
    pub provider: provider::Info,
    pub model: Option<model::Info>,
}

/// Server data interface required by [`sync_catalog`], [`catalog_model`], and [`read_context`].
pub trait CatalogServerData: Send + Sync {
    /// Stable identity for this server data instance (changes when the server controller is replaced).
    fn data_id(&self) -> u64;

    fn default_location(&self) -> Option<CatalogLocationRef>;
    fn sync_location_info(&self) -> CatalogFuture<Result<(), String>>;

    fn providers(&self, location: Option<&CatalogLocationRef>) -> Option<Vec<provider::Info>>;
    fn sync_providers(&self, location: Option<CatalogLocationRef>) -> CatalogFuture<Result<(), String>>;

    fn models(&self, location: Option<&CatalogLocationRef>) -> Option<Vec<model::Info>>;
    fn sync_models(&self, location: Option<CatalogLocationRef>) -> CatalogFuture<Result<(), String>>;

    fn session(&self, session_id: &str) -> Option<session::Info>;
}

/// Routed session view consumed by the catalog helpers (mirrors `MountedSession` in `catalog.ts`).
#[derive(Clone)]
pub struct CatalogSession {
    pub id: String,
    pub directory: String,
    pub connected: bool,
    pub data: Arc<dyn CatalogServerData>,
}

fn session_location(session: &CatalogSession) -> Option<CatalogLocationRef> {
    if session.directory.is_empty() {
        None
    } else {
        Some(CatalogLocationRef {
            directory: session.directory.clone(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyncTargetKey {
    data_id: u64,
    directory: Option<String>,
}

/// Stateful controller returned by [`sync_catalog`] that synchronizes provider and model catalogs
/// once per `(server.data, directory)` key while connected, re-running on reconnect, server
/// replacement, or directory change.
#[derive(Clone)]
pub struct CatalogSyncer {
    last_target: Arc<Mutex<Option<SyncTargetKey>>>,
}

impl Default for CatalogSyncer {
    fn default() -> Self {
        Self::new()
    }
}

impl CatalogSyncer {
    pub fn new() -> Self {
        Self {
            last_target: Arc::new(Mutex::new(None)),
        }
    }

    /// Evaluates the current routed session and synchronizes catalogs if the target key changed.
    ///
    /// Returns `true` when a sync ran, or `false` when disconnected or when another session in the
    /// same directory on the same server data instance is already synced.
    pub async fn sync(&self, session: &CatalogSession) -> bool {
        let next_key = if session.connected {
            Some(SyncTargetKey {
                data_id: session.data.data_id(),
                directory: session_location(session).map(|loc| loc.directory),
            })
        } else {
            None
        };

        let should_run = {
            let mut guard = self.last_target.lock().unwrap();
            if *guard == next_key {
                false
            } else {
                *guard = next_key.clone();
                next_key.is_some()
            }
        };

        if !should_run {
            return false;
        }

        let loc = session_location(session);
        if loc.is_none() && session.data.sync_location_info().await.is_err() {
            return true;
        }
        let resolved = loc.or_else(|| session.data.default_location());
        let (_providers, _models) = tokio::join!(
            session.data.sync_providers(resolved.clone()),
            session.data.sync_models(resolved),
        );
        true
    }
}

/// Loads the provider and model catalogs of the routed session's location (`syncCatalog`).
pub fn sync_catalog() -> CatalogSyncer {
    CatalogSyncer::new()
}

/// The catalog entries of a message's model, matching the app's provider catalog: both lists must
/// load, and deprecated models are skipped (`catalogModel`).
pub fn catalog_model(session: &CatalogSession, model_key: &CatalogModelKey) -> Option<CatalogModelEntry> {
    let loc = session_location(session);
    let providers = session.data.providers(loc.as_ref())?;
    let models = session.data.models(loc.as_ref())?;

    let provider = providers
        .into_iter()
        .rfind(|item| item.id.as_str() == model_key.provider_id)?;

    let matched_model = models.into_iter().rfind(|item| {
        item.provider_id.as_str() == model_key.provider_id
            && item.id.as_str() == model_key.id
            && item.status != model::Status::Deprecated
    });

    Some(CatalogModelEntry {
        provider,
        model: matched_model,
    })
}

struct SessionMessageAdapter<'a> {
    raw: &'a SessionMessageInfo,
    tokens: Option<Tokens>,
    model: Option<ModelRef>,
}

impl<'a> SessionMessageAdapter<'a> {
    fn from_info(raw: &'a SessionMessageInfo) -> Self {
        match raw {
            SessionMessageInfo::Assistant(assistant) => {
                let tokens = assistant.tokens.map(|t| Tokens {
                    input: t.input,
                    output: t.output,
                    reasoning: t.reasoning,
                    cache: CacheTokens {
                        read: t.cache.read,
                        write: t.cache.write,
                    },
                });
                let model = Some(ModelRef {
                    provider_id: assistant.model.provider_id.as_str().to_owned(),
                    id: assistant.model.id.as_str().to_owned(),
                });
                Self { raw, tokens, model }
            }
            _ => Self {
                raw,
                tokens: None,
                model: None,
            },
        }
    }
}

fn message_id(info: &SessionMessageInfo) -> &str {
    match info {
        SessionMessageInfo::AgentSwitched(m) => m.id.as_str(),
        SessionMessageInfo::ModelSwitched(m) => m.id.as_str(),
        SessionMessageInfo::LocationSwitched(m) => m.id.as_str(),
        SessionMessageInfo::User(m) => m.id.as_str(),
        SessionMessageInfo::Synthetic(m) => m.id.as_str(),
        SessionMessageInfo::System(m) => m.id.as_str(),
        SessionMessageInfo::Skill(m) => m.id.as_str(),
        SessionMessageInfo::Shell(m) => m.id.as_str(),
        SessionMessageInfo::Assistant(m) => m.id.as_str(),
        SessionMessageInfo::Compaction(c) => match c.as_ref() {
            Compaction::Running(r) => r.id.as_str(),
            Compaction::Completed(done) => done.id.as_str(),
            Compaction::Failed(f) => f.id.as_str(),
        },
        SessionMessageInfo::Idle(m) => m.id.as_str(),
    }
}

impl Message for SessionMessageAdapter<'_> {
    fn id(&self) -> &str {
        message_id(self.raw)
    }

    fn message_type(&self) -> &str {
        match self.raw {
            SessionMessageInfo::AgentSwitched(_) => "agent-switched",
            SessionMessageInfo::ModelSwitched(_) => "model-switched",
            SessionMessageInfo::LocationSwitched(_) => "location-switched",
            SessionMessageInfo::User(_) => "user",
            SessionMessageInfo::Synthetic(_) => "synthetic",
            SessionMessageInfo::System(_) => "system",
            SessionMessageInfo::Skill(_) => "skill",
            SessionMessageInfo::Shell(_) => "shell",
            SessionMessageInfo::Assistant(_) => "assistant",
            SessionMessageInfo::Compaction(_) => "compaction",
            SessionMessageInfo::Idle(_) => "idle",
        }
    }

    fn status(&self) -> Option<&str> {
        match self.raw {
            SessionMessageInfo::Compaction(c) => Some(match c.as_ref() {
                Compaction::Running(_) => "running",
                Compaction::Completed(_) => "completed",
                Compaction::Failed(_) => "failed",
            }),
            _ => None,
        }
    }

    fn tokens(&self) -> Option<&Tokens> {
        self.tokens.as_ref()
    }

    fn model(&self) -> Option<&ModelRef> {
        self.model.as_ref()
    }
}

/// The session's context reading, read like the TUI (`ContextUsage.read`): the last step with
/// usage after the latest completed compaction and before the revert boundary, against the window
/// its catalog model reports (`readContext`).
pub fn read_context<'a>(
    session: &CatalogSession,
    messages: &'a [SessionMessageInfo],
) -> Option<Usage<&'a SessionMessageInfo>> {
    let info = if session.id.is_empty() {
        None
    } else {
        session.data.session(&session.id)
    };
    let boundary = info
        .as_ref()
        .and_then(|s| s.revert.as_ref())
        .map(|r| r.message_id.as_str());

    let adapted: Vec<SessionMessageAdapter<'a>> = messages
        .iter()
        .map(SessionMessageAdapter::from_info)
        .collect();

    let reading = context_usage::read(
        &adapted,
        |model_ref| {
            let key = CatalogModelKey {
                provider_id: model_ref.provider_id.clone(),
                id: model_ref.id.clone(),
            };
            catalog_model(session, &key)
                .and_then(|entry| entry.model)
                .map(|m| m.limit.context as f64)
        },
        boundary,
    )?;

    Some(Usage {
        message: reading.message.message.raw,
        tokens: reading.tokens,
        limit: reading.limit,
        percent: reading.percent,
    })
}

/// Helper to reference `session_message::ID` cleanly in callers.
pub fn session_message_id(info: &SessionMessageInfo) -> session_message::ID {
    session_message::ID::make(message_id(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::location;
    use crate::schema::money;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::session_message::{
        Assistant, AssistantTime, CompactionCompleted, CompactionReason, CreatedTime,
    };
    use crate::schema::session_revert::Revert;
    use crate::schema::token_usage;
    use std::collections::HashMap;

    struct MockCatalogData {
        data_id: u64,
        default_loc: Option<CatalogLocationRef>,
        providers_by_dir: Mutex<HashMap<Option<String>, Vec<provider::Info>>>,
        models_by_dir: Mutex<HashMap<Option<String>, Vec<model::Info>>>,
        sessions: Mutex<HashMap<String, session::Info>>,
        calls: Mutex<Vec<String>>,
        fail_sync_info: bool,
    }

    impl MockCatalogData {
        fn new(data_id: u64) -> Self {
            Self {
                data_id,
                default_loc: Some(CatalogLocationRef {
                    directory: "/default".to_owned(),
                }),
                providers_by_dir: Mutex::new(HashMap::new()),
                models_by_dir: Mutex::new(HashMap::new()),
                sessions: Mutex::new(HashMap::new()),
                calls: Mutex::new(Vec::new()),
                fail_sync_info: false,
            }
        }

        fn set_catalog(
            &self,
            dir: Option<&str>,
            providers: Vec<provider::Info>,
            models: Vec<model::Info>,
        ) {
            let key = dir.map(str::to_owned);
            self.providers_by_dir
                .lock()
                .unwrap()
                .insert(key.clone(), providers);
            self.models_by_dir.lock().unwrap().insert(key, models);
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CatalogServerData for MockCatalogData {
        fn data_id(&self) -> u64 {
            self.data_id
        }

        fn default_location(&self) -> Option<CatalogLocationRef> {
            self.default_loc.clone()
        }

        fn sync_location_info(&self) -> CatalogFuture<Result<(), String>> {
            self.calls.lock().unwrap().push("syncInfo".to_owned());
            let fail = self.fail_sync_info;
            Box::pin(async move {
                if fail {
                    Err("syncInfo failed".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn providers(&self, loc: Option<&CatalogLocationRef>) -> Option<Vec<provider::Info>> {
            let key = loc.map(|l| l.directory.clone());
            self.providers_by_dir.lock().unwrap().get(&key).cloned()
        }

        fn sync_providers(
            &self,
            loc: Option<CatalogLocationRef>,
        ) -> CatalogFuture<Result<(), String>> {
            let label = loc.map_or_else(|| "none".to_owned(), |l| l.directory);
            self.calls
                .lock()
                .unwrap()
                .push(format!("provider.sync:{label}"));
            Box::pin(async { Ok(()) })
        }

        fn models(&self, loc: Option<&CatalogLocationRef>) -> Option<Vec<model::Info>> {
            let key = loc.map(|l| l.directory.clone());
            self.models_by_dir.lock().unwrap().get(&key).cloned()
        }

        fn sync_models(
            &self,
            loc: Option<CatalogLocationRef>,
        ) -> CatalogFuture<Result<(), String>> {
            let label = loc.map_or_else(|| "none".to_owned(), |l| l.directory);
            self.calls
                .lock()
                .unwrap()
                .push(format!("model.sync:{label}"));
            Box::pin(async { Ok(()) })
        }

        fn session(&self, session_id: &str) -> Option<session::Info> {
            self.sessions.lock().unwrap().get(session_id).cloned()
        }
    }

    fn make_session_info(id: &str, revert_msg: Option<&str>) -> session::Info {
        session::Info {
            id: SessionID::parse(id).unwrap(),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("proj_1"),
            agent: None,
            model: None,
            cost: money::USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath("/repo".to_owned()),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: revert_msg.map(|msg_id| Revert {
                message_id: session_message::ID::make(msg_id),
                part_id: None,
                snapshot: None,
                files: None,
            }),
        }
    }

    fn assistant_msg(id: &str, provider_id: &str, model_id: &str, input: f64) -> SessionMessageInfo {
        SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make(model_id),
                provider_id: provider::ID::make(provider_id),
                variant: None,
                connection: None,
            },
            content: Vec::new(),
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: Some(token_usage::Info {
                input,
                output: 0.0,
                reasoning: 0.0,
                cache: token_usage::CacheUsage::default(),
            }),
            error: None,
            retry: None,
            time: AssistantTime {
                created: DateTimeUtcFromMillis(1),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    #[tokio::test]
    async fn sync_catalog_dedupes_same_directory_and_reloads_on_reconnect_or_directory_change() {
        let data_a = Arc::new(MockCatalogData::new(1));
        let syncer = sync_catalog();

        let s1 = CatalogSession {
            id: "ses_1".to_owned(),
            directory: "/repo/a".to_owned(),
            connected: true,
            data: data_a.clone(),
        };
        assert!(syncer.sync(&s1).await);
        assert_eq!(
            data_a.calls(),
            vec!["provider.sync:/repo/a", "model.sync:/repo/a"]
        );

        // Switching to another session in the same directory on the same server data does nothing.
        let s2 = CatalogSession {
            id: "ses_2".to_owned(),
            directory: "/repo/a".to_owned(),
            connected: true,
            data: data_a.clone(),
        };
        assert!(!syncer.sync(&s2).await);
        assert_eq!(data_a.calls().len(), 2);

        // Disconnecting clears target; reconnecting reloads.
        let disconnected = CatalogSession {
            connected: false,
            ..s2.clone()
        };
        assert!(!syncer.sync(&disconnected).await);
        assert!(syncer.sync(&s2).await);
        assert_eq!(data_a.calls().len(), 4);

        // Switching to empty directory syncs location info and resolves default location.
        let empty_dir = CatalogSession {
            id: "ses_3".to_owned(),
            directory: String::new(),
            connected: true,
            data: data_a.clone(),
        };
        assert!(syncer.sync(&empty_dir).await);
        assert_eq!(
            &data_a.calls()[4..],
            &[
                "syncInfo",
                "provider.sync:/default",
                "model.sync:/default"
            ]
        );

        // Replacing server data instance reloads even for the same directory.
        let data_b = Arc::new(MockCatalogData::new(2));
        let replaced = CatalogSession {
            id: "ses_3".to_owned(),
            directory: String::new(),
            connected: true,
            data: data_b.clone(),
        };
        assert!(syncer.sync(&replaced).await);
        assert_eq!(
            data_b.calls(),
            vec!["syncInfo", "provider.sync:/default", "model.sync:/default"]
        );
    }

    #[test]
    fn catalog_model_requires_both_lists_picks_last_entry_and_skips_deprecated_models() {
        let data = Arc::new(MockCatalogData::new(1));
        let session = CatalogSession {
            id: "ses_1".to_owned(),
            directory: "/repo".to_owned(),
            connected: true,
            data: data.clone(),
        };

        // Neither list loaded.
        let key = CatalogModelKey {
            provider_id: "anthropic".to_owned(),
            id: "claude".to_owned(),
        };
        assert!(catalog_model(&session, &key).is_none());

        // Only providers loaded (models missing).
        let mut p1 = provider::Info::empty(provider::ID::anthropic());
        p1.name = "First Anthropic".to_owned();
        let mut p2 = provider::Info::empty(provider::ID::anthropic());
        p2.name = "Latest Anthropic".to_owned();
        data.providers_by_dir
            .lock()
            .unwrap()
            .insert(Some("/repo".to_owned()), vec![p1.clone(), p2.clone()]);
        assert!(catalog_model(&session, &key).is_none());

        // Both lists loaded: picks last matching provider and last non-deprecated model.
        let mut active = model::Info::default(provider::ID::anthropic(), model::ID::make("claude"));
        active.name = "Active Claude".to_owned();
        active.limit.context = 200_000;

        let mut deprecated =
            model::Info::default(provider::ID::anthropic(), model::ID::make("claude"));
        deprecated.name = "Deprecated Claude".to_owned();
        deprecated.status = model::Status::Deprecated;
        deprecated.limit.context = 100_000;

        data.set_catalog(Some("/repo"), vec![p1, p2], vec![active, deprecated]);
        let found = catalog_model(&session, &key).expect("catalog match");
        assert_eq!(found.provider.name, "Latest Anthropic");
        assert_eq!(found.model.as_ref().map(|m| m.name.as_str()), Some("Active Claude"));
        assert_eq!(found.model.as_ref().map(|m| m.limit.context), Some(200_000));

        // Unknown provider returns None; known provider with unknown model returns model: None.
        assert!(
            catalog_model(
                &session,
                &CatalogModelKey {
                    provider_id: "missing".to_owned(),
                    id: "claude".to_owned(),
                },
            )
            .is_none()
        );
        let unknown_model = catalog_model(
            &session,
            &CatalogModelKey {
                provider_id: "anthropic".to_owned(),
                id: "missing-model".to_owned(),
            },
        )
        .expect("provider exists");
        assert_eq!(unknown_model.model, None);
    }

    #[test]
    fn read_context_respects_compaction_revert_boundary_and_catalog_limit() {
        let data = Arc::new(MockCatalogData::new(1));
        let mut model_info =
            model::Info::default(provider::ID::openai(), model::ID::make("gpt-5"));
        model_info.limit.context = 100_000;
        data.set_catalog(
            Some("/repo"),
            vec![provider::Info::empty(provider::ID::openai())],
            vec![model_info],
        );
        data.sessions
            .lock()
            .unwrap()
            .insert("ses_1".to_owned(), make_session_info("ses_1", Some("msg_3")));

        let session = CatalogSession {
            id: "ses_1".to_owned(),
            directory: "/repo".to_owned(),
            connected: true,
            data,
        };

        let messages = vec![
            assistant_msg("msg_1", "openai", "gpt-5", 80_000.0),
            SessionMessageInfo::Compaction(Box::new(Compaction::Completed(Box::new(
                CompactionCompleted {
                    id: session_message::ID::make("msg_c"),
                    metadata: None,
                    time: CreatedTime {
                        created: DateTimeUtcFromMillis(2),
                    },
                    reason: CompactionReason::Auto,
                    model: None,
                    provider_state: None,
                    summary: "sum".to_owned(),
                    recent: "rec".to_owned(),
                    provider_context: None,
                    cost: None,
                    tokens: None,
                },
            )))),
            assistant_msg("msg_2", "openai", "gpt-5", 25_000.0),
            assistant_msg("msg_3", "openai", "gpt-5", 50_000.0),
        ];

        let reading = read_context(&session, &messages).expect("context reading");
        assert_eq!(session_message_id(reading.message).as_str(), "msg_2");
        assert_eq!(reading.tokens, 25_000.0);
        assert_eq!(reading.limit, Some(100_000.0));
        assert_eq!(reading.percent, Some(25));
    }
}
