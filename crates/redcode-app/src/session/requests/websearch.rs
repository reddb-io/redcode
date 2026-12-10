//! 1:1 port of `packages/app/src/session/requests/websearch.ts`.

use crate::schema::form::{Answer, Field, Info as FormInfo, OptionItem as FormOption, StringField, Value};
use anyhow::Result;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Clone, Debug, PartialEq)]
pub struct SessionFormReplyInput {
    pub session_id: String,
    pub form_id: String,
    pub answer: Answer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WebSearchEvent {
    FormCreated {
        form: FormInfo,
    },
    FormCancelled {
        id: String,
        session_id: String,
    },
    FormReplied {
        id: String,
        session_id: String,
        answer: Answer,
    },
    Other,
}

pub type EventListener = Arc<dyn Fn(&WebSearchEvent) + Send + Sync>;
pub type UnsubscribeFn = Box<dyn FnOnce() + Send>;

pub trait WebSearchEventSource: Send + Sync {
    fn listen(&self, listener: EventListener) -> UnsubscribeFn;
}

#[derive(Clone, Debug, Default)]
pub struct AbortSignal {
    aborted: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl AbortSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }

    pub fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_aborted() {
                return;
            }
            notified.await;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebSearchSelection {
    Disable,
    Provider(String),
}

pub fn web_search_provider_field(form: &FormInfo) -> Option<&StringField> {
    form.fields.iter().find_map(|field| match field {
        Field::String(sf) if sf.key == "provider" && sf.options.is_some() => Some(sf),
        _ => None,
    })
}

/// Stateful controller mirroring `createWebSearchRequest`.
pub struct WebSearchRequestModel {
    selected: String,
    sending: Option<(FormInfo, AbortSignal)>,
    error: bool,
    options: Vec<FormOption>,
    loading: bool,
    load_failed: bool,
    connected: bool,
    current_request: Option<FormInfo>,
}

impl WebSearchRequestModel {
    pub fn new(connected: bool) -> Self {
        Self {
            selected: "random".into(),
            sending: None,
            error: false,
            options: Vec::new(),
            loading: false,
            load_failed: false,
            connected,
            current_request: None,
        }
    }

    pub fn request(&self) -> Option<&FormInfo> {
        self.sending
            .as_ref()
            .map(|(f, _)| f)
            .or(self.current_request.as_ref())
    }

    pub fn specific(&self) -> bool {
        self.request()
            .is_some_and(|form| web_search_provider_field(form).is_some())
    }

    pub fn options(&self) -> &[FormOption] {
        if self.load_failed {
            &[]
        } else {
            &self.options
        }
    }

