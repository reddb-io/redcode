//! 1:1 port of `packages/app/src/composer/history/store.ts`.

use crate::composer::history::entry::{
    PromptHistoryComment, PromptHistoryStoredEntry, clone_prompt_history_comments,
    prepend_history_entry, remove_history_entry,
};
use crate::composer::prompt_parts::clone_prompt;
pub use crate::composer::schema::{ComposerMode, PromptHistoryState};
use crate::composer::state::Prompt;
use crate::runtime::persistence::storage::{
    Persist, PersistTarget, PersistedSyncStorage, PersistencePlatformHost, SyncStorage, persisted,
};
use serde_json::Value;
use std::sync::{Arc, Mutex};

pub const NORMAL_HISTORY_KEY: &str = "prompt-history";
pub const SHELL_HISTORY_KEY: &str = "prompt-history-shell";

/// Builds the persisted storage target for a composer history channel.
pub fn history_target(mode: ComposerMode) -> PersistTarget {
    match mode {
        ComposerMode::Normal => Persist::prompt(Persist::global(NORMAL_HISTORY_KEY)),
        ComposerMode::Shell => Persist::prompt(Persist::global(SHELL_HISTORY_KEY)),
    }
}

struct PersistedBacking {
    key: String,
    storage: PersistedSyncStorage,
}

enum PendingHistoryOp {
    Add {
        prompt: Prompt,
        comments: Vec<PromptHistoryComment>,
    },
    Remove {
        prompt: Prompt,
        comments: Vec<PromptHistoryComment>,
    },
}

struct HistoryChannel {
    state: PromptHistoryState,
    ready: bool,
    backing: Option<PersistedBacking>,
    pending: Vec<PendingHistoryOp>,
}

impl HistoryChannel {
    fn open(target: PersistTarget, host: Option<&PersistencePlatformHost>, ready: bool) -> Self {
        let Some(host) = host else {
            return Self {
                state: PromptHistoryState::default(),
                ready,
                backing: None,
                pending: Vec::new(),
            };
        };

        let Ok((resolved, storage)) = persisted(target, host, |raw| {
            let parsed: Value = serde_json::from_str(raw).ok()?;
            let decoded = PromptHistoryState::decode_persisted(&parsed);
            serde_json::to_string(&decoded).ok()
        }) else {
            return Self {
                state: PromptHistoryState::default(),
                ready,
                backing: None,
                pending: Vec::new(),
            };
        };

        let state = if ready {
            storage
                .get_item(&resolved.key)
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .map(|val| PromptHistoryState::decode_persisted(&val))
                .unwrap_or_default()
        } else {
            PromptHistoryState::default()
        };

        let key = resolved.key;
        Self {
            state,
            ready,
            backing: Some(PersistedBacking { key, storage }),
            pending: Vec::new(),
        }
    }

    fn save(&self) {
        if let Some(ref backing) = self.backing
            && let Ok(serialized) = serde_json::to_string(&self.state)
        {
            backing.storage.set_item(&backing.key, &serialized);
        }
    }

    fn apply_add(&mut self, prompt: &Prompt, comments: &[PromptHistoryComment]) {
        let next = prepend_history_entry(&self.state.entries, prompt, comments);
        if next == self.state.entries {
            return;
        }
        self.state.entries = next;
        self.save();
    }

    fn apply_remove(&mut self, prompt: &Prompt, comments: &[PromptHistoryComment]) {
        let next = remove_history_entry(&self.state.entries, prompt, comments);
        if next == self.state.entries {
            return;
        }
        self.state.entries = next;
        self.save();
    }

    fn add(&mut self, prompt: &Prompt, comments: &[PromptHistoryComment]) {
        if !self.ready {
            self.pending.push(PendingHistoryOp::Add {
                prompt: clone_prompt(prompt),
                comments: clone_prompt_history_comments(comments),
            });
            return;
        }
        self.apply_add(prompt, comments);
    }

    fn remove(&mut self, prompt: &Prompt, comments: &[PromptHistoryComment]) {
        if !self.ready {
            self.pending.push(PendingHistoryOp::Remove {
                prompt: clone_prompt(prompt),
                comments: clone_prompt_history_comments(comments),
            });
            return;
        }
        self.apply_remove(prompt, comments);
    }

