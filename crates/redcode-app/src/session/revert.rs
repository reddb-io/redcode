//! 1:1 port of `packages/app/src/session/revert.ts`.

use crate::composer::prompt::{
    ExtractPromptOptions, PromptAttachment, PromptAttachmentSource, PromptSource,
    PromptSourceAgent, PromptSourceSkill, extract_prompt_context, extract_prompt_from_message,
};
use crate::composer::prompt_parts::prompt_length;
use crate::composer::request::MentionSpan;
use crate::composer::schema::ContextItem;
use crate::composer::state::ComposerState;
use crate::runtime::i18n::language::LanguageContext;
use crate::schema::prompt::FileSource;
use crate::schema::session_message::User as SessionMessageUser;
use crate::session::model::SessionModel;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type SessionModelAccessor = Rc<dyn Fn() -> SessionModel>;
pub type SetActiveMessageCallback = Rc<dyn Fn(Option<SessionMessageUser>)>;
pub type ComposerCaptureFn = Arc<dyn Fn() -> ComposerState + Send + Sync>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ToastCallback = Arc<dyn Fn(String, String) + Send + Sync>;

/// Data surface required by [`create_session_revert`].
pub trait SessionRevertData: Send + Sync {
    fn has_input(&self, session_id: &str, message_id: &str) -> bool;
}