    pub fn selected(&self) -> Option<&str> {
        if !self.specific() {
            return Some(&self.selected);
        }
        let opts = self.options();
        if opts.iter().any(|o| o.value == self.selected) {
            Some(&self.selected)
        } else {
            opts.first().map(|o| o.value.as_str())
        }
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn load_failed(&self) -> bool {
        self.load_failed
    }

    pub fn failed(&self) -> bool {
        self.error
    }

    pub fn sending(&self) -> bool {
        self.sending.is_some()
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn select(&mut self, value: impl Into<String>) {
        self.selected = value.into();
        self.error = false;
    }

    pub fn set_connected(&mut self, connected: bool) {
        if self.connected != connected {
            self.connected = connected;
            self.reset_on_owner_or_connection_change();
        }
    }

    pub fn set_request(&mut self, form: Option<FormInfo>) {
        let changed = self.current_request.as_ref().map(|f| f.id.as_str())
            != form.as_ref().map(|f| f.id.as_str());
        self.current_request = form;
        if changed
            && self.sending.is_none()
            && let Some(form) = &self.current_request
            && web_search_provider_field(form).is_none()
        {
            self.selected = "random".into();
            self.error = false;
        }
    }

    pub fn reset_on_owner_or_connection_change(&mut self) {
        if let Some((_, abort)) = self.sending.take() {
            abort.abort();
        }
        self.selected = "random".into();
        self.error = false;
    }
}

pub fn create_web_search_request(connected: bool) -> WebSearchRequestModel {
    WebSearchRequestModel::new(connected)
}

pub struct ReplyWebSearchInput<F>
where
    F: Fn(SessionFormReplyInput) -> BoxFuture<Result<()>> + Send + Sync,
{
    pub form: FormInfo,
    pub selection: WebSearchSelection,
    pub signal: AbortSignal,
    pub reply: F,
    pub events: Arc<dyn WebSearchEventSource>,
}

pub async fn reply_web_search<F>(input: ReplyWebSearchInput<F>) -> Result<()>
where
    F: Fn(SessionFormReplyInput) -> BoxFuture<Result<()>> + Send + Sync,
{
    if input.signal.is_aborted() {
        return Ok(());
    }

    if web_search_provider_field(&input.form).is_some() {
        let WebSearchSelection::Provider(provider) = input.selection else {
            return Ok(());
        };
        return (input.reply)(SessionFormReplyInput {
            session_id: input.form.session_id,
            form_id: input.form.id.as_str().to_string(),
            answer: BTreeMap::from([("provider".into(), Value::String(provider))]),
        })
        .await;
    }

    match &input.selection {
        WebSearchSelection::Disable => {
            return (input.reply)(SessionFormReplyInput {
                session_id: input.form.session_id,
                form_id: input.form.id.as_str().to_string(),
                answer: BTreeMap::from([("choice".into(), Value::String("disable".into()))]),
            })
            .await;
        }
        WebSearchSelection::Provider(p) if p == "random" => {
            return (input.reply)(SessionFormReplyInput {
                session_id: input.form.session_id,
                form_id: input.form.id.as_str().to_string(),
                answer: BTreeMap::from([("choice".into(), Value::String("allow".into()))]),
            })
            .await;
        }
        WebSearchSelection::Provider(_) => {}
    }

    let WebSearchSelection::Provider(chosen_provider) = input.selection else {
        unreachable!()
    };

    let (tx, rx) = oneshot::channel::<Option<FormInfo>>();
    let sender = Arc::new(Mutex::new(Some(tx)));
    let expected_session = input.form.session_id.clone();
    let expected_form_id = input.form.id.as_str().to_string();

    let sender_for_events = sender.clone();
    let stop = input.events.listen(Arc::new(move |event| match event {
        WebSearchEvent::FormCreated { form } => {
            let is_ws = form
                .metadata
                .as_ref()
                .and_then(|m| m.get("kind"))
                .and_then(serde_json::Value::as_str)
                == Some("websearch.provider");
            if form.session_id != expected_session
                || form.id.as_str() == expected_form_id
                || !is_ws
                || web_search_provider_field(form).is_none()
            {
                return;
            }
            if let Some(tx) = sender_for_events.lock().unwrap().take() {
                let _ = tx.send(Some(form.clone()));
            }
        }
        WebSearchEvent::FormCancelled { id, .. } if id == &expected_form_id => {
            if let Some(tx) = sender_for_events.lock().unwrap().take() {
                let _ = tx.send(None);
            }
        }
        WebSearchEvent::FormReplied { id, answer, .. }
            if id == &expected_form_id
                && answer.get("choice") != Some(&Value::String("choose".into())) =>
        {
            if let Some(tx) = sender_for_events.lock().unwrap().take() {
                let _ = tx.send(None);
            }
        }
        _ => {}
    }));

    struct Cleanup(Option<UnsubscribeFn>);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            if let Some(stop) = self.0.take() {
                stop();
            }
        }
    }
    let _cleanup = Cleanup(Some(stop));

    let first_reply = (input.reply)(SessionFormReplyInput {
        session_id: input.form.session_id.clone(),
        form_id: input.form.id.as_str().to_string(),
        answer: BTreeMap::from([("choice".into(), Value::String("choose".into()))]),
    });

    let wait_next = async {
        let form = tokio::select! {
            res = rx => res.ok().flatten(),
            () = input.signal.cancelled() => None,
        };
        Ok::<Option<FormInfo>, anyhow::Error>(form)
    };

