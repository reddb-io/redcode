//! 1:1 port of `packages/app/src/composer/state.ts`.

use crate::composer::prompt_parts::clone_prompt;
pub use crate::composer::schema::{
    AgentPart, ComposerContext, ComposerMode, ComposerStore, ContentPart, ContextEntry,
    ContextItem, FileAttachmentPart, FileContextItem, ImageAttachmentPart, NoteComment,
    NoteContextItem, PathAttachmentPart, Prompt, PromptModel, RetryState, SkillPart, TextPart,
    context_item_key, default_prompt,
};
use crate::runtime::persistence::storage::{
    Persist, PersistTarget, PersistedSyncStorage, PersistencePlatformHost, SyncStorage, persisted,
};
use crate::runtime::server::scope::ServerScope;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptScope {
    Draft {
        draft_id: String,
    },
    Scoped {
        dir: String,
        id: Option<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitialPrompt {
    pub prompt: Option<String>,
    pub model: Option<PromptModel>,
}

/// Partial edit payload for [`ComposerState::context_update_comment`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentUpdate {
    pub comment: Option<String>,
    pub preview: Option<String>,
}

pub fn is_comment_item(item: &ContextItem) -> bool {
    match item {
        ContextItem::File(file) => file
            .comment
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty()),
        ContextItem::Note(note) => !note.comment.trim().is_empty(),
    }
}

pub fn is_comment_entry(entry: &ContextEntry) -> bool {
    match entry {
        ContextEntry::File { item, .. } => item
            .comment
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty()),
        ContextEntry::Note { item, .. } => !item.comment.trim().is_empty(),
    }
}

fn entry_key(entry: &ContextEntry) -> &str {
    match entry {
        ContextEntry::File { key, .. } | ContextEntry::Note { key, .. } => key,
    }
}

fn entry_comment_id(entry: &ContextEntry) -> Option<&str> {
    match entry {
        ContextEntry::File { item, .. } => item.comment_id.as_deref(),
        ContextEntry::Note { item, .. } => Some(item.comment_id.as_str()),
    }
}

fn into_context_entry(item: ContextItem, key: String) -> ContextEntry {
    match item {
        ContextItem::File(file) => ContextEntry::File { item: file, key },
        ContextItem::Note(note) => ContextEntry::Note { item: note, key },
    }
}

/// Builds the persistence target for a composer scope, matching `composerTarget` in `state.ts`.
pub fn composer_target(server_scope: &ServerScope, scope: &PromptScope) -> PersistTarget {
    match scope {
        PromptScope::Draft { draft_id } => Persist::prompt(Persist::draft(draft_id, "prompt")),
        PromptScope::Scoped { dir, id } => {
            let mut target = Persist::server_scoped(server_scope, dir, id.as_deref(), "prompt");
            if server_scope.as_str() == ServerScope::LOCAL {
                let suffix = match id.as_deref().filter(|s| !s.is_empty()) {
                    Some(session_id) => format!("/{session_id}"),
                    None => String::new(),
                };
                target.previous_key = Some(format!("{dir}/prompt{suffix}.v2"));
            }
            Persist::prompt(target)
        }
    }
}

/// Constructs an initial [`ComposerStore`] matching `initialComposerStore` in `state.ts`.
pub fn initial_composer_store(initial: Option<&InitialPrompt>) -> ComposerStore {
    let text = initial.and_then(|i| i.prompt.as_deref());
    let (prompt, cursor) = match text {
        None => (default_prompt(), None),
        Some(content) => {
            let len = content.encode_utf16().count() as f64;
            (
                vec![ContentPart::Text(TextPart {
                    content: content.to_owned(),
                    start: 0.0,
                    end: len,
                })],
                Some(len),
            )
        }
    };
    ComposerStore {
        prompt,
        cursor,
        model: initial.and_then(|i| i.model.clone()),
        mode: None,
        retry: None,
        context: ComposerContext { items: Vec::new() },
    }
}

struct PersistedBacking {
    key: String,
    storage: PersistedSyncStorage,
}

