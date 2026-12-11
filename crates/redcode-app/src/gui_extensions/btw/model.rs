//! 1:1 port of `packages/gui-extensions/src/btw/model.ts`.

use crate::gui_extensions::sdk::AbortSignal;
use crate::util::uuid::uuid;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;

pub const BTW_INSTRUCTIONS: &str = "The user is asking a quick side question about the conversation so far. Answer directly and concisely in markdown from what you already know. Do not call any tools and do not take any actions.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BtwChat {
    pub id: String,
    pub question: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BtwChatsState {
    pub chats: Vec<BtwChat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BtwOpenTabMode {
    Open,
    Preview,
    Append,
    Select,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BtwOpenOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<BtwOpenTabMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtwGenerateInput {
    pub session_id: String,
    pub prompt: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BtwGenerateResult {
    pub text: String,
}

pub type BtwGenerateFuture =
    Pin<Box<dyn Future<Output = Result<BtwGenerateResult, String>> + Send>>;
pub type BtwGenerateFn =
    Arc<dyn Fn(BtwGenerateInput, AbortSignal) -> BtwGenerateFuture + Send + Sync>;

pub trait BtwChatStore: Send + Sync {
    fn value(&self) -> Option<BtwChatsState>;
    fn update(&self, mutate: Box<dyn FnOnce(&mut BtwChatsState) + Send>);
}

#[derive(Clone)]
pub struct InMemoryBtwChatStore {
    state: Arc<Mutex<Option<BtwChatsState>>>,
}

impl Default for InMemoryBtwChatStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryBtwChatStore {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(Some(BtwChatsState::default()))),
        }
    }

    pub fn unloaded() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
        }
    }
}

impl BtwChatStore for InMemoryBtwChatStore {
    fn value(&self) -> Option<BtwChatsState> {
        self.state.lock().unwrap().clone()
    }

    fn update(&self, mutate: Box<dyn FnOnce(&mut BtwChatsState) + Send>) {
        let mut guard = self.state.lock().unwrap();
        let draft = guard.get_or_insert_with(BtwChatsState::default);
        mutate(draft);
    }
}

#[derive(Clone)]
pub struct BtwSession {
    pub key: String,
    pub id: String,
    pub generate: BtwGenerateFn,
}

impl BtwSession {
    pub fn new(
        key: impl Into<String>,
        id: impl Into<String>,
        generate: BtwGenerateFn,
    ) -> Self {
        Self {
            key: key.into(),
            id: id.into(),
            generate,
        }
    }
}

pub trait BtwContext: Send + Sync {
    fn id(&self) -> &str;
    fn signal(&self) -> AbortSignal;
    fn t(&self, key: &str) -> String;
    fn current_session(&self) -> Option<BtwSession>;
    fn chats_store(&self, session: &BtwSession) -> Arc<dyn BtwChatStore>;
    fn open_tab(&self, key: &str, session: &BtwSession, options: BtwOpenOptions);
    fn show_toast(&self, title: String);
}

struct ActiveRequest {
    token: u64,
    controller: AbortSignal,
}

struct BtwState {
    controllers: HashMap<String, ActiveRequest>,
    pending: Vec<String>,
}

struct BtwInner {
    ctx: Arc<dyn BtwContext>,
    state: Mutex<BtwState>,
    next_token: AtomicU64,
}

impl BtwInner {
    fn stop(&self, id: &str) {
        let controller = {
            let mut state = self.state.lock().unwrap();
            let removed = state.controllers.remove(id).map(|entry| entry.controller);
            state.pending.retain(|item| item != id);
            removed
        };
        if let Some(controller) = controller {
            controller.abort();
        }
    }

    fn stop_if_matching(&self, id: &str, token: u64) {
        let matches = {
            let state = self.state.lock().unwrap();
            state
                .controllers
                .get(id)
                .is_some_and(|entry| entry.token == token)
        };
        if matches {
            self.stop(id);
        }
    }

    fn is_pending(&self, id: &str) -> bool {
        self.state
            .lock()
            .unwrap()
            .pending
            .iter()
            .any(|item| item == id)
    }