    let ((), next_form) = tokio::try_join!(first_reply, wait_next)?;

    let Some(form) = next_form else {
        return Ok(());
    };
    if input.signal.is_aborted() {
        return Ok(());
    }
    let has_option = web_search_provider_field(&form)
        .and_then(|f| f.options.as_ref())
        .is_some_and(|opts| opts.iter().any(|opt| opt.value == chosen_provider));
    if !has_option {
        return Ok(());
    }

    (input.reply)(SessionFormReplyInput {
        session_id: form.session_id,
        form_id: form.id.as_str().to_string(),
        answer: BTreeMap::from([("provider".into(), Value::String(chosen_provider))]),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form::ID as FormID;
    use anyhow::anyhow;
    use serde_json::{Map, json};
    use std::sync::atomic::AtomicU64;

    fn consent_form() -> FormInfo {
        let mut meta = Map::new();
        meta.insert("kind".into(), json!("websearch.provider"));
        FormInfo {
            id: FormID::parse("frm_consent").unwrap(),
            session_id: "ses_child".into(),
            title: "Web Search".into(),
            metadata: Some(meta),
            fields: vec![Field::String(StringField {
                key: "choice".into(),
                required: Some(true),
                custom: Some(false),
                ..Default::default()
            })],
        }
    }

    fn provider_form() -> FormInfo {
        let mut form = consent_form();
        form.id = FormID::parse("frm_provider").unwrap();
        form.fields = vec![Field::String(StringField {
            key: "provider".into(),
            required: Some(true),
            custom: Some(false),
            options: Some(vec![
                FormOption {
                    value: "exa".into(),
                    label: "Exa".into(),
                    description: None,
                },
                FormOption {
                    value: "parallel".into(),
                    label: "Parallel".into(),
                    description: None,
                },
            ]),
            ..Default::default()
        })];
        form
    }

    struct MockEventBus {
        next_id: AtomicU64,
        listeners: Arc<Mutex<BTreeMap<u64, EventListener>>>,
    }

    impl MockEventBus {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                next_id: AtomicU64::new(1),
                listeners: Arc::new(Mutex::new(BTreeMap::new())),
            })
        }

        fn emit(&self, event: WebSearchEvent) {
            let list: Vec<EventListener> = self.listeners.lock().unwrap().values().cloned().collect();
            for listener in list {
                listener(&event);
            }
        }

        fn listener_count(&self) -> usize {
            self.listeners.lock().unwrap().len()
        }
    }

    impl WebSearchEventSource for MockEventBus {
        fn listen(&self, listener: EventListener) -> UnsubscribeFn {
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            self.listeners.lock().unwrap().insert(id, listener);
            let listeners = self.listeners.clone();
            Box::new(move || {
                listeners.lock().unwrap().remove(&id);
            })
        }
    }

    #[tokio::test]
    async fn submits_random_and_false_without_a_second_form() {
        for (selection, choice) in [
            (WebSearchSelection::Provider("random".into()), "allow"),
            (WebSearchSelection::Disable, "disable"),
        ] {
            let bus = MockEventBus::new();
            let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
            let replies_ref = replies.clone();
            reply_web_search(ReplyWebSearchInput {
                form: consent_form(),
                selection,
                signal: AbortSignal::new(),
                events: bus.clone(),
                reply: move |r| {
                    let replies_ref = replies_ref.clone();
                    Box::pin(async move {
                        replies_ref.lock().unwrap().push(r);
                        Ok(())
                    })
                },
            })
            .await
            .unwrap();

            assert_eq!(
                *replies.lock().unwrap(),
                vec![SessionFormReplyInput {
                    session_id: "ses_child".into(),
                    form_id: "frm_consent".into(),
                    answer: BTreeMap::from([("choice".into(), Value::String(choice.into()))]),
                }]
            );
            assert_eq!(bus.listener_count(), 0);
        }
    }

