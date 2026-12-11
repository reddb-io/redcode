//! 1:1 port of `packages/app/src/session/composer/adapter.ts`.

use crate::composer::adapter::{ActiveComposerAdapter, ComposerReasoning};
use crate::composer::prompt::{
    ExtractPromptOptions, PromptAttachment, PromptAttachmentSource, PromptSource,
    PromptSourceAgent, PromptSourceSkill, extract_prompt_context, extract_prompt_from_message,
};
use crate::composer::prompt_parts::{is_attachment, prompt_length};
use crate::composer::reasoning::state::create_composer_reasoning;
use crate::composer::request::MentionSpan;
use crate::composer::schema::{ContentPart, ContextEntry, ContextItem, context_item_key};
use crate::composer::submit::{
    BoxFuture, CommandFn, ComposerSession, ComposerSessionHandoff, ComposerStateTarget,
    ControlsAccessor, FileListFn, InterruptOptions, PromptSendFn, RevertCommitFn,
    SessionCurrentState, SessionRunStatus, SetStatusFn, ShellFn, SwitchAgentFn, SwitchModelFn,
    VoidCallback,
};
use crate::runtime::i18n::language::LanguageContext;
use crate::schema::prompt::FileSource;
use crate::schema::session_message;
use std::collections::HashMap;
use std::sync::Arc;

pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ReadyAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type SetEditorCallback = Arc<dyn Fn() + Send + Sync>;
pub type ToastCallback = Arc<dyn Fn(String, String) + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InterruptOutcome {
    pub interrupted: bool,
}

/// Data store surface required by [`create_active_composer_adapter`].
pub trait ActiveComposerData: Send + Sync {
    fn session_status(&self, session_id: &str) -> SessionRunStatus;
    fn session_current(&self, session_id: &str) -> Option<SessionCurrentState>;
    fn session_input_has(&self, session_id: &str, message_id: &str) -> bool;
    fn session_message_get(&self, session_id: &str, message_id: &str) -> bool;
    fn session_message_list(&self, session_id: &str) -> Vec<session_message::Info>;
    fn session_pending_list(&self, session_id: &str) -> Vec<String>;
    fn set_session_status(&self, session_id: &str, status: SessionRunStatus);
}