    fn entry(&self, session: &BtwSession, id: &str) -> Option<BtwChat> {
        self.ctx
            .chats_store(session)
            .value()?
            .chats
            .into_iter()
            .find(|item| item.id == id)
    }
}

/// One-shot side questions per session, one tab each, stored until the tab closes.
#[derive(Clone)]
pub struct BtwModel {
    inner: Arc<BtwInner>,
}

impl BtwModel {
    pub fn saved(&self, session: &BtwSession) -> Arc<dyn BtwChatStore> {
        self.inner.ctx.chats_store(session)
    }

    pub fn pending(&self, id: &str) -> bool {
        self.inner.is_pending(id)
    }

    pub fn question(&self, session: &BtwSession, id: &str) -> Option<String> {
        self.inner.entry(session, id).map(|item| item.question)
    }

    pub fn answer(&self, session: &BtwSession, id: &str) -> Option<String> {
        self.inner.entry(session, id).and_then(|item| item.answer)
    }

    pub fn error(&self, session: &BtwSession, id: &str) -> bool {
        match self.inner.entry(session, id) {
            Some(item) => item.answer.is_none() && !self.pending(id),
            None => false,
        }
    }

    pub fn ask(&self, value: Option<&str>) -> Option<JoinHandle<()>> {
        let question = value.map(str::trim).unwrap_or("");

        if question.is_empty() {
            let title = self.inner.ctx.t("question.required");
            self.inner.ctx.show_toast(title);
            return None;
        }

        let session = self.inner.ctx.current_session()?;
        if session.id.is_empty() {
            return None;
        }

        let id = uuid();
        let chat_id = id.clone();
        let chat_question = question.to_owned();
        self.saved(&session).update(Box::new(move |draft| {
            draft.chats.push(BtwChat {
                id: chat_id,
                question: chat_question,
                answer: None,
            });
        }));

        let tab_key = format!("{}:{id}", self.inner.ctx.id());
        self.inner.ctx.open_tab(
            &tab_key,
            &session,
            BtwOpenOptions {
                tab: Some(BtwOpenTabMode::Select),
                background: None,
            },
        );

        self.start_request(session, id, question.to_owned())
    }

    pub fn retry(&self, session: &BtwSession, id: &str) -> Option<JoinHandle<()>> {
        let question = self.question(session, id)?;
        if question.is_empty() {
            return None;
        }
        self.start_request(session.clone(), id.to_owned(), question)
    }

    /// Closing a tab forgets its question and answer.
    pub fn remove(&self, session: &BtwSession, id: &str) {
        self.inner.stop(id);
        let remove_id = id.to_owned();
        self.saved(session).update(Box::new(move |draft| {
            draft.chats.retain(|item| item.id != remove_id);
        }));
    }

    /// Aborts every in-flight question when the extension disposes (mirrors `onCleanup`).
    pub fn dispose(&self) {
        let ids: Vec<String> = self
            .inner
            .state
            .lock()
            .unwrap()
            .controllers
            .keys()
            .cloned()
            .collect();
        for id in ids {
            self.inner.stop(&id);
        }
    }

    // Takes the question rather than reading it back, because a new chat's write may still wait for the store to load.
    fn start_request(
        &self,
        session: BtwSession,
        id: String,
        question: String,
    ) -> Option<JoinHandle<()>> {
        let controller = AbortSignal::new();
        let token = self.inner.next_token.fetch_add(1, Ordering::SeqCst) + 1;

        {
            let mut state = self.inner.state.lock().unwrap();
            if state.pending.iter().any(|item| item == &id) {
                return None;
            }
            state.controllers.insert(
                id.clone(),
                ActiveRequest {
                    token,
                    controller: controller.clone(),
                },
            );
            state.pending.push(id.clone());
        }

        let inner = Arc::clone(&self.inner);
        let store = inner.ctx.chats_store(&session);
        let input = BtwGenerateInput {
            session_id: session.id.clone(),
            prompt: format!("{BTW_INSTRUCTIONS}\n\n{question}"),
        };
        let fut = (session.generate)(input, controller.clone());

        let task = async move {
            let outcome = fut.await;
            if let Ok(result) = outcome
                && !inner.ctx.signal().is_aborted()
                && !controller.is_aborted()
            {
                let answer = result.text.trim().to_owned();
                let target_id = id.clone();
                store.update(Box::new(move |draft| {
                    if let Some(chat) = draft.chats.iter_mut().find(|item| item.id == target_id) {
                        chat.answer = Some(answer);
                    }
                }));
            }
            // A missing answer is the retry state; no transient error flag is stored.
            inner.stop_if_matching(&id, token);
        };

        Some(tokio::spawn(task))
    }
}