    #[tokio::test]
    async fn subscribes_before_the_first_reply_and_answers_the_owning_sessions_provider_form() {
        let bus = MockEventBus::new();
        let bus_for_reply = bus.clone();
        let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
        let replies_ref = replies.clone();

        reply_web_search(ReplyWebSearchInput {
            form: consent_form(),
            selection: WebSearchSelection::Provider("parallel".into()),
            signal: AbortSignal::new(),
            events: bus.clone(),
            reply: move |answer| {
                let replies_ref = replies_ref.clone();
                let bus_for_reply = bus_for_reply.clone();
                Box::pin(async move {
                    let is_choose =
                        answer.answer.get("choice") == Some(&Value::String("choose".into()));
                    replies_ref.lock().unwrap().push(answer);
                    if is_choose {
                        bus_for_reply.emit(WebSearchEvent::FormCreated {
                            form: provider_form(),
                        });
                    }
                    Ok(())
                })
            },
        })
        .await
        .unwrap();

        assert_eq!(
            *replies.lock().unwrap(),
            vec![
                SessionFormReplyInput {
                    session_id: "ses_child".into(),
                    form_id: "frm_consent".into(),
                    answer: BTreeMap::from([("choice".into(), Value::String("choose".into()))]),
                },
                SessionFormReplyInput {
                    session_id: "ses_child".into(),
                    form_id: "frm_provider".into(),
                    answer: BTreeMap::from([("provider".into(), Value::String("parallel".into()))]),
                },
            ]
        );
        assert_eq!(bus.listener_count(), 0);
    }

