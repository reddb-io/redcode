//! 1:1 port of `packages/app/src/composer/persistence.tsx`.
//!
//! Headless composer persistence context, tab-scoped draft resolution, and LRU session cache
//! (Rule 6: no DOM/JSX).

pub use crate::composer::state::{
    AgentPart, CommentUpdate, ComposerReady, ComposerState, ComposerStore, ContentPart,
    ContextEntry, ContextItem, FileAttachmentPart, FileContextItem, ImageAttachmentPart,
    InitialPrompt, Prompt, PromptModel, PromptScope, TextPart, create_composer_ready,
    create_composer_state, create_memory_composer_state, default_prompt, is_comment_item,
};
use crate::runtime::persistence::storage::PersistencePlatformHost;
use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::runtime::server::scope::ServerScope;
use crate::shell::routes::session::require_server_key;
use crate::shell::tabs::tabs::{SessionTab, Tab, TabsController};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::util::encode::base64_encode;
use anyhow::Result;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub const COMPOSER_STATE_CONTEXT_NAME: &str = "ComposerState";

const WORKSPACE_KEY: &str = "__workspace__";

pub const MAX_PROMPT_SESSIONS: usize = 20;

/// Selects the tab that owns persisted composer state for `scope` on `server`,
/// synthesizing a session tab descriptor when `scope` targets an explicit session id not yet in `tabs`.
pub fn select_prompt_tab(tabs: &[Tab], scope: &PromptScope, server: &ServerKey) -> Option<Tab> {
    match scope {
        PromptScope::Draft { draft_id } => tabs
            .iter()
            .find(|tab| matches!(tab, Tab::Draft(draft) if draft.draft_id == *draft_id))
            .cloned(),
        PromptScope::Scoped { id, .. } => {
            let session_id = id.as_deref().filter(|s| !s.is_empty())?;
            tabs.iter()
                .find(|tab| {
                    matches!(
                        tab,
                        Tab::Session(session)
                            if &session.server == server && session.session_id == session_id
                    )
                })
                .cloned()
                .or_else(|| {
                    Some(Tab::Session(SessionTab {
                        server: server.clone(),
                        session_id: session_id.to_owned(),
                        route_session_id: None,
                        route_parent_id: None,
                    }))
                })
        }
    }
}

fn scope_key(scope: &PromptScope) -> String {
    match scope {
        PromptScope::Draft { draft_id } => format!("draft:{draft_id}"),
        PromptScope::Scoped { dir, id } => {
            let suffix = id.as_deref().unwrap_or(WORKSPACE_KEY);
            format!("{dir}:{suffix}")
        }
    }
}

/// Ensures tab-scoped `"prompt"` composer state on `tabs`, mirroring `createTabComposerState`.
pub fn create_tab_composer_state(
    tabs: &mut TabsController,
    tab: &Tab,
    server_scope: &ServerScope,
    scope: &PromptScope,
    initial: Option<&InitialPrompt>,
    host: Option<&PersistencePlatformHost>,
) -> ComposerState {
    let seeded_from_draft = tabs.state_value::<ComposerStore>(tab, "prompt").cloned();
    let derived_initial = if initial.is_some() {
        None
    } else {
        seeded_from_draft.map(|store| {
            let text = store
                .prompt
                .iter()
                .filter_map(|part| match part {
                    ContentPart::Text(t) => Some(t.content.as_str()),
                    _ => None,
                })
                .collect::<String>();
            InitialPrompt {
                prompt: (!text.is_empty()).then_some(text),
                model: store.model,
            }
        })
    };
    let effective_initial = initial.or(derived_initial.as_ref());
    tabs.state(tab, "prompt_state", |_| {
        create_composer_state(server_scope, scope, effective_initial, host)
    })
    .clone()
}

/// Route and workspace inputs read by [`ComposerPersistence`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposerRouteContext {
    pub server_key_param: Option<String>,
    pub session_id: Option<String>,
    pub draft_id: Option<String>,
    pub directory: String,
}

/// Explicit target override accepted by [`ComposerPersistence::capture`] and [`ComposerPersistence::load`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptTarget {
    pub server: Option<ServerKey>,
    pub scope: ServerScope,
}

pub type CacheDisposeCallback = Arc<dyn Fn(&str) + Send + Sync>;