/// Server SDK surface required by [`create_session_revert`].
pub trait SessionRevertApi: Send + Sync {
    fn inbox_cancel(&self, session_id: &str, inbox_id: &str) -> BoxFuture<Result<(), String>>;
    fn interrupt(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn wait(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn revert_stage(&self, session_id: &str, message_id: &str) -> BoxFuture<Result<(), String>>;
    fn revert_clear(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
}

/// Inputs for [`create_session_revert`].
pub struct SessionRevertInput {
    pub session: SessionModelAccessor,
    pub set_active_message: SetActiveMessageCallback,
    pub capture_prompt: ComposerCaptureFn,
    pub data: Arc<dyn SessionRevertData>,
    pub api: Arc<dyn SessionRevertApi>,
    pub directory: DirectoryAccessor,
    pub language: LanguageContext,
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

/// Controller for staging, undoing, and redoing session reverts (`SessionRevert`).
#[derive(Clone)]
pub struct SessionRevert {
    session: SessionModelAccessor,
    set_active_message: SetActiveMessageCallback,
    capture_prompt: ComposerCaptureFn,
    data: Arc<dyn SessionRevertData>,
    api: Arc<dyn SessionRevertApi>,
    directory: DirectoryAccessor,
    language: LanguageContext,
    on_toast: ToastCallback,
}

impl SessionRevert {
    pub fn new(input: SessionRevertInput) -> Self {
        Self {
            session: input.session,
            set_active_message: input.set_active_message,
            capture_prompt: input.capture_prompt,
            data: input.data,
            api: input.api,
            directory: input.directory,
            language: input.language,
            on_toast: input.on_toast,
        }
    }

    async fn request(&self, action: BoxFuture<Result<(), String>>) -> bool {
        match action.await {
            Ok(()) => true,
            Err(error) => {
                (self.on_toast)(self.language.t("common.requestFailed", None), error);
                false
            }
        }
    }

    fn restore(&self, target: &ComposerState, message: &SessionMessageUser) {
        let dir = (self.directory)();
        let attachment_label = self.language.t("common.attachment", None);
        let source = user_message_to_prompt_source(message);
        let restored = extract_prompt_from_message(
            &source,
            Some(ExtractPromptOptions {
                directory: Some(&dir),
                attachment_name: Some(&attachment_label),
            }),
        );
        let context = extract_prompt_context(&source, Some(&dir));

        let cursor = prompt_length(&restored) as f64;
        target.set(restored, Some(cursor));
        // The restored prompt replaces the draft, so chips from an earlier restore do not ride along.
        let mut combined = context.comments;
        combined.extend(context.files.into_iter().map(ContextItem::File));
        target.context_replace(combined);
    }

    async fn stage(&self, message: SessionMessageUser, previous: Option<SessionMessageUser>) {
        let session = (self.session)();
        let Some(session_id) = session.identity.params.id.filter(|id| !id.is_empty()) else {
            return;
        };
        let owner = session.ownership.capture();
        let target = (self.capture_prompt)();

        // An undelivered prompt has no history to rewind. Withdraw it like the TUI
        // instead of interrupting the work it is waiting behind.
        if self.data.has_input(&session_id, message.id.as_str()) {
            if !self
                .request(self.api.inbox_cancel(&session_id, message.id.as_str()))
                .await
            {
                return;
            }
            self.restore(&target, &message);
            owner.run(|| (self.set_active_message)(previous));
            return;
        }

        // Interrupt acknowledges before the execution settles, and staging a busy Session fails. The
        // local status can lag the server either way, so always settle first; both are idle no-ops.
        // Like the TUI, stop at the first failure instead of waiting on work that was never interrupted.
        if !self.request(self.api.interrupt(&session_id)).await {
            return;
        }
        if !self.request(self.api.wait(&session_id)).await {
            return;
        }
        if !self
            .request(self.api.revert_stage(&session_id, message.id.as_str()))
            .await
        {
            return;
        }

        // Like the TUI, pending inputs are left alone: the revert hides them, committing it drops them,
        // and redo delivers them.
        self.restore(&target, &message);
        owner.run(|| (self.set_active_message)(previous));
    }

    /// Reverts the session back to `message_id`, restoring that prompt into the composer.
    pub async fn to(&self, message_id: &str) {
        let messages = (self.session)().history.user_messages;
        let Some(index) = messages
            .iter()
            .position(|message| message.id.as_str() == message_id)
        else {
            return;
        };
        let message = messages[index].clone();
        let previous = index.checked_sub(1).and_then(|i| messages.get(i).cloned());
        self.stage(message, previous).await;
    }

    /// Steps one user message further back from the current revert boundary (or transcript tail).
    pub async fn undo(&self) {
        let session = (self.session)();
        let messages = session.history.user_messages;
        let reverted = session.data.revert_message_id;
        let boundary: isize = match reverted.as_deref().filter(|id| !id.is_empty()) {
            Some(reverted_id) => messages
                .iter()
                .position(|message| message.id.as_str() == reverted_id)
                .map_or(-1, |idx| idx as isize),
            None => messages.len() as isize,
        };

        if boundary <= 0 {
            return;
        }
        let target_idx = (boundary - 1) as usize;
        let Some(message) = messages.get(target_idx).cloned() else {
            return;
        };
        let previous = if boundary >= 2 {
            messages.get((boundary - 2) as usize).cloned()
        } else {
            None
        };
        self.stage(message, previous).await;
    }

    /// Clears the staged revert, restoring every reverted message at once without touching the composer.
    pub async fn redo(&self) {
        let session = (self.session)();
        let Some(session_id) = session.identity.params.id.filter(|id| !id.is_empty()) else {
            return;
        };
        if session
            .data
            .revert_message_id
            .as_deref()
            .is_none_or(str::is_empty)
        {
            return;
        }
        let owner = session.ownership.capture();

        // Like the TUI, redo restores every reverted message at once and leaves the composer alone.
        if !self.request(self.api.revert_clear(&session_id)).await {
            return;
        }
        owner.run(|| {
            let active = (self.session)()
                .history
                .user_messages
                .into_iter()
                .rfind(|message| !self.data.has_input(&session_id, message.id.as_str()));
            (self.set_active_message)(active);
        });
    }
}

pub fn create_session_revert(input: SessionRevertInput) -> SessionRevert {
    SessionRevert::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::{ContentPart, FileContextItem};
    use crate::composer::state::create_memory_composer_state;
    use crate::runtime::server::scope::{ServerScope, SessionRouteKey, SessionStateKey};
    use crate::schema::prompt::{Base64, FileAttachment};
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{self, CreatedTime};
    use crate::session::model::{
        SessionDataModel, SessionHistoryModel, SessionIdentityModel, SessionLayoutModel,
        SessionWorkspaceModel,
    };
    use crate::session::session_layout::SessionRouteParams;
    use crate::session::session_ownership::create_session_ownership;
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::sync::Mutex;

    fn make_user(id: &str, text: &str) -> SessionMessageUser {
        SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    fn make_session_model(
        session_id: Option<&str>,
        key_cell: Rc<RefCell<String>>,
        messages: Vec<SessionMessageUser>,
        revert_id: Option<&str>,
    ) -> SessionModel {
        let scope = ServerScope::local();
        let route = SessionRouteKey::from_route(Some("L3JlcG8"), session_id).unwrap();
        let state_key = SessionStateKey::from(&scope, &route).unwrap();
        let key_reader = Rc::clone(&key_cell);
        SessionModel {
            project: None,
            is_desktop: true,
            workspace: SessionWorkspaceModel {
                directory: "/repo".to_owned(),
                current: false,
            },
            identity: SessionIdentityModel {
                params: SessionRouteParams {
                    id: session_id.map(str::to_owned),
                },
                session_id: session_id.map(str::to_owned),
                session_key: state_key.clone(),
                workspace_key: state_key.clone(),
            },
            data: SessionDataModel {
                revert_message_id: revert_id.map(str::to_owned),
                ..SessionDataModel::default()
            },
            history: SessionHistoryModel {
                user_messages: messages.clone(),
                visible_user_messages: messages.clone(),
                last_user_message: messages.last().cloned(),
                messages: messages
                    .into_iter()
                    .map(session_message::Info::User)
                    .collect(),
            },
            layout: SessionLayoutModel {
                tabs: None,
                view: None,
                tab_key: None,
                session_key: state_key,
            },
            ownership: create_session_ownership(move || key_reader.borrow().clone()),
        }
    }

    #[derive(Default)]
    struct StubData {
        inputs: Mutex<HashSet<(String, String)>>,
    }

    impl SessionRevertData for StubData {
        fn has_input(&self, session_id: &str, message_id: &str) -> bool {
            self.inputs
                .lock()
                .unwrap()
                .contains(&(session_id.to_owned(), message_id.to_owned()))
        }
    }

    type OnCallHook = Arc<dyn Fn(&str) + Send + Sync>;

    #[derive(Default)]
    struct StubApi {
        calls: Mutex<Vec<String>>,
        fail_on: Mutex<Option<String>>,
        on_call: Mutex<Option<OnCallHook>>,
    }

    impl StubApi {
        fn record(&self, label: String, op: &str) -> BoxFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(label);
            if let Some(cb) = self.on_call.lock().unwrap().clone() {
                cb(op);
            }
            let fail = self.fail_on.lock().unwrap().clone();
            let op_owned = op.to_owned();
            Box::pin(async move {
                if fail.as_deref() == Some(op_owned.as_str()) {
                    Err(format!("{op_owned} boom"))
                } else {
                    Ok(())
                }
            })
        }
    }

    impl SessionRevertApi for StubApi {
        fn inbox_cancel(&self, session_id: &str, inbox_id: &str) -> BoxFuture<Result<(), String>> {
            self.record(format!("inbox.cancel:{session_id}:{inbox_id}"), "inbox_cancel")
        }
        fn interrupt(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.record(format!("interrupt:{session_id}"), "interrupt")
        }
        fn wait(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.record(format!("wait:{session_id}"), "wait")
        }
        fn revert_stage(&self, session_id: &str, message_id: &str) -> BoxFuture<Result<(), String>> {
            self.record(format!("revert.stage:{session_id}:{message_id}"), "revert_stage")
        }
        fn revert_clear(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.record(format!("revert.clear:{session_id}"), "revert_clear")
        }
    }

    #[tokio::test]
    async fn cancels_undelivered_inbox_prompt_without_interrupting_session() {
        let key_cell = Rc::new(RefCell::new("ses_1".to_owned()));
        let u1 = make_user("msg_1", "first");
        let mut u2 = make_user("msg_2", "queued draft");
        u2.files = Some(vec![FileAttachment {
            data: Base64::parse("").unwrap(),
            mime: "text/plain".to_owned(),
            source: FileSource::Uri {
                uri: "file:///repo/src/main.rs".to_owned(),
            },
            name: Some("main.rs".to_owned()),
            description: None,
            mention: None,
        }]);
        u2.metadata = json!({
            "displayText": "queued draft",
            "comments": [{
                "path": "src/app.ts",
                "comment": "review note",
                "selection": { "startLine": 1, "startChar": 0, "endLine": 1, "endChar": 3 },
                "origin": "review"
            }]
        })
        .as_object()
        .cloned();

        let model = Rc::new(RefCell::new(make_session_model(
            Some("ses_1"),
            Rc::clone(&key_cell),
            vec![u1.clone(), u2.clone()],
            None,
        )));
        let data = Arc::new(StubData::default());
        data.inputs
            .lock()
            .unwrap()
            .insert(("ses_1".to_owned(), "msg_2".to_owned()));
        let api = Arc::new(StubApi::default());
        let composer = create_memory_composer_state(None);
        // Seed a stale context chip to confirm `context_replace` clears prior chips.
        composer.context_add(ContextItem::File(FileContextItem {
            path: "stale.rs".to_owned(),
            selection: None,
            comment: None,
            comment_id: None,
            comment_origin: None,
            preview: None,
            name: None,
            description: None,
        }));

        let active = Rc::new(RefCell::new(None::<Option<SessionMessageUser>>));
        let active_writer = Rc::clone(&active);
        let composer_cap = composer.clone();
        let revert = create_session_revert(SessionRevertInput {
            session: {
                let model = Rc::clone(&model);
                Rc::new(move || model.borrow().clone())
            },
            set_active_message: Rc::new(move |msg| {
                *active_writer.borrow_mut() = Some(msg);
            }),
            capture_prompt: Arc::new(move || composer_cap.capture()),
            data: Arc::clone(&data) as Arc<dyn SessionRevertData>,
            api: Arc::clone(&api) as Arc<dyn SessionRevertApi>,
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        revert.to("msg_2").await;

        assert_eq!(*api.calls.lock().unwrap(), vec!["inbox.cancel:ses_1:msg_2"]);
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "queued draft"
        ));
        assert_eq!(composer.cursor(), Some(12.0));
        assert_eq!(composer.context_items().len(), 2);
        assert_eq!(
            active
                .borrow()
                .as_ref()
                .and_then(|opt| opt.as_ref())
                .map(|m| m.id.as_str()),
            Some("msg_1")
        );
    }

    #[tokio::test]
    async fn stages_revert_in_order_stops_on_first_error_and_supports_undo_and_redo() {
        let key_cell = Rc::new(RefCell::new("ses_1".to_owned()));
        let u1 = make_user("msg_1", "first");
        let u2 = make_user("msg_2", "second");
        let u3 = make_user("msg_3", "queued tail");
        let model = Rc::new(RefCell::new(make_session_model(
            Some("ses_1"),
            Rc::clone(&key_cell),
            vec![u1.clone(), u2.clone(), u3.clone()],
            None,
        )));

        let data = Arc::new(StubData::default());
        data.inputs
            .lock()
            .unwrap()
            .insert(("ses_1".to_owned(), "msg_3".to_owned()));
        let api = Arc::new(StubApi::default());
        let composer = create_memory_composer_state(None);
        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let active = Rc::new(RefCell::new(None::<Option<SessionMessageUser>>));
        let active_writer = Rc::clone(&active);
        let composer_cap = composer.clone();

        let revert = create_session_revert(SessionRevertInput {
            session: {
                let model = Rc::clone(&model);
                Rc::new(move || model.borrow().clone())
            },
            set_active_message: Rc::new(move |msg| {
                *active_writer.borrow_mut() = Some(msg);
            }),
            capture_prompt: Arc::new(move || composer_cap.capture()),
            data: Arc::clone(&data) as Arc<dyn SessionRevertData>,
            api: Arc::clone(&api) as Arc<dyn SessionRevertApi>,
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(move |title, desc| {
                toasts_cb.lock().unwrap().push((title, desc));
            }),
        });

        // Failure on interrupt stops immediately and toasts without calling wait/stage.
        *api.fail_on.lock().unwrap() = Some("interrupt".to_owned());
        revert.to("msg_2").await;
        assert_eq!(*api.calls.lock().unwrap(), vec!["interrupt:ses_1"]);
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![("Request failed".to_owned(), "interrupt boom".to_owned())]
        );
        assert!(active.borrow().is_none());

        // Succeed on revert to msg_2.
        *api.fail_on.lock().unwrap() = None;
        api.calls.lock().unwrap().clear();
        revert.to("msg_2").await;
        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["interrupt:ses_1", "wait:ses_1", "revert.stage:ses_1:msg_2"]
        );
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "second"
        ));
        assert_eq!(
            active
                .borrow()
                .as_ref()
                .and_then(|opt| opt.as_ref())
                .map(|m| m.id.as_str()),
            Some("msg_1")
        );

        // Undo from revert boundary msg_2 steps back to msg_1 with previous = None.
        model.borrow_mut().data.revert_message_id = Some("msg_2".to_owned());
        api.calls.lock().unwrap().clear();
        revert.undo().await;
        assert_eq!(
            *api.calls.lock().unwrap(),
            vec!["interrupt:ses_1", "wait:ses_1", "revert.stage:ses_1:msg_1"]
        );
        assert_eq!(*active.borrow(), Some(None));

        // Undo at boundary 0 (msg_1) or unknown revert ID is a no-op.
        model.borrow_mut().data.revert_message_id = Some("msg_1".to_owned());
        api.calls.lock().unwrap().clear();
        revert.undo().await;
        assert!(api.calls.lock().unwrap().is_empty());

        model.borrow_mut().data.revert_message_id = Some("msg_missing".to_owned());
        revert.undo().await;
        assert!(api.calls.lock().unwrap().is_empty());

        // Redo clears revert, leaves composer untouched, and activates last non-inbox user message (msg_2).
        model.borrow_mut().data.revert_message_id = Some("msg_1".to_owned());
        revert.redo().await;
        assert_eq!(*api.calls.lock().unwrap(), vec!["revert.clear:ses_1"]);
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "first"
        ));
        assert_eq!(
            active
                .borrow()
                .as_ref()
                .and_then(|opt| opt.as_ref())
                .map(|m| m.id.as_str()),
            Some("msg_2")
        );
    }

    #[tokio::test]
    async fn skips_set_active_message_when_session_ownership_changes_mid_flight() {
        let shared_key = Arc::new(Mutex::new("ses_1".to_owned()));
        let key_reader = Arc::clone(&shared_key);
        let u1 = make_user("msg_1", "hello");
        let scope = ServerScope::local();
        let route = SessionRouteKey::from_route(Some("L3JlcG8"), Some("ses_1")).unwrap();
        let state_key = SessionStateKey::from(&scope, &route).unwrap();
        let model = Rc::new(RefCell::new(SessionModel {
            project: None,
            is_desktop: true,
            workspace: SessionWorkspaceModel {
                directory: "/repo".to_owned(),
                current: false,
            },
            identity: SessionIdentityModel {
                params: SessionRouteParams {
                    id: Some("ses_1".to_owned()),
                },
                session_id: Some("ses_1".to_owned()),
                session_key: state_key.clone(),
                workspace_key: state_key.clone(),
            },
            data: SessionDataModel::default(),
            history: SessionHistoryModel {
                user_messages: vec![u1.clone()],
                visible_user_messages: vec![u1.clone()],
                last_user_message: Some(u1.clone()),
                messages: vec![session_message::Info::User(u1)],
            },
            layout: SessionLayoutModel {
                tabs: None,
                view: None,
                tab_key: None,
                session_key: state_key,
            },
            ownership: create_session_ownership(move || key_reader.lock().unwrap().clone()),
        }));

        let api = Arc::new(StubApi::default());
        let key_writer = Arc::clone(&shared_key);
        *api.on_call.lock().unwrap() = Some(Arc::new(move |op| {
            if op == "revert_stage" {
                *key_writer.lock().unwrap() = "ses_other".to_owned();
            }
        }));

        let composer = create_memory_composer_state(None);
        let active_calls = Rc::new(RefCell::new(0usize));
        let active_calls_writer = Rc::clone(&active_calls);

        let model_for_session = Rc::clone(&model);
        let composer_cap = composer.clone();
        let revert = create_session_revert(SessionRevertInput {
            session: Rc::new(move || model_for_session.borrow().clone()),
            set_active_message: Rc::new(move |_| {
                *active_calls_writer.borrow_mut() += 1;
            }),
            capture_prompt: Arc::new(move || composer_cap.capture()),
            data: Arc::new(StubData::default()),
            api: Arc::clone(&api) as Arc<dyn SessionRevertApi>,
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        revert.to("msg_1").await;
        // Composer target captured before switch is still restored, while stale set_active_message is dropped.
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "hello"
        ));
        assert_eq!(*active_calls.borrow(), 0);
    }
}
