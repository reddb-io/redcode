//! 1:1 port of `packages/app/src/session/timeline/model.ts`.

use crate::schema::session_message::{
    Compaction, Info as SessionMessageInfo, User as SessionMessageUser,
};
use anyhow::Result;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

pub const LEADING_TURN_PAGE_DELAY_MS: u64 = 200;
pub const LEADING_TURN_PAGE_LIMIT: usize = 3;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type OwnershipCurrentFn = Arc<dyn Fn() -> bool + Send + Sync>;

fn message_id(message: &SessionMessageInfo) -> &str {
    match message {
        SessionMessageInfo::AgentSwitched(m) => m.id.as_str(),
        SessionMessageInfo::ModelSwitched(m) => m.id.as_str(),
        SessionMessageInfo::LocationSwitched(m) => m.id.as_str(),
        SessionMessageInfo::User(m) => m.id.as_str(),
        SessionMessageInfo::Synthetic(m) => m.id.as_str(),
        SessionMessageInfo::System(m) => m.id.as_str(),
        SessionMessageInfo::Skill(m) => m.id.as_str(),
        SessionMessageInfo::Shell(m) => m.id.as_str(),
        SessionMessageInfo::Assistant(m) => m.id.as_str(),
        SessionMessageInfo::Compaction(m) => match m.as_ref() {
            Compaction::Running(c) => c.id.as_str(),
            Compaction::Completed(c) => c.id.as_str(),
            Compaction::Failed(c) => c.id.as_str(),
        },
        SessionMessageInfo::Idle(m) => m.id.as_str(),
    }
}

pub fn leading_turn_needs_parent(messages: &[SessionMessageInfo]) -> bool {
    let Some(assistant) = messages
        .iter()
        .position(|message| matches!(message, SessionMessageInfo::Assistant(_)))
    else {
        return false;
    };

    let boundary = messages.iter().position(|message| {
        matches!(
            message,
            SessionMessageInfo::User(_) | SessionMessageInfo::Shell(_)
        )
    });

    boundary.is_none_or(|index| assistant < index)
}

pub struct EnrichLeadingTurnInput<C, M, Mo, L, LM, P> {
    pub current: C,
    pub messages: M,
    pub more: Mo,
    pub loading: L,
    pub load_more: LM,
    pub pause: P,
    pub max_pages: usize,
}

pub async fn enrich_leading_turn<C, M, Mo, L, LM, LMFut, P, PFut>(
    mut input: EnrichLeadingTurnInput<C, M, Mo, L, LM, P>,
) -> Result<()>
where
    C: FnMut() -> bool,
    M: FnMut() -> Vec<SessionMessageInfo>,
    Mo: FnMut() -> bool,
    L: FnMut() -> bool,
    LM: FnMut() -> LMFut,
    LMFut: Future<Output = Result<()>>,
    P: FnMut() -> PFut,
    PFut: Future<Output = ()>,
{
    let mut pages = 0usize;
    loop {
        if !(input.current)()
            || pages >= input.max_pages
            || !leading_turn_needs_parent(&(input.messages)())
            || !(input.more)()
        {
            return Ok(());
        }

        (input.pause)().await;

        if !(input.current)()
            || !leading_turn_needs_parent(&(input.messages)())
            || !(input.more)()
        {
            return Ok(());
        }

        if (input.loading)() {
            continue;
        }

        (input.load_more)().await?;
        pages += 1;
    }
}

pub struct LoadOlderTimelineInput<S, Mo, L, LM, B, A> {
    pub session_id: S,
    pub more: Mo,
    pub loading: L,
    pub load_more: LM,
    pub before: Option<B>,
    pub after: Option<A>,
}