struct ComposerCacheEntry {
    key: String,
    value: ComposerState,
    on_dispose: Option<CacheDisposeCallback>,
}

impl ComposerCacheEntry {
    fn dispose(self) {
        if let Some(cb) = self.on_dispose {
            cb(&self.key);
        }
    }
}

/// Props accepted by [`ComposerPersistenceProvider`].
#[derive(Clone)]
pub struct ComposerPersistenceProps {
    pub route: ComposerRouteContext,
    pub server: ServerKey,
    pub scope: ServerScope,
    pub tabs: Arc<Mutex<TabsController>>,
    pub host: Option<Arc<PersistencePlatformHost>>,
    pub on_cache_dispose: Option<CacheDisposeCallback>,
}

impl ComposerPersistenceProps {
    pub fn from_server_connection(
        route: ComposerRouteContext,
        server: &ServerConnectionAny,
        scope: ServerScope,
        tabs: Arc<Mutex<TabsController>>,
        host: Option<Arc<PersistencePlatformHost>>,
    ) -> Self {
        Self {
            route,
            server: ServerConnection::key(server),
            scope,
            tabs,
            host,
            on_cache_dispose: None,
        }
    }
}

struct ComposerPersistenceInner {
    route: Mutex<ComposerRouteContext>,
    default_server: ServerKey,
    default_scope: ServerScope,
    tabs: Arc<Mutex<TabsController>>,
    host: Option<Arc<PersistencePlatformHost>>,
    cache: Mutex<VecDeque<ComposerCacheEntry>>,
    on_cache_dispose: Option<CacheDisposeCallback>,
}

impl ComposerPersistenceInner {
    fn dispose_all(&self) {
        let drained: Vec<ComposerCacheEntry> = {
            let mut cache = self.cache.lock().unwrap();
            cache.drain(..).collect()
        };
        for entry in drained {
            entry.dispose();
        }
    }

    fn prune(cache: &mut VecDeque<ComposerCacheEntry>) {
        while cache.len() > MAX_PROMPT_SESSIONS {
            let Some(oldest) = cache.pop_front() else {
                break;
            };
            oldest.dispose();
        }
    }

    fn resolve_server_key(&self) -> Result<ServerKey> {
        let param = self.route.lock().unwrap().server_key_param.clone();
        match param.as_deref().filter(|s| !s.is_empty()) {
            Some(encoded) => require_server_key(Some(encoded)),
            None => Ok(self.default_server.clone()),
        }
    }

    fn active_scope(&self) -> PromptScope {
        let route = self.route.lock().unwrap();
        if let Some(draft_id) = route.draft_id.as_deref()
            && !draft_id.is_empty()
        {
            return PromptScope::Draft {
                draft_id: draft_id.to_owned(),
            };
        }
        PromptScope::Scoped {
            dir: base64_encode(&route.directory),
            id: route.session_id.clone(),
        }
    }

    fn load(&self, scope: &PromptScope, target: Option<&PromptTarget>) -> ComposerState {
        let resolved_server = target
            .and_then(|t| t.server.clone())
            .unwrap_or_else(|| {
                self.resolve_server_key()
                    .unwrap_or_else(|_| self.default_server.clone())
            });
        let resolved_scope = target
            .map(|t| t.scope.clone())
            .unwrap_or_else(|| self.default_scope.clone());

        {
            let mut tabs = self.tabs.lock().unwrap();
            if let Some(current) = select_prompt_tab(tabs.store(), scope, &resolved_server) {
                return create_tab_composer_state(
                    &mut tabs,
                    &current,
                    &resolved_scope,
                    scope,
                    None,
                    self.host.as_deref(),
                );
            }
        }

        let key = match target {
            Some(t) => format!("{}:{}", t.scope.as_str(), scope_key(scope)),
            None => scope_key(scope),
        };

        let mut cache = self.cache.lock().unwrap();
        if let Some(pos) = cache.iter().position(|entry| entry.key == key)
            && let Some(existing) = cache.remove(pos)
        {
            let value = existing.value.clone();
            cache.push_back(existing);
            return value;
        }

        let value = create_composer_state(&resolved_scope, scope, None, self.host.as_deref());
        cache.push_back(ComposerCacheEntry {
            key,
            value: value.clone(),
            on_dispose: self.on_cache_dispose.clone(),
        });
        Self::prune(&mut cache);
        value
    }