/// One-shot side questions per session, one tab each, stored until the tab closes.
pub fn create_btw(ctx: Arc<dyn BtwContext>) -> BtwModel {
    BtwModel {
        inner: Arc::new(BtwInner {
            ctx,
            state: Mutex::new(BtwState {
                controllers: HashMap::new(),
                pending: Vec::new(),
            }),
            next_token: AtomicU64::new(0),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::btw::i18n::en::lookup;
    use tokio::sync::oneshot;

    struct MockBtwContext {
        id: String,
        signal: AbortSignal,
        session: Mutex<Option<BtwSession>>,
        stores: Mutex<HashMap<String, Arc<InMemoryBtwChatStore>>>,
        opened_tabs: Mutex<Vec<(String, String, BtwOpenOptions)>>,
        toasts: Mutex<Vec<String>>,
    }

    impl MockBtwContext {
        fn new(session: Option<BtwSession>) -> Self {
            Self {
                id: "btw".to_owned(),
                signal: AbortSignal::new(),
                session: Mutex::new(session),
                stores: Mutex::new(HashMap::new()),
                opened_tabs: Mutex::new(Vec::new()),
                toasts: Mutex::new(Vec::new()),
            }
        }
    }

    impl BtwContext for MockBtwContext {
        fn id(&self) -> &str {
            &self.id
        }

        fn signal(&self) -> AbortSignal {
            self.signal.clone()
        }

        fn t(&self, key: &str) -> String {
            lookup(key).unwrap_or(key).to_owned()
        }

        fn current_session(&self) -> Option<BtwSession> {
            self.session.lock().unwrap().clone()
        }

        fn chats_store(&self, session: &BtwSession) -> Arc<dyn BtwChatStore> {
            let mut stores = self.stores.lock().unwrap();
            let store = stores
                .entry(session.key.clone())
                .or_insert_with(|| Arc::new(InMemoryBtwChatStore::new()));
            Arc::clone(store) as Arc<dyn BtwChatStore>
        }

        fn open_tab(&self, key: &str, session: &BtwSession, options: BtwOpenOptions) {
            self.opened_tabs
                .lock()
                .unwrap()
                .push((key.to_owned(), session.key.clone(), options));
        }

        fn show_toast(&self, title: String) {
            self.toasts.lock().unwrap().push(title);
        }
    }

    #[tokio::test]
    async fn empty_question_shows_toast_and_missing_session_noops() {
        let ctx = Arc::new(MockBtwContext::new(None));
        let btw = create_btw(ctx.clone());

        assert!(btw.ask(None).is_none());
        assert!(btw.ask(Some("   ")).is_none());
        assert_eq!(
            *ctx.toasts.lock().unwrap(),
            vec![
                "Add a question after /btw".to_owned(),
                "Add a question after /btw".to_owned(),
            ]
        );

        // Non-empty question with no active session does nothing and shows no toast.
        assert!(btw.ask(Some("What is this?")).is_none());
        assert_eq!(ctx.toasts.lock().unwrap().len(), 2);
        assert!(ctx.opened_tabs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn ask_records_chat_opens_tab_and_stores_trimmed_answer() {
        let captured_prompts = Arc::new(Mutex::new(Vec::new()));
        let prompts_ref = Arc::clone(&captured_prompts);
        let session = BtwSession::new(
            "local\nsess-1",
            "sess-1",
            Arc::new(move |input, _signal| {
                prompts_ref.lock().unwrap().push(input);
                Box::pin(async {
                    Ok(BtwGenerateResult {
                        text: "  42 is the answer. \n".to_owned(),
                    })
                })
            }),
        );
        let ctx = Arc::new(MockBtwContext::new(Some(session.clone())));
        let btw = create_btw(ctx.clone());

        let handle = btw.ask(Some("  What is the answer?  ")).unwrap();
        handle.await.unwrap();

        let chats = btw.saved(&session).value().unwrap().chats;
        assert_eq!(chats.len(), 1);
        let chat_id = chats[0].id.clone();

        assert_eq!(
            btw.question(&session, &chat_id).as_deref(),
            Some("What is the answer?")
        );
        assert_eq!(
            btw.answer(&session, &chat_id).as_deref(),
            Some("42 is the answer.")
        );
        assert!(!btw.pending(&chat_id));
        assert!(!btw.error(&session, &chat_id));

        let opened = ctx.opened_tabs.lock().unwrap().clone();
        assert_eq!(
            opened,
            vec![(
                format!("btw:{chat_id}"),
                "local\nsess-1".to_owned(),
                BtwOpenOptions {
                    tab: Some(BtwOpenTabMode::Select),
                    background: None,
                },
            )]
        );

        let prompts = captured_prompts.lock().unwrap().clone();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].session_id, "sess-1");
        assert_eq!(
            prompts[0].prompt,
            format!("{BTW_INSTRUCTIONS}\n\nWhat is the answer?")
        );
    }

    #[tokio::test]
    async fn failed_generation_enters_retry_state_and_retry_recovers() {
        let attempt = Arc::new(AtomicU64::new(0));
        let attempt_ref = Arc::clone(&attempt);
        let session = BtwSession::new(
            "local\nsess-2",
            "sess-2",
            Arc::new(move |_input, _signal| {
                let n = attempt_ref.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    if n == 0 {
                        Err("network failed".to_owned())
                    } else {
                        Ok(BtwGenerateResult {
                            text: "Recovered answer".to_owned(),
                        })
                    }
                })
            }),
        );
        let ctx = Arc::new(MockBtwContext::new(Some(session.clone())));
        let btw = create_btw(ctx);

        btw.ask(Some("Explain error")).unwrap().await.unwrap();
        let chat_id = btw.saved(&session).value().unwrap().chats[0].id.clone();

        assert!(!btw.pending(&chat_id));
        assert_eq!(btw.answer(&session, &chat_id), None);
        assert!(btw.error(&session, &chat_id));

        btw.retry(&session, &chat_id).unwrap().await.unwrap();
        assert!(!btw.error(&session, &chat_id));
        assert_eq!(
            btw.answer(&session, &chat_id).as_deref(),
            Some("Recovered answer")
        );
    }

    #[tokio::test]
    async fn remove_and_dispose_abort_in_flight_requests() {
        let (tx, rx) = oneshot::channel::<()>();
        let rx = Arc::new(Mutex::new(Some(rx)));
        let aborted = Arc::new(Mutex::new(false));
        let aborted_ref = Arc::clone(&aborted);

        let session = BtwSession::new(
            "local\nsess-3",
            "sess-3",
            Arc::new(move |_input, signal| {
                let rx = rx.lock().unwrap().take();
                let aborted_ref = Arc::clone(&aborted_ref);
                Box::pin(async move {
                    if let Some(rx) = rx {
                        let _ = rx.await;
                    }
                    *aborted_ref.lock().unwrap() = signal.is_aborted();
                    Ok(BtwGenerateResult {
                        text: "late answer".to_owned(),
                    })
                })
            }),
        );
        let ctx = Arc::new(MockBtwContext::new(Some(session.clone())));
        let btw = create_btw(ctx);

        let handle = btw.ask(Some("Slow question")).unwrap();
        let chat_id = btw.saved(&session).value().unwrap().chats[0].id.clone();
        assert!(btw.pending(&chat_id));
        // Duplicate retry while pending is ignored
        assert!(btw.retry(&session, &chat_id).is_none());

        btw.dispose();
        assert!(!btw.pending(&chat_id));
        assert!(btw.error(&session, &chat_id));

        let _ = tx.send(());
        handle.await.unwrap();
        assert!(*aborted.lock().unwrap());
        // Aborted response must not overwrite the answer
        assert_eq!(btw.answer(&session, &chat_id), None);

        // Removing the chat deletes it from the store
        btw.remove(&session, &chat_id);
        assert!(btw.saved(&session).value().unwrap().chats.is_empty());
    }
}
