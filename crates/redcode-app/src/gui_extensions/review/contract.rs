//! 1:1 port of `packages/gui-extensions/src/review/contract.ts`.

use super::contributions::FileDiffInfo;
use crate::gui_extensions::sdk::SessionScreen;
use crate::gui_extensions::sdk::context::SessionRef;
use crate::gui_extensions::sdk::core::{Cleanup, Contract};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// Contract identifier for [`Changes`] (`Contract.define<Changes, "review.changes">("review.changes")`).
pub const CHANGES_CONTRACT_ID: &str = "review.changes";

/// Kind of change applied to a file or aggregated across a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Add,
    Del,
    Mix,
}

/// Options accepted by [`Changes::open`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangesOpenOptions {
    /// Scopes the review panel to those paths (absolute, or relative to the session's worktree)
    /// and opens the first one that has changes; the panel offers "Show all" to leave the scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    /// Also selects the review tab on wide screens; defaults to `false`, preserving the selected side tab.
    #[serde(default)]
    pub select: bool,
}

/// View demand passed to [`Changes::watch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangesWatchSource {
    /// Persistent change list: opening the side region refreshes the changes it shows.
    Tree,
    /// File markers demand.
    Files,
    /// Loads `Changes::details(session)`.
    Details,
}

/// Listener registered with [`Changes::on_reveal`].
pub type RevealListener = Arc<dyn Fn() + Send + Sync>;

/// The routed session's changes as the review panel shows them. Empty for other sessions.
///
/// The review extension provides this. The session details' changes row reads the same data.
pub trait Changes: Send + Sync {
    /// The current review mode's diffs, empty until they load. Reactive.
    fn diffs(&self, session: &SessionRef) -> Vec<FileDiffInfo>;

    /// `false` while the current mode's diffs load.
    fn ready(&self, session: &SessionRef) -> bool;

    /// The change kind of each changed file and each of its directories, keyed by normalized path.
    fn kinds(&self, session: &SessionRef) -> HashMap<String, ChangeKind>;

    /// The file the review panel shows.
    fn active(&self, session: &SessionRef) -> Option<String>;

    /// The session directory's uncommitted changes, independent of the review mode (the session
    /// details' changes row). Loads only while a `details` watch holds; `None` until loaded,
    /// empty when the load fails.
    fn details(&self, session: &SessionRef) -> Option<Vec<FileDiffInfo>>;

    /// Opens the side region and shows `path` in the review panel.
    fn focus(&self, session: &SessionRef, path: &str);

    /// Shows the changes: opens the side region, or on narrow screens switches to the Changes view.
    fn open(&self, session: &SessionRef, options: Option<ChangesOpenOptions>);

    /// Keeps the changes of the view the caller renders loaded while it shows them, across the
    /// view's session switches.
    fn watch(&self, screen: &SessionScreen, source: ChangesWatchSource) -> Cleanup;

    /// Runs when review reveals a change (e.g. from a composer comment), so change lists can show theirs.
    fn on_reveal(&self, listener: RevealListener) -> Cleanup;
}

/// Typed contract token matching `export const Changes = Contract.define<Changes, "review.changes">("review.changes")`.
pub static CHANGES_CONTRACT: LazyLock<Contract<Arc<dyn Changes>>> =
    LazyLock::new(|| Contract::define(CHANGES_CONTRACT_ID));