pub async fn load_older_timeline<S, Mo, L, LM, LMFut, B, A>(
    mut input: LoadOlderTimelineInput<S, Mo, L, LM, B, A>,
) -> Result<()>
where
    S: FnMut() -> Option<String>,
    Mo: FnMut() -> bool,
    L: FnMut() -> bool,
    LM: FnMut(String) -> LMFut,
    LMFut: Future<Output = Result<()>>,
    B: FnMut(),
    A: FnMut(bool),
{
    let Some(id) = (input.session_id)().filter(|s| !s.is_empty()) else {
        return Ok(());
    };

    if !(input.more)() || (input.loading)() {
        return Ok(());
    }

    if let Some(before) = input.before.as_mut() {
        before();
    }

    if let Err(error) = (input.load_more)(id.clone()).await {
        if (input.session_id)().as_deref() == Some(id.as_str())
            && let Some(after) = input.after.as_mut()
        {
            after(true);
        }
        return Err(error);
    }

    if (input.session_id)().as_deref() != Some(id.as_str()) {
        return Ok(());
    }
    if let Some(after) = input.after.as_mut() {
        after(true);
    }
    Ok(())
}

/// Host backing `TimelineModel`, mirroring `createTimelineModel` server/session accessors.
pub trait TimelineModelHost: Send + Sync {
    fn session_id(&self) -> Option<String>;
    fn capture_current(&self) -> OwnershipCurrentFn;
    fn sync_messages(&self, session_id: &str) -> BoxFuture<Result<()>>;
    fn sync_pending(&self, session_id: &str) -> BoxFuture<Result<()>>;
    fn message_list(&self, session_id: &str) -> Vec<SessionMessageInfo>;
    fn message_more(&self, session_id: &str) -> bool;
    fn message_loading(&self, session_id: &str) -> bool;
    fn load_more_messages(&self, session_id: &str) -> BoxFuture<Result<()>>;
    fn has_input(&self, session_id: &str, message_id: &str) -> bool;
    fn has_handoff(&self, session_id: &str) -> bool;
    fn history_messages(&self) -> Vec<SessionMessageInfo>;
    fn visible_user_messages(&self) -> Vec<SessionMessageUser>;
    fn last_user_message(&self) -> Option<SessionMessageUser>;
}

pub struct TimelineModel<H: TimelineModelHost> {
    host: Arc<H>,
    resource_loading: bool,
    resource_latest: Option<String>,
    page_delay_ms: u64,
    page_limit: usize,
}

impl<H: TimelineModelHost> TimelineModel<H> {
    pub fn new(host: Arc<H>) -> Self {
        Self {
            host,
            resource_loading: false,
            resource_latest: None,
            page_delay_ms: LEADING_TURN_PAGE_DELAY_MS,
            page_limit: LEADING_TURN_PAGE_LIMIT,
        }
    }

    pub fn with_paging(mut self, delay_ms: u64, limit: usize) -> Self {
        self.page_delay_ms = delay_ms;
        self.page_limit = limit;
        self
    }

    pub fn resource_loading(&self) -> bool {
        self.resource_loading
    }

    pub fn resource_latest(&self) -> Option<&str> {
        self.resource_latest.as_deref()
    }

    pub async fn sync_session(&mut self) -> Result<Option<String>> {
        let Some(id) = self.host.session_id().filter(|s| !s.is_empty()) else {
            return Ok(None);
        };

        self.resource_loading = true;
        let current = self.host.capture_current();
        let sync_res = tokio::try_join!(
            self.host.sync_messages(&id),
            self.host.sync_pending(&id),
        );
        if let Err(err) = sync_res {
            self.resource_loading = false;
            return Err(err);
        }

        let host = Arc::clone(&self.host);
        let id_for_list = id.clone();
        let id_for_more = id.clone();
        let id_for_loading = id.clone();
        let id_for_load = id.clone();
        let delay_ms = self.page_delay_ms;
        let max_pages = self.page_limit;

        let _ = enrich_leading_turn(EnrichLeadingTurnInput {
            current: move || current(),
            messages: {
                let host = Arc::clone(&host);
                move || host.message_list(&id_for_list)
            },
            more: {
                let host = Arc::clone(&host);
                move || host.message_more(&id_for_more)
            },
            loading: {
                let host = Arc::clone(&host);
                move || host.message_loading(&id_for_loading)
            },
            load_more: {
                let host = Arc::clone(&host);
                move || host.load_more_messages(&id_for_load)
            },
            pause: move || async move {
                if delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
            },
            max_pages,
        })
        .await;

        self.resource_loading = false;
        self.resource_latest = Some(id.clone());
        Ok(Some(id))
    }