/// Session server API surface required by [`create_active_composer_adapter`].
pub trait ActiveComposerSessionApi: Send + Sync {
    fn interrupt(&self, session_id: &str, resume: bool) -> BoxFuture<Result<InterruptOutcome, String>>;
    fn wait(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn message_list_desc(
        &self,
        session_id: &str,
        limit: usize,
    ) -> BoxFuture<Result<Vec<session_message::Info>, String>>;
    fn revert_stage(
        &self,
        session_id: &str,
        message_id: &str,
        files: bool,
    ) -> BoxFuture<Result<(), String>>;
    fn revert_clear(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
}

/// Transport closures bridged into [`ComposerSession`] for submission.
#[derive(Clone)]
pub struct ActiveComposerTransport {
    pub handoff: Option<ComposerSessionHandoff>,
    pub switch_agent: SwitchAgentFn,
    pub switch_model: SwitchModelFn,
    pub shell: ShellFn,
    pub command: CommandFn,
    pub revert_commit: RevertCommitFn,
    pub file_list: FileListFn,
    pub prompt: PromptSendFn,
}

/// Input parameters for [`create_active_composer_adapter`].
pub struct ActiveComposerAdapterInput {
    pub session_id: String,
    pub state: ComposerStateTarget,
    pub ready: ReadyAccessor,
    pub controls: ControlsAccessor,
    pub submitted: VoidCallback,
    pub set_editor: SetEditorCallback,
    pub data: Arc<dyn ActiveComposerData>,
    pub api: Arc<dyn ActiveComposerSessionApi>,
    pub transport: ActiveComposerTransport,
    pub directory: DirectoryAccessor,
    pub language: LanguageContext,
    pub on_toast: ToastCallback,
}

/// Full active-session composer adapter bundle returned by [`create_active_composer_adapter`].
#[derive(Clone)]
pub struct ActiveSessionComposerAdapter {
    pub adapter: ActiveComposerAdapter,
    pub ready: ReadyAccessor,
    pub reasoning: ComposerReasoning,
    pub set_editor: SetEditorCallback,
}

impl ActiveSessionComposerAdapter {
    pub fn kind(&self) -> &'static str {
        "active-session"
    }

    pub fn into_adapter(self) -> ActiveComposerAdapter {
        self.adapter
    }
}

/// Returns the last user message in `messages` if no later message answers it,
/// matching `unansweredPrompt` in `@opencode/client/promise`.
pub fn unanswered_prompt(messages: &[session_message::Info]) -> Option<&session_message::User> {
    let index = messages
        .iter()
        .rposition(|message| matches!(message, session_message::Info::User(_)))?;
    let session_message::Info::User(prompt) = &messages[index] else {
        return None;
    };
    let answered = messages[index + 1..].iter().any(|message| match message {
        session_message::Info::Compaction(_)
        | session_message::Info::Shell(_)
        | session_message::Info::Synthetic(_) => true,
        session_message::Info::Assistant(assistant) => assistant.content.iter().any(|part| {
            matches!(part, session_message::AssistantContent::Tool(_))
                || matches!(
                    part,
                    session_message::AssistantContent::Text(t) if !t.text.trim().is_empty()
                )
        }),
        _ => false,
    });
    if answered { None } else { Some(prompt) }
}

fn part_content(part: &ContentPart) -> Option<&str> {
    match part {
        ContentPart::Text(p) => Some(&p.content),
        ContentPart::File(p) => Some(&p.content),
        ContentPart::Agent(p) => Some(&p.content),
        ContentPart::Skill(p) => Some(&p.content),
        ContentPart::Image(_) | ContentPart::Path(_) => None,
    }
}

fn is_composer_empty(state: &ComposerStateTarget) -> bool {
    if !state.context_items().is_empty() {
        return false;
    }
    !state.current().iter().any(|part| {
        is_attachment(part) || part_content(part).is_some_and(|c| !c.trim().is_empty())
    })
}

fn replace_context_items(state: &ComposerStateTarget, items: Vec<ContextItem>) {
    let mut order: Vec<String> = Vec::with_capacity(items.len());
    let mut by_key: HashMap<String, ContextItem> = HashMap::with_capacity(items.len());
    for item in items {
        let key = context_item_key(&item);
        if !by_key.contains_key(&key) {
            order.push(key.clone());
        }
        by_key.insert(key, item);
    }
    let entries: Vec<ContextEntry> = order
        .into_iter()
        .filter_map(|key| {
            let item = by_key.remove(&key)?;
            Some(match item {
                ContextItem::File(file) => ContextEntry::File { item: file, key },
                ContextItem::Note(note) => ContextEntry::Note { item: note, key },
            })
        })
        .collect();
    state.context_set_items(entries);
}

fn user_message_to_prompt_source(message: &session_message::User) -> PromptSource {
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

/// Builds an active-session composer adapter mirroring `createActiveComposerAdapter`.
pub fn create_active_composer_adapter(
    input: ActiveComposerAdapterInput,
) -> ActiveSessionComposerAdapter {
    let id = input.session_id;
    let state = input.state;
    let data = input.data;
    let api = input.api;
    let transport = input.transport;
    let directory = input.directory;
    let language = input.language;
    let on_toast = input.on_toast;

    let id_for_working = id.clone();
    let data_for_working = Arc::clone(&data);
    let working = Arc::new(move || {
        data_for_working.session_status(&id_for_working) == SessionRunStatus::Running
    });

    let id_for_session = id.clone();
    let data_for_session = Arc::clone(&data);
    let dir_for_session = Arc::clone(&directory);
    let transport_for_session = transport.clone();
    let session = Arc::new(move || {
        let id_curr = id_for_session.clone();
        let data_curr = Arc::clone(&data_for_session);
        let id_admit = id_for_session.clone();
        let data_admit = Arc::clone(&data_for_session);
        let data_status = Arc::clone(&data_for_session);
        let set_status: SetStatusFn = Arc::new(move |sid, status| {
            data_status.set_session_status(sid, status);
        });

        ComposerSession {
            id: id_for_session.clone(),
            directory: (dir_for_session)(),
            handoff: transport_for_session.handoff.clone(),
            switch_agent: Arc::clone(&transport_for_session.switch_agent),
            switch_model: Arc::clone(&transport_for_session.switch_model),
            shell: Arc::clone(&transport_for_session.shell),
            command: Arc::clone(&transport_for_session.command),
            revert_commit: Arc::clone(&transport_for_session.revert_commit),
            file_list: Arc::clone(&transport_for_session.file_list),
            prompt: Arc::clone(&transport_for_session.prompt),
            set_status,
            current: Arc::new(move || data_curr.session_current(&id_curr)),
            admitted: Arc::new(move |message_id| {
                data_admit.session_input_has(&id_admit, message_id)
                    || data_admit.session_message_get(&id_admit, message_id)
            }),
        }
    });

    let id_for_interrupt = id;
    let state_for_interrupt = state.clone();
    let data_for_interrupt = Arc::clone(&data);
    let api_for_interrupt = Arc::clone(&api);
    let dir_for_interrupt = Arc::clone(&directory);
    let lang_for_interrupt = language;
    let toast_for_interrupt = on_toast;

    let interrupt = Arc::new(move |options: InterruptOptions| -> BoxFuture<()> {
        let id = id_for_interrupt.clone();
        let state = state_for_interrupt.clone();
        let data = Arc::clone(&data_for_interrupt);
        let api = Arc::clone(&api_for_interrupt);
        let directory = Arc::clone(&dir_for_interrupt);
        let language = lang_for_interrupt.clone();
        let on_toast = Arc::clone(&toast_for_interrupt);

        Box::pin(async move {
            let candidate = if options.take_back
                && is_composer_empty(&state)
                && data.session_pending_list(&id).is_empty()
            {
                let messages = data.session_message_list(&id);
                unanswered_prompt(&messages).cloned()
            } else {
                None
            };

            let stop = api.interrupt(&id, true).await.ok();
            let Some(candidate) = candidate else {
                return;
            };
            if !stop.is_some_and(|s| s.interrupted) {
                return;
            }

            let dir = (directory)();
            let outcome: Result<(), String> = async {
                api.wait(&id).await?;
                let mut page = api.message_list_desc(&id, 20).await?;
                page.reverse();
                let Some(message) = unanswered_prompt(&page) else {
                    return Ok(());
                };
                if message.id != candidate.id
                    || !is_composer_empty(&state)
                    || !data.session_pending_list(&id).is_empty()
                {
                    return Ok(());
                }
                api.revert_stage(&id, message.id.as_str(), false).await?;
                if !is_composer_empty(&state) {
                    api.revert_clear(&id).await?;
                    return Ok(());
                }
                let source = user_message_to_prompt_source(message);
                let attachment_label = language.t("common.attachment", None);
                let restored = extract_prompt_from_message(
                    &source,
                    Some(ExtractPromptOptions {
                        directory: Some(&dir),
                        attachment_name: Some(&attachment_label),
                    }),
                );
                let context = extract_prompt_context(&source, Some(&dir));
                let cursor = prompt_length(&restored);
                state.set(restored, Some(cursor));
                let mut combined = context.comments;
                combined.extend(context.files.into_iter().map(ContextItem::File));
                replace_context_items(&state, combined);
                Ok(())
            }
            .await;

            if let Err(error) = outcome {
                on_toast(language.t("common.requestFailed", None), error);
            }
        })
    });

    ActiveSessionComposerAdapter {
        adapter: ActiveComposerAdapter {
            state,
            controls: input.controls,
            working,
            session,
            interrupt,
            submitted: input.submitted,
        },
        ready: input.ready,
        reasoning: create_composer_reasoning(),
        set_editor: input.set_editor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::schema::TextPart;
    use crate::composer::submit::{ComposerControlsSnapshot, create_memory_composer_state};
    use crate::schema::{agent, model, money, prompt, schema::DateTimeUtcFromMillis, token_usage};
    use serde_json::json;
    use std::sync::Mutex;

    fn make_user(id: &str, text: &str) -> session_message::User {
        session_message::User {
            id: session_message::ID::make(id),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    fn make_assistant(content: Vec<session_message::AssistantContent>) -> session_message::Info {
        session_message::Info::Assistant(Box::new(session_message::Assistant {
            id: session_message::ID::make("msg_ast"),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("claude"),
                provider_id: crate::schema::provider::ID::make("anthropic"),
                variant: None,
                connection: None,
            },
            content,
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: Some(money::USD::ZERO),
            cost_assessment: None,
            tokens: Some(token_usage::Info::default()),
            error: None,
            retry: None,
            time: session_message::AssistantTime {
                created: DateTimeUtcFromMillis(2),
                first: None,
                streamed: None,
                completed: None,
            },
        }))
    }

    #[test]
    fn unanswered_prompt_ignores_reasoning_and_whitespace_but_stops_on_text_tool_or_shell() {
        let u1 = make_user("msg_u1", "hello");
        let reasoning_only = make_assistant(vec![session_message::AssistantContent::Reasoning(
            session_message::AssistantReasoning {
                text: "thinking".to_owned(),
                state: None,
                time: None,
            },
        )]);
        let blank_text = make_assistant(vec![session_message::AssistantContent::Text(
            session_message::AssistantText {
                text: "   \n ".to_owned(),
                state: None,
            },
        )]);
        assert_eq!(
            unanswered_prompt(&[
                session_message::Info::User(u1.clone()),
                reasoning_only.clone(),
                blank_text,
            ])
            .map(|u| u.id.as_str()),
            Some("msg_u1")
        );

        let answered_text = make_assistant(vec![session_message::AssistantContent::Text(
            session_message::AssistantText {
                text: "done".to_owned(),
                state: None,
            },
        )]);
        assert!(
            unanswered_prompt(&[session_message::Info::User(u1.clone()), answered_text]).is_none()
        );

        let synthetic = session_message::Info::Synthetic(session_message::Synthetic {
            id: session_message::ID::make("msg_syn"),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(3),
            },
            text: "finished".to_owned(),
            description: None,
        });
        assert!(unanswered_prompt(&[session_message::Info::User(u1), synthetic]).is_none());
    }

    struct StubData {
        status: Mutex<SessionRunStatus>,
        messages: Mutex<Vec<session_message::Info>>,
        pending: Mutex<Vec<String>>,
        inputs: Mutex<Vec<String>>,
    }

    impl ActiveComposerData for StubData {
        fn session_status(&self, _session_id: &str) -> SessionRunStatus {
            *self.status.lock().unwrap()
        }
        fn session_current(&self, _session_id: &str) -> Option<SessionCurrentState> {
            None
        }
        fn session_input_has(&self, _session_id: &str, message_id: &str) -> bool {
            self.inputs.lock().unwrap().iter().any(|id| id == message_id)
        }
        fn session_message_get(&self, _session_id: &str, message_id: &str) -> bool {
            self.messages.lock().unwrap().iter().any(|m| match m {
                session_message::Info::User(u) => u.id.as_str() == message_id,
                _ => false,
            })
        }
        fn session_message_list(&self, _session_id: &str) -> Vec<session_message::Info> {
            self.messages.lock().unwrap().clone()
        }
        fn session_pending_list(&self, _session_id: &str) -> Vec<String> {
            self.pending.lock().unwrap().clone()
        }
        fn set_session_status(&self, _session_id: &str, status: SessionRunStatus) {
            *self.status.lock().unwrap() = status;
        }
    }

    struct StubApi {
        interrupted: bool,
        page_desc: Mutex<Vec<session_message::Info>>,
        fail_stage: Option<String>,
        calls: Mutex<Vec<String>>,
        on_stage: Option<Arc<dyn Fn() + Send + Sync>>,
    }

    impl ActiveComposerSessionApi for StubApi {
        fn interrupt(
            &self,
            session_id: &str,
            resume: bool,
        ) -> BoxFuture<Result<InterruptOutcome, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("interrupt:{session_id}:{resume}"));
            let interrupted = self.interrupted;
            Box::pin(async move { Ok(InterruptOutcome { interrupted }) })
        }

        fn wait(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(format!("wait:{session_id}"));
            Box::pin(async { Ok(()) })
        }

        fn message_list_desc(
            &self,
            session_id: &str,
            limit: usize,
        ) -> BoxFuture<Result<Vec<session_message::Info>, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("list:{session_id}:{limit}"));
            let data = self.page_desc.lock().unwrap().clone();
            Box::pin(async move { Ok(data) })
        }