    fn hydrate(&mut self, loaded: PromptHistoryState) {
        self.state = loaded;
        self.ready = true;
        let queued = std::mem::take(&mut self.pending);
        if queued.is_empty() {
            return;
        }
        for op in queued {
            match op {
                PendingHistoryOp::Add { prompt, comments } => {
                    self.apply_add(&prompt, &comments);
                }
                PendingHistoryOp::Remove { prompt, comments } => {
                    self.apply_remove(&prompt, &comments);
                }
            }
        }
    }
}

struct ComposerHistoryInner {
    normal: HistoryChannel,
    shell: HistoryChannel,
}

impl ComposerHistoryInner {
    fn channel(&self, mode: ComposerMode) -> &HistoryChannel {
        match mode {
            ComposerMode::Normal => &self.normal,
            ComposerMode::Shell => &self.shell,
        }
    }

    fn channel_mut(&mut self, mode: ComposerMode) -> &mut HistoryChannel {
        match mode {
            ComposerMode::Normal => &mut self.normal,
            ComposerMode::Shell => &mut self.shell,
        }
    }
}

/// Dual-channel (normal & shell) persisted composer history store mirroring `ComposerHistoryStore`.
#[derive(Clone)]
pub struct ComposerHistoryStore {
    inner: Arc<Mutex<ComposerHistoryInner>>,
}

impl ComposerHistoryStore {
    fn open(host: Option<&PersistencePlatformHost>, ready: bool) -> Self {
        let normal = HistoryChannel::open(history_target(ComposerMode::Normal), host, ready);
        let shell = HistoryChannel::open(history_target(ComposerMode::Shell), host, ready);
        Self {
            inner: Arc::new(Mutex::new(ComposerHistoryInner { normal, shell })),
        }
    }

    pub fn target(mode: ComposerMode) -> PersistTarget {
        history_target(mode)
    }

    pub fn is_ready(&self, mode: ComposerMode) -> bool {
        self.inner.lock().unwrap().channel(mode).ready
    }

    pub fn entries(&self, mode: ComposerMode) -> Vec<PromptHistoryStoredEntry> {
        self.inner
            .lock()
            .unwrap()
            .channel(mode)
            .state
            .entries
            .clone()
    }

    pub fn add(&self, prompt: &Prompt, mode: ComposerMode, comments: &[PromptHistoryComment]) {
        self.inner
            .lock()
            .unwrap()
            .channel_mut(mode)
            .add(prompt, comments);
    }

    pub fn remove(&self, prompt: &Prompt, mode: ComposerMode, comments: &[PromptHistoryComment]) {
        self.inner
            .lock()
            .unwrap()
            .channel_mut(mode)
            .remove(prompt, comments);
    }

    /// Completes async hydration for `mode`, applying any mutations queued while pending.
    pub fn hydrate(&self, mode: ComposerMode, loaded: PromptHistoryState) {
        self.inner
            .lock()
            .unwrap()
            .channel_mut(mode)
            .hydrate(loaded);
    }
}

/// Creates a synchronously hydrated composer history store (`createComposerHistory`).
pub fn create_composer_history(host: Option<&PersistencePlatformHost>) -> ComposerHistoryStore {
    ComposerHistoryStore::open(host, true)
}