    #[tokio::test]
    async fn ignores_questions_other_sessions_and_repeated_consent_forms_during_handoff() {
        let bus = MockEventBus::new();
        let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
        let replies_ref = replies.clone();
        let bus_clone = bus.clone();

        let pending = tokio::spawn(async move {
            reply_web_search(ReplyWebSearchInput {
                form: consent_form(),
                selection: WebSearchSelection::Provider("exa".into()),
                signal: AbortSignal::new(),
                events: bus_clone,
                reply: move |r| {
                    let replies_ref = replies_ref.clone();
                    Box::pin(async move {
                        replies_ref.lock().unwrap().push(r);
                        Ok(())
                    })
                },
            })
            .await
            .unwrap();
        });

        while bus.listener_count() == 0 {
            tokio::task::yield_now().await;
        }

        let mut other_session = provider_form();
        other_session.session_id = "ses_other".into();
        bus.emit(WebSearchEvent::FormCreated {
            form: other_session,
        });

        let mut question = provider_form();
        question
            .metadata
            .as_mut()
            .unwrap()
            .insert("kind".into(), json!("question"));
        bus.emit(WebSearchEvent::FormCreated { form: question });

        bus.emit(WebSearchEvent::FormCreated {
            form: consent_form(),
        });
        bus.emit(WebSearchEvent::FormCreated {
            form: provider_form(),
        });

        pending.await.unwrap();
        let list = replies.lock().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].form_id, "frm_provider");
    }

    #[tokio::test]
    async fn leaves_a_changed_provider_list_for_explicit_confirmation() {
        let bus = MockEventBus::new();
        let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
        let replies_ref = replies.clone();
        let bus_clone = bus.clone();

        let pending = tokio::spawn(async move {
            reply_web_search(ReplyWebSearchInput {
                form: consent_form(),
                selection: WebSearchSelection::Provider("removed".into()),
                signal: AbortSignal::new(),
                events: bus_clone,
                reply: move |r| {
                    let replies_ref = replies_ref.clone();
                    Box::pin(async move {
                        replies_ref.lock().unwrap().push(r);
                        Ok(())
                    })
                },
            })
            .await
            .unwrap();
        });

        while bus.listener_count() == 0 {
            tokio::task::yield_now().await;
        }
        bus.emit(WebSearchEvent::FormCreated {
            form: provider_form(),
        });
        pending.await.unwrap();
        assert_eq!(replies.lock().unwrap().len(), 1);
        assert_eq!(bus.listener_count(), 0);
    }

    #[tokio::test]
    async fn supports_direct_entry_into_the_provider_form() {
        let bus = MockEventBus::new();
        let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
        let replies_ref = replies.clone();

        reply_web_search(ReplyWebSearchInput {
            form: provider_form(),
            selection: WebSearchSelection::Provider("exa".into()),
            signal: AbortSignal::new(),
            events: bus.clone(),
            reply: move |r| {
                let replies_ref = replies_ref.clone();
                Box::pin(async move {
                    replies_ref.lock().unwrap().push(r);
                    Ok(())
                })
            },
        })
        .await
        .unwrap();

        assert_eq!(
            *replies.lock().unwrap(),
            vec![SessionFormReplyInput {
                session_id: "ses_child".into(),
                form_id: "frm_provider".into(),
                answer: BTreeMap::from([("provider".into(), Value::String("exa".into()))]),
            }]
        );
        assert_eq!(bus.listener_count(), 0);
    }

    #[tokio::test]
    async fn does_not_misrepresent_cancelling_the_provider_form_as_disabling_search() {
        let bus = MockEventBus::new();
        let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
        let replies_ref = replies.clone();

        reply_web_search(ReplyWebSearchInput {
            form: provider_form(),
            selection: WebSearchSelection::Disable,
            signal: AbortSignal::new(),
            events: bus,
            reply: move |r| {
                let replies_ref = replies_ref.clone();
                Box::pin(async move {
                    replies_ref.lock().unwrap().push(r);
                    Ok(())
                })
            },
        })
        .await
        .unwrap();

        assert!(replies.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn ends_a_pending_handoff_on_cancel_other_client_and_abort() {
        for action in ["cancel", "other-client", "abort"] {
            let bus = MockEventBus::new();
            let replies = Arc::new(Mutex::new(Vec::<SessionFormReplyInput>::new()));
            let replies_ref = replies.clone();
            let signal = AbortSignal::new();
            let signal_for_task = signal.clone();
            let bus_clone = bus.clone();

            let pending = tokio::spawn(async move {
                reply_web_search(ReplyWebSearchInput {
                    form: consent_form(),
                    selection: WebSearchSelection::Provider("exa".into()),
                    signal: signal_for_task,
                    events: bus_clone,
                    reply: move |r| {
                        let replies_ref = replies_ref.clone();
                        Box::pin(async move {
                            replies_ref.lock().unwrap().push(r);
                            Ok(())
                        })
                    },
                })
                .await
                .unwrap();
            });

            while bus.listener_count() == 0 {
                tokio::task::yield_now().await;
            }
            match action {
                "cancel" => bus.emit(WebSearchEvent::FormCancelled {
                    id: "frm_consent".into(),
                    session_id: "ses_child".into(),
                }),
                "other-client" => bus.emit(WebSearchEvent::FormReplied {
                    id: "frm_consent".into(),
                    session_id: "ses_child".into(),
                    answer: BTreeMap::from([("choice".into(), Value::String("disable".into()))]),
                }),
                "abort" => signal.abort(),
                _ => unreachable!(),
            }
            pending.await.unwrap();
            bus.emit(WebSearchEvent::FormCreated {
                form: provider_form(),
            });
            assert_eq!(replies.lock().unwrap().len(), 1);
            assert_eq!(bus.listener_count(), 0);
        }
    }

    #[tokio::test]
    async fn propagates_a_failed_submission_and_cleans_up() {
        for failing in ["frm_consent", "frm_provider"] {
            let bus = MockEventBus::new();
            let bus_for_reply = bus.clone();
            let err = reply_web_search(ReplyWebSearchInput {
                form: consent_form(),
                selection: WebSearchSelection::Provider("exa".into()),
                signal: AbortSignal::new(),
                events: bus.clone(),
                reply: move |answer| {
                    let bus_for_reply = bus_for_reply.clone();
                    Box::pin(async move {
                        if answer.form_id == failing {
                            return Err(anyhow!("offline"));
                        }
                        bus_for_reply.emit(WebSearchEvent::FormCreated {
                            form: provider_form(),
                        });
                        Ok(())
                    })
                },
            })
            .await
            .unwrap_err();

            assert_eq!(err.to_string(), "offline");
            assert_eq!(bus.listener_count(), 0);
        }
    }
}