        fn revert_stage(
            &self,
            session_id: &str,
            message_id: &str,
            files: bool,
        ) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("stage:{session_id}:{message_id}:{files}"));
            if let Some(ref hook) = self.on_stage {
                hook();
            }
            let fail = self.fail_stage.clone();
            Box::pin(async move {
                match fail {
                    Some(err) => Err(err),
                    None => Ok(()),
                }
            })
        }

        fn revert_clear(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("clear:{session_id}"));
            Box::pin(async { Ok(()) })
        }
    }

    fn noop_transport() -> ActiveComposerTransport {
        ActiveComposerTransport {
            handoff: None,
            switch_agent: Arc::new(|_| Box::pin(async { Ok(()) })),
            switch_model: Arc::new(|_| Box::pin(async { Ok(()) })),
            shell: Arc::new(|_| Box::pin(async { Ok(()) })),
            command: Arc::new(|_| Box::pin(async { Ok(()) })),
            revert_commit: Arc::new(|_| Box::pin(async { Ok(()) })),
            file_list: Arc::new(|_| Box::pin(async { Ok(Vec::new()) })),
            prompt: Arc::new(|_| Box::pin(async { Ok(()) })),
        }
    }

    fn noop_controls() -> ControlsAccessor {
        Arc::new(|| ComposerControlsSnapshot {
            agent_current: None,
            model_current: None,
            variant_current: None,
            model_loading: false,
            track_session_commit: None,
        })
    }

    #[tokio::test]
    async fn interrupt_take_back_restores_prompt_and_context_when_draft_stays_empty() {
        let mut user = make_user("msg_u1", "take me back");
        user.files = Some(vec![prompt::FileAttachment {
            data: prompt::Base64::parse("").unwrap(),
            mime: "text/plain".to_owned(),
            source: FileSource::Uri {
                uri: "file:///repo/src/lib.rs".to_owned(),
            },
            name: Some("lib.rs".to_owned()),
            description: None,
            mention: None,
        }]);
        user.metadata = json!({
            "displayText": "take me back",
            "comments": [
                {
                    "path": "src/app.ts",
                    "comment": "check this",
                    "selection": { "startLine": 1, "startChar": 0, "endLine": 1, "endChar": 4 },
                    "origin": "review"
                }
            ]
        })
        .as_object()
        .cloned();

        let data = Arc::new(StubData {
            status: Mutex::new(SessionRunStatus::Running),
            messages: Mutex::new(vec![session_message::Info::User(user.clone())]),
            pending: Mutex::new(Vec::new()),
            inputs: Mutex::new(vec!["msg_u1".to_owned()]),
        });
        let api = Arc::new(StubApi {
            interrupted: true,
            page_desc: Mutex::new(vec![session_message::Info::User(user)]),
            fail_stage: None,
            calls: Mutex::new(Vec::new()),
            on_stage: None,
        });
        let state = create_memory_composer_state(None);
        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let bundle = create_active_composer_adapter(ActiveComposerAdapterInput {
            session_id: "ses_1".to_owned(),
            state: state.clone(),
            ready: Arc::new(|| true),
            controls: noop_controls(),
            submitted: Arc::new(|| {}),
            set_editor: Arc::new(|| {}),
            data: Arc::clone(&data) as Arc<dyn ActiveComposerData>,
            api: Arc::clone(&api) as Arc<dyn ActiveComposerSessionApi>,
            transport: noop_transport(),
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(move |title, desc| {
                toasts_cb.lock().unwrap().push((title, desc));
            }),
        });

        assert_eq!(bundle.kind(), "active-session");
        assert!((bundle.adapter.working)());
        assert!(((bundle.adapter.session)().admitted)("msg_u1"));

        (bundle.adapter.interrupt)(InterruptOptions { take_back: true }).await;

        assert_eq!(
            *api.calls.lock().unwrap(),
            vec![
                "interrupt:ses_1:true",
                "wait:ses_1",
                "list:ses_1:20",
                "stage:ses_1:msg_u1:false",
            ]
        );
        assert!(matches!(
            &state.current()[0],
            ContentPart::Text(t) if t.content == "take me back"
        ));
        assert_eq!(state.cursor(), Some(12));
        assert_eq!(state.context_items().len(), 2);
        assert!(toasts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn interrupt_clears_staged_revert_if_user_starts_typing_and_toasts_on_error() {
        let user = make_user("msg_u1", "take me back");
        let data = Arc::new(StubData {
            status: Mutex::new(SessionRunStatus::Running),
            messages: Mutex::new(vec![session_message::Info::User(user.clone())]),
            pending: Mutex::new(Vec::new()),
            inputs: Mutex::new(Vec::new()),
        });
        let state = create_memory_composer_state(None);
        let state_during_stage = state.clone();
        let api = Arc::new(StubApi {
            interrupted: true,
            page_desc: Mutex::new(vec![session_message::Info::User(user.clone())]),
            fail_stage: None,
            calls: Mutex::new(Vec::new()),
            on_stage: Some(Arc::new(move || {
                state_during_stage.set(
                    vec![ContentPart::Text(TextPart {
                        content: "typed mid-revert".to_owned(),
                        start: 0.0,
                        end: 16.0,
                    })],
                    Some(16),
                );
            })),
        });

        let bundle = create_active_composer_adapter(ActiveComposerAdapterInput {
            session_id: "ses_1".to_owned(),
            state: state.clone(),
            ready: Arc::new(|| true),
            controls: noop_controls(),
            submitted: Arc::new(|| {}),
            set_editor: Arc::new(|| {}),
            data: Arc::clone(&data) as Arc<dyn ActiveComposerData>,
            api: Arc::clone(&api) as Arc<dyn ActiveComposerSessionApi>,
            transport: noop_transport(),
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        (bundle.adapter.interrupt)(InterruptOptions { take_back: true }).await;
        assert!(api.calls.lock().unwrap().contains(&"clear:ses_1".to_owned()));
        assert!(matches!(
            &state.current()[0],
            ContentPart::Text(t) if t.content == "typed mid-revert"
        ));

        // Failure during revert emits a toast.
        let empty_state = create_memory_composer_state(None);
        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let failing_api = Arc::new(StubApi {
            interrupted: true,
            page_desc: Mutex::new(vec![session_message::Info::User(user)]),
            fail_stage: Some("server offline".to_owned()),
            calls: Mutex::new(Vec::new()),
            on_stage: None,
        });
        let bundle2 = create_active_composer_adapter(ActiveComposerAdapterInput {
            session_id: "ses_1".to_owned(),
            state: empty_state,
            ready: Arc::new(|| true),
            controls: noop_controls(),
            submitted: Arc::new(|| {}),
            set_editor: Arc::new(|| {}),
            data: data as Arc<dyn ActiveComposerData>,
            api: failing_api as Arc<dyn ActiveComposerSessionApi>,
            transport: noop_transport(),
            directory: Arc::new(|| "/repo".to_owned()),
            language: LanguageContext::default(),
            on_toast: Arc::new(move |t, d| toasts_cb.lock().unwrap().push((t, d))),
        });

        (bundle2.adapter.interrupt)(InterruptOptions { take_back: true }).await;
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![("Request failed".to_owned(), "server offline".to_owned())]
        );
    }
}