struct ComposerStateInner {
    store: ComposerStore,
    ready: bool,
    target: Option<PersistTarget>,
    backing: Option<PersistedBacking>,
}

impl ComposerStateInner {
    fn save(&self) {
        if let Some(ref backing) = self.backing
            && let Ok(serialized) = serde_json::to_string(&self.store)
        {
            backing.storage.set_item(&backing.key, &serialized);
        }
    }

    fn clear_retry(&mut self) {
        if self.store.retry.is_some() {
            self.store.retry = None;
        }
    }
}

/// Stateful composer draft store mirroring `ReturnType<typeof createComposerState>`.
#[derive(Clone)]
pub struct ComposerState {
    inner: Arc<Mutex<ComposerStateInner>>,
}

impl ComposerState {
    fn from_store(
        store: ComposerStore,
        ready: bool,
        target: Option<PersistTarget>,
        backing: Option<PersistedBacking>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ComposerStateInner {
                store,
                ready,
                target,
                backing,
            })),
        }
    }

    pub fn ready(&self) -> bool {
        self.inner.lock().unwrap().ready
    }

    pub fn target(&self) -> Option<PersistTarget> {
        self.inner.lock().unwrap().target.clone()
    }

    pub fn store_snapshot(&self) -> ComposerStore {
        self.inner.lock().unwrap().store.clone()
    }

    pub fn with_store<R>(&self, f: impl FnOnce(&ComposerStore) -> R) -> R {
        let guard = self.inner.lock().unwrap();
        f(&guard.store)
    }

    pub fn update_store(&self, f: impl FnOnce(&mut ComposerStore)) {
        let mut guard = self.inner.lock().unwrap();
        f(&mut guard.store);
        guard.save();
    }

    pub fn current(&self) -> Prompt {
        self.inner.lock().unwrap().store.prompt.clone()
    }

    pub fn cursor(&self) -> Option<f64> {
        self.inner.lock().unwrap().store.cursor
    }

    pub fn model_current(&self) -> Option<PromptModel> {
        self.inner.lock().unwrap().store.model.clone()
    }

    pub fn model_set(&self, model: Option<PromptModel>) {
        let mut guard = self.inner.lock().unwrap();
        guard.store.model = model;
        guard.clear_retry();
        guard.save();
    }

    pub fn mode_current(&self) -> ComposerMode {
        self.inner
            .lock()
            .unwrap()
            .store
            .mode
            .unwrap_or(ComposerMode::Normal)
    }

    pub fn mode_set(&self, mode: ComposerMode) {
        let mut guard = self.inner.lock().unwrap();
        if guard.store.mode == Some(mode) && guard.store.retry.is_none() {
            return;
        }
        guard.store.mode = Some(mode);
        guard.store.retry = None;
        guard.save();
    }

    pub fn retry_current(&self) -> Option<RetryState> {
        self.inner.lock().unwrap().store.retry.clone()
    }

    pub fn retry_set(&self, retry: RetryState) {
        let mut guard = self.inner.lock().unwrap();
        guard.store.retry = Some(retry);
        guard.save();
    }

    pub fn context_items(&self) -> Vec<ContextEntry> {
        self.inner.lock().unwrap().store.context.items.clone()
    }

    pub fn context_add(&self, item: ContextItem) {
        let key = context_item_key(&item);
        let mut guard = self.inner.lock().unwrap();
        if guard
            .store
            .context
            .items
            .iter()
            .any(|x| entry_key(x) == key)
        {
            return;
        }
        guard
            .store
            .context
            .items
            .push(into_context_entry(item, key));
        guard.clear_retry();
        guard.save();
    }

    pub fn context_remove(&self, key: &str) {
        let mut guard = self.inner.lock().unwrap();
        guard
            .store
            .context
            .items
            .retain(|item| entry_key(item) != key);
        guard.clear_retry();
        guard.save();
    }

    /// Removes the file comment or note with this `comment_id`.
    pub fn context_remove_comment(&self, comment_id: &str) {
        let mut guard = self.inner.lock().unwrap();
        guard
            .store
            .context
            .items
            .retain(|item| entry_comment_id(item) != Some(comment_id));
        guard.clear_retry();
        guard.save();
    }

    /// Edits the file comment or note with this `comment_id`; only file comments carry a preview.
    pub fn context_update_comment(&self, comment_id: &str, next: CommentUpdate) {
        let mut guard = self.inner.lock().unwrap();
        for entry in &mut guard.store.context.items {
            if entry_comment_id(entry) != Some(comment_id) {
                continue;
            }
            match entry {
                ContextEntry::File { item, key } => {
                    if let Some(ref comment) = next.comment {
                        item.comment = Some(comment.clone());
                    }
                    if let Some(ref preview) = next.preview {
                        item.preview = Some(preview.clone());
                    }
                    *key = context_item_key(&ContextItem::File(item.clone()));
                }
                ContextEntry::Note { item, key } => {
                    if let Some(ref comment) = next.comment {
                        item.comment = comment.clone();
                    }
                    *key = context_item_key(&ContextItem::Note(item.clone()));
                }
            }
        }
        guard.clear_retry();
        guard.save();
    }

    /// Replaces every item, as restoring a sent prompt replaces the whole draft.
    pub fn context_replace(&self, items: Vec<ContextItem>) {
        let mut order: Vec<String> = Vec::with_capacity(items.len());
        let mut by_key: HashMap<String, ContextItem> = HashMap::with_capacity(items.len());
        for item in items {
            let key = context_item_key(&item);
            if !by_key.contains_key(&key) {
                order.push(key.clone());
            }
            by_key.insert(key, item);
        }
        let next_items: Vec<ContextEntry> = order
            .into_iter()
            .filter_map(|key| {
                let item = by_key.remove(&key)?;
                Some(into_context_entry(item, key))
            })
            .collect();

        let mut guard = self.inner.lock().unwrap();
        guard.store.context.items = next_items;
        guard.clear_retry();
        guard.save();
    }

    pub fn context_replace_comments(&self, items: Vec<ContextItem>) {
        let mut guard = self.inner.lock().unwrap();
        guard
            .store
            .context
            .items
            .retain(|item| !is_comment_entry(item));
        for item in items {
            let key = context_item_key(&item);
            guard
                .store
                .context
                .items
                .push(into_context_entry(item, key));
        }
        guard.clear_retry();
        guard.save();
    }

    pub fn set(&self, prompt: Prompt, cursor_position: Option<f64>) {
        let mut guard = self.inner.lock().unwrap();
        guard.store.prompt = clone_prompt(&prompt);
        guard.store.retry = None;
        // An omitted cursor keeps the current one.
        if let Some(cursor) = cursor_position {
            guard.store.cursor = Some(cursor);
        }
        guard.save();
    }

    pub fn reset(&self) {
        let mut guard = self.inner.lock().unwrap();
        guard.store.prompt = default_prompt();
        guard.store.cursor = Some(0.0);
        guard.store.retry = None;
        guard.save();
    }

    pub fn capture(&self) -> Self {
        self.clone()
    }
}