    fn session(&self) -> ComposerState {
        let scope = self.active_scope();
        self.load(&scope, None)
    }

    fn pick(&self, scope: Option<&PromptScope>, target: Option<&PromptTarget>) -> ComposerState {
        match scope {
            Some(explicit) => self.load(explicit, target),
            None => self.session(),
        }
    }
}

impl Drop for ComposerPersistenceInner {
    fn drop(&mut self) {
        self.dispose_all();
    }
}

/// Headless composer persistence state returned by [`use_composer_state`].
#[derive(Clone)]
pub struct ComposerPersistence {
    inner: Arc<ComposerPersistenceInner>,
}

impl ComposerPersistence {
    pub fn new(props: ComposerPersistenceProps) -> Self {
        Self {
            inner: Arc::new(ComposerPersistenceInner {
                route: Mutex::new(props.route),
                default_server: props.server,
                default_scope: props.scope,
                tabs: props.tabs,
                host: props.host,
                cache: Mutex::new(VecDeque::new()),
                on_cache_dispose: props.on_cache_dispose,
            }),
        }
    }

    pub fn set_route(&self, route: ComposerRouteContext) {
        *self.inner.route.lock().unwrap() = route;
    }

    pub fn route(&self) -> ComposerRouteContext {
        self.inner.route.lock().unwrap().clone()
    }

    pub fn resolve_server_key(&self) -> Result<ServerKey> {
        self.inner.resolve_server_key()
    }

    pub fn active_scope(&self) -> PromptScope {
        self.inner.active_scope()
    }

    pub fn load(&self, scope: &PromptScope, target: Option<&PromptTarget>) -> ComposerState {
        self.inner.load(scope, target)
    }

    pub fn session(&self) -> ComposerState {
        self.inner.session()
    }

    pub fn ready(&self) -> ComposerReady {
        let handle = self.clone();
        create_composer_ready(Arc::new(move || handle.session()))
    }

    pub fn capture(
        &self,
        scope: Option<&PromptScope>,
        target: Option<&PromptTarget>,
    ) -> ComposerState {
        self.inner.pick(scope, target).capture()
    }

    pub fn current(&self) -> Prompt {
        self.session().current()
    }

    pub fn cursor(&self) -> Option<f64> {
        self.session().cursor()
    }

    pub fn model_current(&self) -> Option<PromptModel> {
        self.session().model_current()
    }

    pub fn model_set(&self, model: Option<PromptModel>) {
        self.session().model_set(model);
    }

    pub fn context_items(&self) -> Vec<ContextEntry> {
        self.session().context_items()
    }

    pub fn context_add(&self, item: ContextItem) {
        self.session().context_add(item);
    }

    pub fn context_remove(&self, key: &str) {
        self.session().context_remove(key);
    }

    pub fn context_remove_comment(&self, comment_id: &str) {
        self.session().context_remove_comment(comment_id);
    }

    pub fn context_update_comment(&self, comment_id: &str, next: CommentUpdate) {
        self.session().context_update_comment(comment_id, next);
    }

    pub fn context_replace_comments(&self, items: Vec<ContextItem>) {
        self.session().context_replace_comments(items);
    }

    pub fn set(&self, prompt: Prompt, cursor_position: Option<f64>, scope: Option<&PromptScope>) {
        self.inner.pick(scope, None).set(prompt, cursor_position);
    }

    pub fn reset(&self, scope: Option<&PromptScope>) {
        self.inner.pick(scope, None).reset();
    }

    pub fn cache_len(&self) -> usize {
        self.inner.cache.lock().unwrap().len()
    }

    pub fn dispose(&self) {
        self.inner.dispose_all();
    }
}

/// Headless provider wrapper matching `ComposerPersistenceProvider`.
#[derive(Clone)]
pub struct ComposerPersistenceProvider {
    state: ComposerPersistence,
}

impl ComposerPersistenceProvider {
    pub fn new(props: ComposerPersistenceProps) -> Self {
        Self {
            state: create_composer_state_context().provide(props),
        }
    }

    pub fn state(&self) -> &ComposerPersistence {
        &self.state
    }
}