/// Creates a composer history store whose channels start pending until [`ComposerHistoryStore::hydrate`]
/// resolves, mirroring async draft-store initialization where `add`/`remove` clone and queue mutations.
pub fn create_deferred_composer_history(
    host: Option<&PersistencePlatformHost>,
) -> ComposerHistoryStore {
    ComposerHistoryStore::open(host, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{CommentOrigin, ContentPart, PromptHistoryEntry, TextPart};
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::workspaces::files::model::SelectedLineRange;

    fn text(value: &str) -> Prompt {
        vec![ContentPart::Text(TextPart {
            content: value.to_owned(),
            start: 0.0,
            end: value.len() as f64,
        })]
    }

    fn comment(id: &str, value: &str) -> PromptHistoryComment {
        PromptHistoryComment {
            id: id.to_owned(),
            path: "src/lib.rs".to_owned(),
            selection: SelectedLineRange {
                start: 1.0,
                end: 2.0,
                side: None,
                end_side: None,
            },
            comment: value.to_owned(),
            time: 1.0,
            origin: Some(CommentOrigin::File),
            preview: Some("fn main() {}".to_owned()),
        }
    }

    fn test_host() -> (Arc<MemoryKvStorage>, PersistencePlatformHost) {
        let kv = Arc::new(MemoryKvStorage::new());
        let host = PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: Arc::clone(&kv) as _,
            draft_remove: None,
        };
        (kv, host)
    }

    #[test]
    fn targets_prompt_global_storage_for_normal_and_shell_modes() {
        let normal = history_target(ComposerMode::Normal);
        assert!(normal.draft);
        assert_eq!(normal.key, "prompt-history");
        assert_eq!(normal.storage.as_deref(), Some("opencode.global.dat"));

        let shell = history_target(ComposerMode::Shell);
        assert!(shell.draft);
        assert_eq!(shell.key, "prompt-history-shell");
        assert_eq!(shell.storage.as_deref(), Some("opencode.global.dat"));
    }

    #[test]
    fn keeps_normal_and_shell_channels_independent_and_persists_across_reloads() {
        let (_kv, host) = test_host();
        let store = create_composer_history(Some(&host));

        store.add(&text("normal one"), ComposerMode::Normal, &[]);
        store.add(&text("normal two"), ComposerMode::Normal, &[comment("c1", "note")]);
        store.add(&text("ls -la"), ComposerMode::Shell, &[]);

        // Deduplicates consecutive identical entries.
        store.add(&text("ls -la"), ComposerMode::Shell, &[]);
        assert_eq!(store.entries(ComposerMode::Normal).len(), 2);
        assert_eq!(store.entries(ComposerMode::Shell).len(), 1);

        // Reloads persisted state from storage.
        let reloaded = create_composer_history(Some(&host));
        assert_eq!(
            reloaded.entries(ComposerMode::Normal),
            store.entries(ComposerMode::Normal)
        );
        assert_eq!(
            reloaded.entries(ComposerMode::Shell),
            store.entries(ComposerMode::Shell)
        );

        // Removing a failed prompt drops it from the targeted mode and persists the change.
        reloaded.remove(
            &text("normal two"),
            ComposerMode::Normal,
            &[comment("c1", "note")],
        );
        assert_eq!(reloaded.entries(ComposerMode::Normal).len(), 1);
        assert_eq!(reloaded.entries(ComposerMode::Shell).len(), 1);

        let reloaded_again = create_composer_history(Some(&host));
        assert_eq!(reloaded_again.entries(ComposerMode::Normal).len(), 1);
        assert_eq!(
            reloaded_again.entries(ComposerMode::Normal)[0].prompt,
            text("normal one")
        );
    }

    #[test]
    fn queues_and_isolates_mutations_until_async_hydration_finishes() {
        let (_kv, host) = test_host();
        let store = create_deferred_composer_history(Some(&host));
        assert!(!store.is_ready(ComposerMode::Normal));
        assert!(!store.is_ready(ComposerMode::Shell));

        let mut prompt = text("queued prompt");
        let mut comments = vec![comment("c1", "before mutation")];

        store.add(&prompt, ComposerMode::Normal, &comments);
        store.add(&text("queued shell"), ComposerMode::Shell, &[]);
        store.remove(&text("to be removed"), ComposerMode::Normal, &[]);

        // Mutating caller buffers after queuing must not alter the cloned pending operations.
        if let ContentPart::Text(part) = &mut prompt[0] {
            part.content = "mutated".to_owned();
        }
        comments[0].comment = "mutated".to_owned();

        // Nothing is visible before hydration completes.
        assert!(store.entries(ComposerMode::Normal).is_empty());

        store.hydrate(
            ComposerMode::Normal,
            PromptHistoryState {
                entries: vec![
                    PromptHistoryEntry {
                        prompt: text("to be removed"),
                        comments: Vec::new(),
                    },
                    PromptHistoryEntry {
                        prompt: text("earlier"),
                        comments: Vec::new(),
                    },
                ],
            },
        );

        assert!(store.is_ready(ComposerMode::Normal));
        assert!(!store.is_ready(ComposerMode::Shell));

        let entries = store.entries(ComposerMode::Normal);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].prompt, text("queued prompt"));
        assert_eq!(entries[0].comments[0].comment, "before mutation");
        assert_eq!(entries[1].prompt, text("earlier"));

        store.hydrate(ComposerMode::Shell, PromptHistoryState::default());
        assert!(store.is_ready(ComposerMode::Shell));
        assert_eq!(store.entries(ComposerMode::Shell).len(), 1);
        assert_eq!(
            store.entries(ComposerMode::Shell)[0].prompt,
            text("queued shell")
        );
    }
}