    pub fn ready(&self) -> bool {
        let Some(id) = self.host.session_id().filter(|s| !s.is_empty()) else {
            return true;
        };

        if !self.resource_loading && self.resource_latest.as_deref() == Some(id.as_str()) {
            return true;
        }

        // Enrich the partial leading group without withholding the already loaded tail. Undelivered inbox rows
        // load with the inbox, not the transcript, so alone they are no tail; a first prompt shows through its handoff.
        self.host
            .message_list(&id)
            .iter()
            .any(|message| !self.host.has_input(&id, message_id(message)))
            || self.host.has_handoff(&id)
    }

    pub fn more(&self) -> bool {
        self.host
            .session_id()
            .filter(|s| !s.is_empty())
            .is_some_and(|id| self.host.message_more(&id))
    }

    pub fn loading(&self) -> bool {
        self.host
            .session_id()
            .filter(|s| !s.is_empty())
            .is_some_and(|id| self.host.message_loading(&id))
    }

    pub async fn load_older<B, A>(&self, before: Option<B>, after: Option<A>) -> Result<()>
    where
        B: FnMut(),
        A: FnMut(bool),
    {
        let host = Arc::clone(&self.host);
        let host_more = Arc::clone(&self.host);
        let host_loading = Arc::clone(&self.host);
        let host_load = Arc::clone(&self.host);

        load_older_timeline(LoadOlderTimelineInput {
            session_id: move || host.session_id(),
            more: move || {
                host_more
                    .session_id()
                    .filter(|s| !s.is_empty())
                    .is_some_and(|id| host_more.message_more(&id))
            },
            loading: move || {
                host_loading
                    .session_id()
                    .filter(|s| !s.is_empty())
                    .is_some_and(|id| host_loading.message_loading(&id))
            },
            load_more: move |id: String| host_load.load_more_messages(&id),
            before,
            after,
        })
        .await
    }

    pub fn messages(&self) -> Vec<SessionMessageInfo> {
        self.host.history_messages()
    }

    pub fn visible_user_messages(&self) -> Vec<SessionMessageUser> {
        self.host.visible_user_messages()
    }

    pub fn last_user_message(&self) -> Option<SessionMessageUser> {
        self.host.last_user_message()
    }
}