fn create_persisted_composer(
    target: PersistTarget,
    initial: Option<&InitialPrompt>,
    host: Option<&PersistencePlatformHost>,
) -> ComposerState {
    let default_store = initial_composer_store(initial);
    let Some(host) = host else {
        return ComposerState::from_store(default_store, true, Some(target), None);
    };

    let Ok((resolved, storage)) = persisted(target.clone(), host, |raw| {
        let parsed: Value = serde_json::from_str(raw).ok()?;
        let decoded = ComposerStore::decode_persisted(&parsed);
        serde_json::to_string(&decoded).ok()
    }) else {
        return ComposerState::from_store(default_store, true, Some(target), None);
    };

    let hydrated = storage
        .get_item(&resolved.key)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .map(|val| ComposerStore::decode_persisted(&val))
        .unwrap_or(default_store);

    let key = resolved.key.clone();
    ComposerState::from_store(
        hydrated,
        true,
        Some(resolved),
        Some(PersistedBacking { key, storage }),
    )
}

pub fn create_composer_state(
    server_scope: &ServerScope,
    scope: &PromptScope,
    initial: Option<&InitialPrompt>,
    host: Option<&PersistencePlatformHost>,
) -> ComposerState {
    create_persisted_composer(composer_target(server_scope, scope), initial, host)
}

