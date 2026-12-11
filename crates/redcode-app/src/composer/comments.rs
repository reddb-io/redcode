//! 1:1 port of `packages/app/src/composer/comments.tsx`.

pub use crate::composer::schema::LineComment;

use crate::composer::schema::CommentStore;
use crate::runtime::persistence::storage::{Persist, PersistTarget};
use crate::runtime::persistence::uuid::uuid;
use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::scoped_cache::{ScopedCache, ScopedCacheOptions, create_scoped_cache};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::util::encode::base64_encode;
use crate::workspaces::files::types::SelectedLineRange;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentFocus {
    pub file: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewLineComment {
    pub file: String,
    pub selection: SelectedLineRange,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSessionKey {
    pub dir: String,
    pub id: String,
}

pub const WORKSPACE_KEY: &str = "__workspace__";
pub const MAX_COMMENT_SESSIONS: usize = 20;

pub fn session_key(dir: &str, id: Option<&str>) -> String {
    format!("{dir}\n{}", id.unwrap_or(WORKSPACE_KEY))
}

pub fn decode_session_key(key: &str) -> DecodedSessionKey {
    match key.rfind('\n') {
        None => DecodedSessionKey {
            dir: key.to_owned(),
            id: WORKSPACE_KEY.to_owned(),
        },
        Some(split) => DecodedSessionKey {
            dir: key[..split].to_owned(),
            id: key[split + 1..].to_owned(),
        },
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn aggregate(comments: &BTreeMap<String, Vec<LineComment>>) -> Vec<LineComment> {
    let mut flat: Vec<LineComment> = comments
        .values()
        .flat_map(|items| items.iter().cloned())
        .collect();
    flat.sort_by(|a, b| a.time.total_cmp(&b.time));
    flat
}

fn clone_selection(selection: &SelectedLineRange) -> SelectedLineRange {
    SelectedLineRange {
        start: selection.start,
        end: selection.end,
        side: selection.side,
        end_side: selection.end_side,
    }
}

fn clone_comment(comment: &LineComment) -> LineComment {
    LineComment {
        id: comment.id.clone(),
        file: comment.file.clone(),
        selection: clone_selection(&comment.selection),
        comment: comment.comment.clone(),
        time: comment.time,
    }
}

fn group(comments: &[LineComment]) -> BTreeMap<String, Vec<LineComment>> {
    let mut acc: BTreeMap<String, Vec<LineComment>> = BTreeMap::new();
    for comment in comments {
        acc.entry(comment.file.clone())
            .or_default()
            .push(clone_comment(comment));
    }
    acc
}

/// Per-session line comment state and index, mirroring `createCommentSessionState`.
#[derive(Clone, Debug)]
pub struct CommentSession {
    store: CommentStore,
    focus: Option<CommentFocus>,
    active: Option<CommentFocus>,
    // Reuse the previous aggregated vector when contents are unchanged so consumers keep a
    // stable identity; rebuilding on every read cascaded into diff annotation re-renders.
    last_all: Vec<LineComment>,
    ready: bool,
    persist_target: Option<PersistTarget>,
}

impl Default for CommentSession {
    fn default() -> Self {
        Self::new(BTreeMap::new())
    }
}

impl CommentSession {
    pub fn new(comments: BTreeMap<String, Vec<LineComment>>) -> Self {
        let last_all = aggregate(&comments);
        Self {
            store: CommentStore { comments },
            focus: None,
            active: None,
            last_all,
            ready: true,
            persist_target: None,
        }
    }

    pub fn for_server_scope(scope: &ServerScope, dir: &str, id: Option<&str>) -> Self {
        let target = Persist::server_scoped(scope, dir, id, "comments");
        let mut session = Self::new(BTreeMap::new());
        session.persist_target = Some(target);
        session
    }

    pub fn persist_target(&self) -> Option<&PersistTarget> {
        self.persist_target.as_ref()
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
    }

    pub fn store(&self) -> &CommentStore {
        &self.store
    }

    fn refresh_all(&mut self) {
        let next = aggregate(&self.store.comments);
        if next != self.last_all {
            self.last_all = next;
        }
    }

    pub fn list(&self, file: &str) -> &[LineComment] {
        self.store
            .comments
            .get(file)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn all(&self) -> &[LineComment] {
        &self.last_all
    }

    pub fn add(&mut self, input: NewLineComment) -> LineComment {
        let next = LineComment {
            id: uuid(),
            time: now_ms(),
            file: input.file.clone(),
            selection: clone_selection(&input.selection),
            comment: input.comment,
        };

        self.store
            .comments
            .entry(input.file.clone())
            .or_default()
            .push(next.clone());
        self.focus = Some(CommentFocus {
            file: input.file,
            id: next.id.clone(),
        });
        self.refresh_all();
        next
    }

    pub fn remove(&mut self, file: &str, id: &str) {
        if let Some(items) = self.store.comments.get_mut(file) {
            items.retain(|item| item.id != id);
        }
        if self
            .focus
            .as_ref()
            .is_some_and(|current| current.file == file && current.id == id)
        {
            self.focus = None;
        }
        self.refresh_all();
    }

    pub fn update(&mut self, file: &str, id: &str, comment: impl Into<String>) {
        let next_comment = comment.into();
        if let Some(items) = self.store.comments.get_mut(file) {
            for item in items.iter_mut() {
                if item.id == id {
                    item.comment = next_comment.clone();
                }
            }
        }
        self.refresh_all();
    }

    pub fn replace(&mut self, comments: &[LineComment]) {
        self.store.comments = group(comments);
        self.focus = None;
        self.active = None;
        self.refresh_all();
    }

    pub fn clear(&mut self) {
        self.store.comments.clear();
        self.focus = None;
        self.active = None;
        self.refresh_all();
    }

    pub fn focus(&self) -> Option<&CommentFocus> {
        self.focus.as_ref()
    }

    pub fn set_focus(&mut self, value: Option<CommentFocus>) {
        self.focus = value;
    }

    pub fn update_focus(&mut self, updater: impl FnOnce(Option<CommentFocus>) -> Option<CommentFocus>) {
        let current = self.focus.take();
        self.focus = updater(current);
    }

    pub fn clear_focus(&mut self) {
        self.focus = None;
    }

    pub fn active(&self) -> Option<&CommentFocus> {
        self.active.as_ref()
    }

    pub fn set_active(&mut self, value: Option<CommentFocus>) {
        self.active = value;
    }

    pub fn update_active(
        &mut self,
        updater: impl FnOnce(Option<CommentFocus>) -> Option<CommentFocus>,
    ) {
        let current = self.active.take();
        self.active = updater(current);
    }

    pub fn clear_active(&mut self) {
        self.active = None;
    }
}

pub fn create_comment_session_for_test(
    comments: BTreeMap<String, Vec<LineComment>>,
) -> CommentSession {
    CommentSession::new(comments)
}

type SessionEntry = Arc<Mutex<CommentSession>>;
type SessionFactory = Box<dyn FnMut(&str) -> SessionEntry + Send>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentsRoute {
    pub directory: String,
    pub session_id: Option<String>,
}

/// Headless equivalent of `CommentsProvider` / `useComments`: caches up to `MAX_COMMENT_SESSIONS`
/// scoped comment sessions keyed by `(base64Encode(directory), session_id)`.
pub struct CommentsContext {
    cache: Mutex<ScopedCache<SessionEntry, SessionFactory>>,
    route: Mutex<CommentsRoute>,
}

impl CommentsContext {
    pub fn new(scope: ServerScope) -> Self {
        let factory: SessionFactory = Box::new(move |key: &str| {
            let decoded = decode_session_key(key);
            let session_id = if decoded.id == WORKSPACE_KEY {
                None
            } else {
                Some(decoded.id.as_str())
            };
            Arc::new(Mutex::new(CommentSession::for_server_scope(
                &scope,
                &decoded.dir,
                session_id,
            )))
        });
        let cache = create_scoped_cache(
            factory,
            ScopedCacheOptions {
                max_entries: Some(MAX_COMMENT_SESSIONS),
                ..Default::default()
            },
        );
        Self {
            cache: Mutex::new(cache),
            route: Mutex::new(CommentsRoute::default()),
        }
    }

    pub fn set_route(&self, directory: impl Into<String>, session_id: Option<String>) {
        let mut route = self.route.lock().unwrap();
        route.directory = directory.into();
        route.session_id = session_id;
    }

    pub fn route(&self) -> CommentsRoute {
        self.route.lock().unwrap().clone()
    }

    pub fn load(&self, encoded_dir: &str, id: Option<&str>) -> SessionEntry {
        let key = session_key(encoded_dir, id);
        let mut cache = self.cache.lock().unwrap();
        Arc::clone(cache.get(&key))
    }

    fn current_session(&self) -> SessionEntry {
        let route = self.route();
        let encoded = base64_encode(&route.directory);
        self.load(&encoded, route.session_id.as_deref())
    }

    pub fn clear_cache(&self) {
        self.cache.lock().unwrap().clear();
    }

    pub fn ready(&self) -> bool {
        self.current_session().lock().unwrap().ready()
    }

    pub fn list(&self, file: &str) -> Vec<LineComment> {
        self.current_session().lock().unwrap().list(file).to_vec()
    }

    pub fn all(&self) -> Vec<LineComment> {
        self.current_session().lock().unwrap().all().to_vec()
    }

    pub fn add(&self, input: NewLineComment) -> LineComment {
        self.current_session().lock().unwrap().add(input)
    }

    pub fn remove(&self, file: &str, id: &str) {
        self.current_session().lock().unwrap().remove(file, id);
    }

    pub fn update(&self, file: &str, id: &str, comment: impl Into<String>) {
        self.current_session()
            .lock()
            .unwrap()
            .update(file, id, comment);
    }

    pub fn replace(&self, comments: &[LineComment]) {
        self.current_session().lock().unwrap().replace(comments);
    }

    pub fn clear(&self) {
        self.current_session().lock().unwrap().clear();
    }

    pub fn focus(&self) -> Option<CommentFocus> {
        self.current_session().lock().unwrap().focus().cloned()
    }

    pub fn set_focus(&self, focus: Option<CommentFocus>) {
        self.current_session().lock().unwrap().set_focus(focus);
    }

    pub fn clear_focus(&self) {
        self.current_session().lock().unwrap().clear_focus();
    }

    pub fn active(&self) -> Option<CommentFocus> {
        self.current_session().lock().unwrap().active().cloned()
    }

    pub fn set_active(&self, active: Option<CommentFocus>) {
        self.current_session().lock().unwrap().set_active(active);
    }

    pub fn clear_active(&self) {
        self.current_session().lock().unwrap().clear_active();
    }
}

pub fn comments_provider() -> SimpleContext<CommentsContext, ServerScope> {
    create_simple_context("Comments", Some(false), CommentsContext::new)
}

pub fn use_comments(ctx: Option<&CommentsContext>) -> Result<&CommentsContext> {
    comments_provider().require(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(file: &str, id: &str, time: f64) -> LineComment {
        LineComment {
            id: id.to_owned(),
            file: file.to_owned(),
            comment: id.to_owned(),
            time,
            selection: SelectedLineRange {
                start: 1.0,
                end: 1.0,
                side: None,
                end_side: None,
            },
        }
    }

    #[test]
    fn keeps_file_list_behavior_and_aggregate_chronological_order() {
        let mut initial = BTreeMap::new();
        initial.insert(
            "a.ts".to_owned(),
            vec![line("a.ts", "a-late", 30.0), line("a.ts", "a-early", 10.0)],
        );
        initial.insert("b.ts".to_owned(), vec![line("b.ts", "b-mid", 20.0)]);

        let mut comments = create_comment_session_for_test(initial);

        let a_ids: Vec<&str> = comments.list("a.ts").iter().map(|i| i.id.as_str()).collect();
        assert_eq!(a_ids, vec!["a-late", "a-early"]);
        let all_ids: Vec<&str> = comments.all().iter().map(|i| i.id.as_str()).collect();
        assert_eq!(all_ids, vec!["a-early", "b-mid", "a-late"]);

        let next = comments.add(NewLineComment {
            file: "b.ts".to_owned(),
            comment: "next".to_owned(),
            selection: SelectedLineRange {
                start: 2.0,
                end: 2.0,
                side: None,
                end_side: None,
            },
        });

        let b_ids: Vec<&str> = comments.list("b.ts").iter().map(|i| i.id.as_str()).collect();
        assert_eq!(b_ids, vec!["b-mid", next.id.as_str()]);
        let all_ids: Vec<&str> = comments.all().iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            all_ids,
            vec!["a-early", "b-mid", "a-late", next.id.as_str()]
        );

        comments.update("a.ts", "a-early", "edited");
        let a_comments: Vec<&str> = comments
            .list("a.ts")
            .iter()
            .map(|i| i.comment.as_str())
            .collect();
        assert_eq!(a_comments, vec!["a-late", "edited"]);
    }

    #[test]
    fn remove_updates_file_and_aggregate_indexes_and_clears_focus_only_for_the_same_file() {
        let mut initial = BTreeMap::new();
        initial.insert(
            "a.ts".to_owned(),
            vec![line("a.ts", "a1", 10.0), line("a.ts", "shared", 20.0)],
        );
        initial.insert("b.ts".to_owned(), vec![line("b.ts", "shared", 30.0)]);

        let mut comments = create_comment_session_for_test(initial);

        comments.set_focus(Some(CommentFocus {
            file: "b.ts".to_owned(),
            id: "shared".to_owned(),
        }));
        comments.remove("a.ts", "shared");
        assert_eq!(
            comments.focus(),
            Some(&CommentFocus {
                file: "b.ts".to_owned(),
                id: "shared".to_owned(),
            })
        );

        comments.set_focus(Some(CommentFocus {
            file: "a.ts".to_owned(),
            id: "a1".to_owned(),
        }));
        comments.set_active(Some(CommentFocus {
            file: "a.ts".to_owned(),
            id: "a1".to_owned(),
        }));
        comments.remove("a.ts", "a1");

        assert_eq!(comments.list("a.ts"), &[]);
        let all_pairs: Vec<String> = comments
            .all()
            .iter()
            .map(|item| format!("{}:{}", item.file, item.id))
            .collect();
        assert_eq!(all_pairs, vec!["b.ts:shared"]);
        assert_eq!(comments.focus(), None);
        assert_eq!(
            comments.active(),
            Some(&CommentFocus {
                file: "a.ts".to_owned(),
                id: "a1".to_owned(),
            })
        );
    }

    #[test]
    fn replace_and_clear_reset_comment_state_and_focus() {
        for action in ["replace", "clear"] {
            let mut initial = BTreeMap::new();
            initial.insert("a.ts".to_owned(), vec![line("a.ts", "a1", 10.0)]);

            let mut comments = create_comment_session_for_test(initial);
            comments.set_focus(Some(CommentFocus {
                file: "a.ts".to_owned(),
                id: "a1".to_owned(),
            }));
            comments.set_active(Some(CommentFocus {
                file: "a.ts".to_owned(),
                id: "a1".to_owned(),
            }));

            if action == "replace" {
                comments.replace(&[line("b.ts", "b1", 30.0)]);
            } else {
                comments.clear();
            }

            assert_eq!(comments.list("a.ts"), &[], "action={action}");
            let ids: Vec<&str> = comments.all().iter().map(|i| i.id.as_str()).collect();
            let expected: Vec<&str> = if action == "replace" {
                vec!["b1"]
            } else {
                vec![]
            };
            assert_eq!(ids, expected, "action={action}");
            assert_eq!(comments.focus(), None, "action={action}");
            assert_eq!(comments.active(), None, "action={action}");
        }
    }

    #[test]
    fn encodes_decodes_session_keys_and_isolates_routes_in_context() {
        let key = session_key("dir_enc", Some("ses_1"));
        assert_eq!(
            decode_session_key(&key),
            DecodedSessionKey {
                dir: "dir_enc".to_owned(),
                id: "ses_1".to_owned(),
            }
        );
        let ws_key = session_key("dir_enc", None);
        assert_eq!(
            decode_session_key(&ws_key),
            DecodedSessionKey {
                dir: "dir_enc".to_owned(),
                id: WORKSPACE_KEY.to_owned(),
            }
        );
        assert_eq!(
            decode_session_key("no_newline"),
            DecodedSessionKey {
                dir: "no_newline".to_owned(),
                id: WORKSPACE_KEY.to_owned(),
            }
        );

        let provider = comments_provider();
        assert_eq!(provider.name(), "Comments");
        assert!(!provider.gate());
        let ctx = provider.provide(ServerScope::local());
        assert!(use_comments(Some(&ctx)).is_ok());
        assert!(use_comments(None).is_err());

        ctx.set_route("/repo", Some("ses_1".to_owned()));
        let added = ctx.add(NewLineComment {
            file: "src/app.ts".to_owned(),
            comment: "note".to_owned(),
            selection: SelectedLineRange {
                start: 1.0,
                end: 1.0,
                side: None,
                end_side: None,
            },
        });
        assert_eq!(ctx.all().len(), 1);
        assert_eq!(ctx.list("src/app.ts")[0].id, added.id);

        ctx.set_route("/repo", Some("ses_2".to_owned()));
        assert!(ctx.all().is_empty());

        ctx.set_route("/repo", Some("ses_1".to_owned()));
        assert_eq!(ctx.all().len(), 1);
    }
}