/// Builds the `SimpleContext` descriptor for `ComposerState` (`gate: false`).
pub fn create_composer_state_context()
-> SimpleContext<ComposerPersistence, ComposerPersistenceProps> {
    create_simple_context(
        COMPOSER_STATE_CONTEXT_NAME,
        Some(false),
        ComposerPersistence::new,
    )
}

/// Resolves the active composer persistence handle, mirroring `useComposerState`.
pub fn use_composer_state(
    provider: Option<&ComposerPersistenceProvider>,
) -> Result<&ComposerPersistence> {
    let ctx = create_composer_state_context();
    ctx.require(provider.map(ComposerPersistenceProvider::state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::shell::tabs::tabs::DraftTab;

    fn text(value: &str) -> Prompt {
        vec![ContentPart::Text(TextPart {
            content: value.to_owned(),
            start: 0.0,
            end: value.len() as f64,
        })]
    }

    fn session_tab(server: &ServerKey, id: &str) -> Tab {
        Tab::Session(SessionTab {
            server: server.clone(),
            session_id: id.to_owned(),
            route_session_id: None,
            route_parent_id: None,
        })
    }

    fn draft_tab(server: &ServerKey, draft_id: &str) -> Tab {
        Tab::Draft(DraftTab {
            draft_id: draft_id.to_owned(),
            server: server.clone(),
            directory: "/repo".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        })
    }

    // 1:1 port of `packages/app/test-browser/prompt-scope.test.ts`
    #[test]
    fn selects_the_explicitly_scoped_session_tab_instead_of_the_active_tab() {
        let server = ServerKey::make("local");
        let tabs = vec![session_tab(&server, "A"), session_tab(&server, "B")];

        assert_eq!(
            select_prompt_tab(
                &tabs,
                &PromptScope::Scoped {
                    dir: "repo".to_owned(),
                    id: Some("B".to_owned()),
                },
                &server,
            ),
            Some(tabs[1].clone())
        );
    }

    #[test]
    fn select_prompt_tab_handles_drafts_workspace_scopes_and_synthesized_sessions() {
        let server = ServerKey::make("local");
        let draft = draft_tab(&server, "draft-1");
        let tabs = vec![draft.clone(), session_tab(&server, "A")];

        // Matching draft tab is returned.
        assert_eq!(
            select_prompt_tab(
                &tabs,
                &PromptScope::Draft {
                    draft_id: "draft-1".to_owned(),
                },
                &server,
            ),
            Some(draft)
        );

        // Missing draft tab returns None (falls back to LRU cache).
        assert_eq!(
            select_prompt_tab(
                &tabs,
                &PromptScope::Draft {
                    draft_id: "draft-missing".to_owned(),
                },
                &server,
            ),
            None
        );

        // Workspace scope (no session id) returns None.
        assert_eq!(
            select_prompt_tab(
                &tabs,
                &PromptScope::Scoped {
                    dir: "repo".to_owned(),
                    id: None,
                },
                &server,
            ),
            None
        );

        // Explicit session id not present in `tabs` synthesizes a session tab descriptor.
        assert_eq!(
            select_prompt_tab(
                &tabs,
                &PromptScope::Scoped {
                    dir: "repo".to_owned(),
                    id: Some("C".to_owned()),
                },
                &server,
            ),
            Some(session_tab(&server, "C"))
        );
    }

    #[test]
    fn resolves_context_routes_tab_state_and_persisted_prompts() {
        let err = use_composer_state(None).err().unwrap();
        assert_eq!(
            err.to_string(),
            "ComposerState context must be used within a context provider"
        );

        let kv = Arc::new(MemoryKvStorage::new());
        let host = Arc::new(PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: kv,
            draft_remove: None,
        });

        let server = ServerKey::make("http://localhost:4096");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        tabs.lock().unwrap().add_session_tab(SessionTab {
            server: server.clone(),
            session_id: "ses_1".to_owned(),
            route_session_id: None,
            route_parent_id: None,
        });

        let provider = ComposerPersistenceProvider::new(ComposerPersistenceProps {
            route: ComposerRouteContext {
                server_key_param: Some(base64_encode(server.as_str())),
                session_id: Some("ses_1".to_owned()),
                draft_id: None,
                directory: "/repo".to_owned(),
            },
            server: server.clone(),
            scope: ServerScope::local(),
            tabs: Arc::clone(&tabs),
            host: Some(Arc::clone(&host)),
            on_cache_dispose: None,
        });

        let composer = use_composer_state(Some(&provider)).unwrap();
        assert_eq!(composer.resolve_server_key().unwrap(), server);
        assert_eq!(
            composer.active_scope(),
            PromptScope::Scoped {
                dir: base64_encode("/repo"),
                id: Some("ses_1".to_owned()),
            }
        );

        composer.set(text("hello session"), Some(13.0), None);
        assert_eq!(composer.current(), text("hello session"));
        assert_eq!(composer.cursor(), Some(13.0));
        // Tab-owned session state lives in `tabs` memory, not in the fallback LRU cache.
        assert_eq!(composer.cache_len(), 0);

        // Switching route to a workspace scope (no session id) uses the fallback cache.
        composer.set_route(ComposerRouteContext {
            server_key_param: None,
            session_id: None,
            draft_id: None,
            directory: "/repo".to_owned(),
        });
        composer.set(text("workspace draft"), Some(15.0), None);
        assert_eq!(composer.current(), text("workspace draft"));
        assert_eq!(composer.cache_len(), 1);

        // Switching to draft route resolves PromptScope::Draft.
        composer.set_route(ComposerRouteContext {
            server_key_param: None,
            session_id: None,
            draft_id: Some("d-42".to_owned()),
            directory: "/repo".to_owned(),
        });
        assert_eq!(
            composer.active_scope(),
            PromptScope::Draft {
                draft_id: "d-42".to_owned(),
            }
        );
        composer.reset(None);
        assert_eq!(composer.cursor(), Some(0.0));
        assert_eq!(composer.cache_len(), 2);
    }

    #[test]
    fn enforces_lru_eviction_limit_and_disposes_entries_on_cleanup() {
        let disposed = Arc::new(Mutex::new(Vec::<String>::new()));
        let disposed_cb = Arc::clone(&disposed);

        let composer = ComposerPersistence::new(ComposerPersistenceProps {
            route: ComposerRouteContext {
                server_key_param: None,
                session_id: None,
                draft_id: None,
                directory: "/repo".to_owned(),
            },
            server: ServerKey::make("local"),
            scope: ServerScope::local(),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            host: None,
            on_cache_dispose: Some(Arc::new(move |key| {
                disposed_cb.lock().unwrap().push(key.to_owned());
            })),
        });

        for i in 0..MAX_PROMPT_SESSIONS {
            let scope = PromptScope::Scoped {
                dir: format!("dir-{i}"),
                id: None,
            };
            let _ = composer.capture(Some(&scope), None);
        }
        assert_eq!(composer.cache_len(), MAX_PROMPT_SESSIONS);
        assert!(disposed.lock().unwrap().is_empty());

        // Touch dir-0 so dir-1 becomes the least recently used entry.
        let _ = composer.capture(
            Some(&PromptScope::Scoped {
                dir: "dir-0".to_owned(),
                id: None,
            }),
            None,
        );

        // Adding a 21st workspace scope evicts dir-1 (not dir-0).
        let _ = composer.capture(
            Some(&PromptScope::Scoped {
                dir: "dir-20".to_owned(),
                id: None,
            }),
            None,
        );
        assert_eq!(composer.cache_len(), MAX_PROMPT_SESSIONS);
        assert_eq!(
            *disposed.lock().unwrap(),
            vec![format!("dir-1:{WORKSPACE_KEY}")]
        );

        // Explicit target scopes include the target server scope in their cache key.
        let remote_target = PromptTarget {
            server: None,
            scope: ServerScope::make("https://remote.example"),
        };
        let _ = composer.capture(
            Some(&PromptScope::Scoped {
                dir: "dir-0".to_owned(),
                id: None,
            }),
            Some(&remote_target),
        );
        assert_eq!(composer.cache_len(), MAX_PROMPT_SESSIONS);
        assert_eq!(
            disposed.lock().unwrap().last().map(String::as_str),
            Some("dir-2:__workspace__")
        );

        // Disposing clears all remaining cached entries.
        composer.dispose();
        assert_eq!(composer.cache_len(), 0);
        assert_eq!(disposed.lock().unwrap().len(), MAX_PROMPT_SESSIONS + 2);
    }
}