pub fn create_timeline_model<H: TimelineModelHost>(host: Arc<H>) -> TimelineModel<H> {
    TimelineModel::new(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::agent;
    use crate::schema::model;
    use crate::schema::provider;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_message::{self, Assistant, AssistantTime, CreatedTime};
    use anyhow::anyhow;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    fn user(id: &str) -> SessionMessageInfo {
        SessionMessageInfo::User(SessionMessageUser {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: id.to_string(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    fn assistant(id: &str) -> SessionMessageInfo {
        SessionMessageInfo::Assistant(Box::new(Assistant {
            id: session_message::ID::make(id),
            metadata: None,
            agent: agent::ID::make("build"),
            model: model::Ref {
                id: model::ID::make("model"),
                provider_id: provider::ID::make("provider"),
                connection: None,
                variant: None,
            },
            content: Vec::new(),
            snapshot: None,
            finish: None,
            raw_finish: None,
            provider_state: None,
            cost: None,
            cost_assessment: None,
            tokens: None,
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
    async fn load_older_timeline_anchor_lifecycle() {
        let cases: [(&str, &str, Vec<&str>); 3] = [
            (
                "restores the anchor after one opaque cursor page",
                "ok",
                vec!["before", "load", "after", "true"],
            ),
            (
                "does not restore an anchor after the session changes",
                "switch",
                vec!["before", "load"],
            ),
            (
                "releases the anchor when loading history fails",
                "fail",
                vec!["before", "load", "after", "true", "history failed"],
            ),
        ];

        for (label, outcome, expected) in cases {
            let session_id = Rc::new(RefCell::new(Some("ses_old".to_string())));
            let calls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

            let sid_reader = Rc::clone(&session_id);
            let sid_writer = Rc::clone(&session_id);
            let calls_load = Rc::clone(&calls);
            let calls_before = Rc::clone(&calls);
            let calls_after = Rc::clone(&calls);

            let result = load_older_timeline(LoadOlderTimelineInput {
                session_id: move || sid_reader.borrow().clone(),
                more: || true,
                loading: || false,
                load_more: move |_| {
                    let calls_load = Rc::clone(&calls_load);
                    let sid_writer = Rc::clone(&sid_writer);
                    async move {
                        calls_load.borrow_mut().push("load".to_string());
                        if outcome == "switch" {
                            *sid_writer.borrow_mut() = Some("ses_new".to_string());
                        }
                        if outcome == "fail" {
                            return Err(anyhow!("history failed"));
                        }
                        Ok(())
                    }
                },
                before: Some(move || {
                    calls_before.borrow_mut().push("before".to_string());
                }),
                after: Some(move |done: bool| {
                    let mut list = calls_after.borrow_mut();
                    list.push("after".to_string());
                    list.push(done.to_string());
                }),
            })
            .await;

            if let Err(err) = result {
                calls.borrow_mut().push(err.to_string());
            }

            let actual: Vec<String> = calls.borrow().clone();
            let expected: Vec<String> = expected.into_iter().map(str::to_string).collect();
            assert_eq!(actual, expected, "case: {label}");
        }
    }

    #[tokio::test]
    async fn enrich_leading_turn_respects_page_cap_and_boundaries() {
        let cases: [(&str, Vec<SessionMessageInfo>, usize); 3] = [
            (
                "caps background pages when the parent remains outside the window",
                vec![assistant("msg_latest")],
                3,
            ),
            (
                "does not load before a leading user turn",
                vec![user("msg_user"), assistant("msg_latest")],
                0,
            ),
            (
                "does not load without an assistant turn",
                vec![user("msg_user")],
                0,
            ),
        ];

        for (label, messages, expected) in cases {
            let loads = Rc::new(RefCell::new(0usize));
            let loads_inc = Rc::clone(&loads);

            enrich_leading_turn(EnrichLeadingTurnInput {
                current: || true,
                messages: move || messages.clone(),
                more: || true,
                loading: || false,
                load_more: move || {
                    let loads_inc = Rc::clone(&loads_inc);
                    async move {
                        *loads_inc.borrow_mut() += 1;
                        Ok(())
                    }
                },
                pause: || async {},
                max_pages: 3,
            })
            .await
            .unwrap();

            assert_eq!(*loads.borrow(), expected, "case: {label}");
        }
    }

    #[tokio::test]
    async fn pauses_between_history_pages_and_stops_once_the_leading_turn_has_its_parent() {
        let pages = Rc::new(RefCell::new(VecDeque::from([
            vec![assistant("msg_older")],
            vec![user("msg_parent")],
            vec![user("msg_earlier")],
        ])));
        let messages = Rc::new(RefCell::new(vec![
            assistant("msg_latest"),
            user("msg_next"),
        ]));
        let calls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

        let messages_reader = Rc::clone(&messages);
        let pages_more = Rc::clone(&pages);
        let pages_load = Rc::clone(&pages);
        let messages_load = Rc::clone(&messages);
        let calls_load = Rc::clone(&calls);
        let calls_pause = Rc::clone(&calls);

        enrich_leading_turn(EnrichLeadingTurnInput {
            current: || true,
            messages: move || messages_reader.borrow().clone(),
            more: move || !pages_more.borrow().is_empty(),
            loading: || false,
            load_more: move || {
                let pages_load = Rc::clone(&pages_load);
                let messages_load = Rc::clone(&messages_load);
                let calls_load = Rc::clone(&calls_load);
                async move {
                    let page = pages_load.borrow_mut().pop_front().unwrap();
                    let first_id = message_id(&page[0]).to_string();
                    let mut msgs = messages_load.borrow_mut();
                    for item in page.into_iter().rev() {
                        msgs.insert(0, item);
                    }
                    calls_load.borrow_mut().push(format!("load:{first_id}"));
                    Ok(())
                }
            },
            pause: move || {
                let calls_pause = Rc::clone(&calls_pause);
                async move {
                    calls_pause.borrow_mut().push("pause".to_string());
                }
            },
            max_pages: 3,
        })
        .await
        .unwrap();

        assert_eq!(
            *calls.borrow(),
            vec!["pause", "load:msg_older", "pause", "load:msg_parent"]
        );
        assert_eq!(pages.borrow().len(), 1);
    }
}