/// Returns the typed [`Contract`] token for [`Changes`].
pub fn changes_contract() -> Contract<Arc<dyn Changes>> {
    CHANGES_CONTRACT.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::review::kinds::review_diff_kinds;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockChanges {
        session_key: String,
        diffs: Vec<FileDiffInfo>,
        active: Mutex<Option<String>>,
        watches: Arc<Mutex<Vec<ChangesWatchSource>>>,
        reveal_listeners: Arc<Mutex<Vec<(usize, RevealListener)>>>,
        next_listener_id: AtomicUsize,
        opened: Mutex<Vec<(String, Option<ChangesOpenOptions>)>>,
    }

    impl MockChanges {
        fn trigger_reveal(&self) {
            let listeners: Vec<RevealListener> = self
                .reveal_listeners
                .lock()
                .unwrap()
                .iter()
                .map(|(_, cb)| Arc::clone(cb))
                .collect();
            for cb in listeners {
                cb();
            }
        }
    }

    impl Changes for MockChanges {
        fn diffs(&self, session: &SessionRef) -> Vec<FileDiffInfo> {
            if session.key == self.session_key {
                self.diffs.clone()
            } else {
                Vec::new()
            }
        }

        fn ready(&self, session: &SessionRef) -> bool {
            session.key == self.session_key
        }

        fn kinds(&self, session: &SessionRef) -> HashMap<String, ChangeKind> {
            review_diff_kinds(&self.diffs(session))
        }

        fn active(&self, session: &SessionRef) -> Option<String> {
            if session.key == self.session_key {
                self.active.lock().unwrap().clone()
            } else {
                None
            }
        }

        fn details(&self, session: &SessionRef) -> Option<Vec<FileDiffInfo>> {
            let has_details_watch = self
                .watches
                .lock()
                .unwrap()
                .contains(&ChangesWatchSource::Details);
            if session.key == self.session_key && has_details_watch {
                Some(self.diffs.clone())
            } else {
                None
            }
        }

        fn focus(&self, session: &SessionRef, path: &str) {
            if session.key == self.session_key {
                *self.active.lock().unwrap() = Some(path.to_owned());
            }
        }

        fn open(&self, session: &SessionRef, options: Option<ChangesOpenOptions>) {
            self.opened
                .lock()
                .unwrap()
                .push((session.key.clone(), options));
        }

        fn watch(&self, _screen: &SessionScreen, source: ChangesWatchSource) -> Cleanup {
            self.watches.lock().unwrap().push(source);
            let watches = Arc::clone(&self.watches);
            Box::new(move || {
                let mut guard = watches.lock().unwrap();
                if let Some(pos) = guard.iter().position(|entry| *entry == source) {
                    guard.remove(pos);
                }
            })
        }

        fn on_reveal(&self, listener: RevealListener) -> Cleanup {
            let id = self.next_listener_id.fetch_add(1, Ordering::SeqCst);
            self.reveal_listeners.lock().unwrap().push((id, listener));
            let listeners = Arc::clone(&self.reveal_listeners);
            Box::new(move || {
                listeners
                    .lock()
                    .unwrap()
                    .retain(|(entry_id, _)| *entry_id != id);
            })
        }
    }

    #[test]
    fn change_kind_watch_source_and_open_options_serialize_as_expected() {
        assert_eq!(serde_json::to_value(ChangeKind::Add).unwrap(), json!("add"));
        assert_eq!(serde_json::to_value(ChangeKind::Del).unwrap(), json!("del"));
        assert_eq!(serde_json::to_value(ChangeKind::Mix).unwrap(), json!("mix"));

        assert_eq!(
            serde_json::to_value(ChangesWatchSource::Tree).unwrap(),
            json!("tree")
        );
        assert_eq!(
            serde_json::to_value(ChangesWatchSource::Files).unwrap(),
            json!("files")
        );
        assert_eq!(
            serde_json::to_value(ChangesWatchSource::Details).unwrap(),
            json!("details")
        );

        let default_opts = ChangesOpenOptions::default();
        assert!(!default_opts.select);
        assert_eq!(default_opts.files, None);
        assert_eq!(
            serde_json::to_value(&default_opts).unwrap(),
            json!({ "select": false })
        );
    }

    #[test]
    fn changes_contract_token_and_implementation_cover_watches_kinds_and_reveal() {
        let token = changes_contract();
        assert_eq!(token.kind, "contract");
        assert_eq!(token.id, "review.changes");
        assert_eq!(token.into_token().id(), CHANGES_CONTRACT_ID);

        let session = SessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            ..SessionRef::default()
        };
        let other = SessionRef {
            key: "sidecar\nses_2".to_owned(),
            id: "ses_2".to_owned(),
            ..SessionRef::default()
        };

        let changes = MockChanges {
            session_key: session.key.clone(),
            diffs: vec![FileDiffInfo {
                file: "src/lib.rs".to_owned(),
                patch: "@@ -0,0 +1 @@\n+pub fn ok() {}".to_owned(),
                additions: 1,
                deletions: 0,
                status: "added".to_owned(),
            }],
            active: Mutex::new(None),
            watches: Arc::new(Mutex::new(Vec::new())),
            reveal_listeners: Arc::new(Mutex::new(Vec::new())),
            next_listener_id: AtomicUsize::new(1),
            opened: Mutex::new(Vec::new()),
        };

        assert!(changes.ready(&session));
        assert!(!changes.ready(&other));
        assert_eq!(changes.diffs(&session).len(), 1);
        assert!(changes.diffs(&other).is_empty());

        let kinds = changes.kinds(&session);
        assert_eq!(kinds.get("src/lib.rs"), Some(&ChangeKind::Add));
        assert_eq!(kinds.get("src"), Some(&ChangeKind::Add));

        assert_eq!(changes.active(&session), None);
        changes.focus(&session, "src/lib.rs");
        assert_eq!(changes.active(&session).as_deref(), Some("src/lib.rs"));

        // `details` only loads while a `details` watch holds.
        assert!(changes.details(&session).is_none());
        let unwatch = changes.watch(&SessionScreen {}, ChangesWatchSource::Details);
        assert_eq!(changes.details(&session).unwrap().len(), 1);
        unwatch();
        assert!(changes.details(&session).is_none());

        let reveals = Arc::new(AtomicUsize::new(0));
        let reveals_cb = Arc::clone(&reveals);
        let unsub = changes.on_reveal(Arc::new(move || {
            reveals_cb.fetch_add(1, Ordering::SeqCst);
        }));
        changes.trigger_reveal();
        assert_eq!(reveals.load(Ordering::SeqCst), 1);
        unsub();
        changes.trigger_reveal();
        assert_eq!(reveals.load(Ordering::SeqCst), 1);

        let opts = ChangesOpenOptions {
            files: Some(vec!["src/lib.rs".to_owned()]),
            select: true,
        };
        changes.open(&session, Some(opts.clone()));
        assert_eq!(
            *changes.opened.lock().unwrap(),
            vec![(session.key, Some(opts))]
        );
    }
}