pub fn create_draft_composer_state(
    draft_id: &str,
    initial: Option<&InitialPrompt>,
    host: Option<&PersistencePlatformHost>,
) -> ComposerState {
    create_persisted_composer(Persist::prompt(Persist::draft(draft_id, "prompt")), initial, host)
}

pub fn create_memory_composer_state(initial: Option<&InitialPrompt>) -> ComposerState {
    ComposerState::from_store(initial_composer_store(initial), true, None, None)
}

pub type ComposerStateAccessor = Arc<dyn Fn() -> ComposerState + Send + Sync>;

/// Delegating ready handle mirroring `createComposerReady`.
#[derive(Clone)]
pub struct ComposerReady {
    session: ComposerStateAccessor,
}

impl ComposerReady {
    pub fn is_ready(&self) -> bool {
        (self.session)().ready()
    }

    pub async fn promise(&self) -> bool {
        (self.session)().ready()
    }
}

pub fn create_composer_ready(session: ComposerStateAccessor) -> ComposerReady {
    ComposerReady { session }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::schema::session_message;

    fn sample_retry() -> RetryState {
        RetryState {
            id: session_message::ID::make("msg_1"),
            agent: "build".to_owned(),
            provider_id: "anthropic".to_owned(),
            model_id: "claude-4".to_owned(),
            variant: None,
        }
    }

    fn file_comment(path: &str, comment_id: &str, comment: &str) -> ContextItem {
        ContextItem::File(FileContextItem {
            path: path.to_owned(),
            selection: None,
            comment: Some(comment.to_owned()),
            comment_id: Some(comment_id.to_owned()),
            comment_origin: None,
            preview: Some("old preview".to_owned()),
            name: None,
            description: None,
        })
    }

    fn note_comment(comment_id: &str, comment: &str) -> ContextItem {
        ContextItem::Note(NoteContextItem {
            origin: "browser".to_owned(),
            label: "button".to_owned(),
            icon: "select-element".to_owned(),
            subject: "the button".to_owned(),
            href: None,
            live: None,
            comment: comment.to_owned(),
            comment_id: comment_id.to_owned(),
        })
    }

    #[test]
    fn builds_local_previous_key_and_omits_it_for_remote_or_draft_scopes() {
        let local_workspace = composer_target(
            &ServerScope::local(),
            &PromptScope::Scoped {
                dir: "/repo".to_owned(),
                id: None,
            },
        );
        assert!(local_workspace.draft);
        assert_eq!(
            local_workspace.previous_key.as_deref(),
            Some("/repo/prompt.v2")
        );

        let local_session = composer_target(
            &ServerScope::local(),
            &PromptScope::Scoped {
                dir: "/repo".to_owned(),
                id: Some("ses_1".to_owned()),
            },
        );
        assert_eq!(
            local_session.previous_key.as_deref(),
            Some("/repo/prompt/ses_1.v2")
        );

        let remote_session = composer_target(
            &ServerScope::make("https://remote.example"),
            &PromptScope::Scoped {
                dir: "/repo".to_owned(),
                id: Some("ses_1".to_owned()),
            },
        );
        assert_eq!(remote_session.previous_key, None);

        let draft = composer_target(
            &ServerScope::local(),
            &PromptScope::Draft {
                draft_id: "draft-1".to_owned(),
            },
        );
        assert!(draft.draft);
        assert_eq!(draft.key, "draft:prompt");
        assert_eq!(draft.previous_key, None);
    }

    #[test]
    fn memory_state_manages_prompt_cursor_mode_retry_and_context_comments() {
        let state = create_memory_composer_state(Some(&InitialPrompt {
            prompt: Some("hello".to_owned()),
            model: Some(PromptModel {
                provider_id: "anthropic".to_owned(),
                model_id: "claude".to_owned(),
                connection: None,
                variant: None,
            }),
        }));
        assert!(state.ready());
        assert_eq!(state.cursor(), Some(5.0));
        assert_eq!(state.mode_current(), ComposerMode::Normal);

        // Omitting cursor preserves the existing cursor position.
        state.retry_set(sample_retry());
        state.set(
            vec![ContentPart::Text(TextPart {
                content: "world".to_owned(),
                start: 0.0,
                end: 5.0,
            })],
            None,
        );
        assert_eq!(state.cursor(), Some(5.0));
        assert_eq!(state.retry_current(), None);

        // Mode change clears retry; redundant mode set with no retry is a no-op.
        state.retry_set(sample_retry());
        state.mode_set(ComposerMode::Shell);
        assert_eq!(state.mode_current(), ComposerMode::Shell);
        assert_eq!(state.retry_current(), None);
        state.mode_set(ComposerMode::Shell);
        assert_eq!(state.mode_current(), ComposerMode::Shell);

        // Context add/dedup/update/remove/replaceComments.
        let plain_file = ContextItem::File(FileContextItem {
            path: "src/lib.rs".to_owned(),
            selection: None,
            comment: None,
            comment_id: None,
            comment_origin: None,
            preview: None,
            name: None,
            description: None,
        });
        assert!(!is_comment_item(&plain_file));
        let fc = file_comment("src/app.ts", "c1", "fix me");
        let nc = note_comment("c2", "check style");
        assert!(is_comment_item(&fc));
        assert!(is_comment_item(&nc));

        state.context_add(plain_file.clone());
        state.context_add(plain_file.clone());
        assert_eq!(state.context_items().len(), 1);
        state.context_add(fc);
        state.context_add(nc);
        assert_eq!(state.context_items().len(), 3);

        // Updating a file comment updates comment & preview; updating a note ignores preview.
        state.context_update_comment(
            "c1",
            CommentUpdate {
                comment: Some("updated".to_owned()),
                preview: Some("new preview".to_owned()),
            },
        );
        state.context_update_comment(
            "c2",
            CommentUpdate {
                comment: Some("updated note".to_owned()),
                preview: Some("ignored".to_owned()),
            },
        );
        let items = state.context_items();
        assert!(matches!(
            &items[1],
            ContextEntry::File { item, .. }
                if item.comment.as_deref() == Some("updated")
                && item.preview.as_deref() == Some("new preview")
        ));
        assert!(matches!(
            &items[2],
            ContextEntry::Note { item, .. } if item.comment == "updated note"
        ));

        // replace_comments keeps non-comment files and swaps all comment entries.
        state.context_replace_comments(vec![note_comment("c3", "fresh")]);
        assert_eq!(state.context_items().len(), 2);
        assert!(!is_comment_entry(&state.context_items()[0]));
        assert!(is_comment_entry(&state.context_items()[1]));

        state.context_remove_comment("c3");
        assert_eq!(state.context_items().len(), 1);

        // replace deduplicates by key.
        state.context_replace(vec![plain_file.clone(), plain_file]);
        assert_eq!(state.context_items().len(), 1);

        state.reset();
        assert_eq!(state.cursor(), Some(0.0));
        assert!(matches!(
            &state.current()[0],
            ContentPart::Text(t) if t.content.is_empty()
        ));
    }

    #[tokio::test]
    async fn persists_and_rehydrates_draft_state_and_exposes_ready_accessor() {
        let kv = Arc::new(MemoryKvStorage::new());
        let host = PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: kv,
            draft_remove: None,
        };

        let first = create_draft_composer_state("draft-abc", None, Some(&host));
        first.set(
            vec![ContentPart::Text(TextPart {
                content: "saved draft".to_owned(),
                start: 0.0,
                end: 11.0,
            })],
            Some(11.0),
        );

        let restored = create_draft_composer_state("draft-abc", None, Some(&host));
        assert!(matches!(
            &restored.current()[0],
            ContentPart::Text(t) if t.content == "saved draft"
        ));
        assert_eq!(restored.cursor(), Some(11.0));

        let ready = create_composer_ready(Arc::new(move || restored.clone()));
        assert!(ready.is_ready());
        assert!(ready.promise().await);
    }
}
