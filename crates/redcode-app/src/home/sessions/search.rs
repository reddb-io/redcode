//! 1:1 port of `packages/app/src/home/sessions/search.ts`.
//!
//! Headless Home session search bar controller, exact session-ID lookup, keyboard navigation,
//! and scoped placeholder formatting (Rule 6: no DOM/JSX).

use crate::home::model::HomeController;
use crate::home::sessions::records::HomeSessionRecord;
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::registry::server_name;
use crate::schema::session::Info as SessionInfo;
use crate::session::search::looks_like_session_id;
use crate::session::title::session_label;
use crate::shell::commands::command::{CommandController, CommandOption};
use crate::shell::state::layout::LayoutController;
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::ui::data_display::project_avatar::data::display_name;
use crate::workspaces::path_key::path_key;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Computes the stable search-list key for a [`HomeSessionRecord`]
/// (mirrors `homeSessionSearchKey` in `home/sessions/controller.tsx`).
pub fn home_session_search_key(record: &HomeSessionRecord) -> String {
    format!(
        "{}:{}",
        path_key(record.session.location.directory.as_str()),
        record.session.id.as_str()
    )
}

/// Options passed when opening a session from Home search (`OpenSessionOptions`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpenSessionOptions {
    pub background: bool,
}

/// Session data and actions required by [`create_home_session_search_controller`]
/// (mirrors `Pick<HomeSessionsController, "data" | "session">`).
pub trait HomeSessionSearchSource: Send + Sync {
    fn loading(&self) -> bool;
    fn search_records(&self) -> Vec<HomeSessionRecord>;
    fn lookup(&self, session_id: &str) -> BoxFuture<Result<Option<HomeSessionRecord>, String>>;
    fn open(&self, session: &SessionInfo, options: OpenSessionOptions);
}

/// Dependencies for [`create_home_session_search_controller`].
pub struct CreateHomeSessionSearchInput {
    pub home: HomeController,
    pub sessions: Arc<dyn HomeSessionSearchSource>,
    pub command: Arc<Mutex<CommandController>>,
    pub language: LanguageContext,
    pub layout: Arc<Mutex<LayoutController>>,
}

#[derive(Default)]
struct HomeSessionSearchState {
    value: String,
    focused: bool,
    highlighted: String,
    exact: Option<HomeSessionRecord>,
    looking_up: bool,
    lookup: u64,
    input_attached: bool,
    root_attached: bool,
    list_attached: bool,
    focus_requests: u64,
    last_scrolled_key: Option<String>,
}

/// Query sub-API mirroring `controller.query` in `home/sessions/search.ts`.
#[derive(Clone)]
pub struct HomeSessionSearchQuery {
    controller: HomeSessionSearchController,
}

impl HomeSessionSearchQuery {
    pub fn value(&self) -> String {
        self.controller.value()
    }

    pub fn placeholder(&self) -> String {
        self.controller.placeholder()
    }

    pub fn open(&self) -> bool {
        self.controller.open()
    }

    pub fn focus(&self) {
        self.controller.focus();
    }

    pub fn input(&self, value: &str) {
        self.controller.input(value);
    }

    pub async fn input_async(&self, value: &str) {
        self.controller.input_async(value).await;
    }

    pub fn close(&self) {
        self.controller.close();
    }
}

/// Result sub-API mirroring `controller.result` in `home/sessions/search.ts`.
#[derive(Clone)]
pub struct HomeSessionSearchResult {
    controller: HomeSessionSearchController,
}

impl HomeSessionSearchResult {
    pub fn loading(&self) -> bool {
        self.controller.loading()
    }

    pub fn list(&self) -> Vec<HomeSessionRecord> {
        self.controller.results()
    }

    pub fn active(&self) -> String {
        self.controller.active()
    }

    pub fn no_results_label(&self) -> String {
        self.controller.no_results_label()
    }

    pub fn highlight(&self, record: &HomeSessionRecord) {
        self.controller.highlight(record);
    }

    pub fn move_by(&self, delta: isize) {
        self.controller.move_by(delta);
    }

    pub fn select(&self, record: &HomeSessionRecord, options: OpenSessionOptions) {
        self.controller.select(record, options);
    }

    pub fn select_active(&self) {
        self.controller.select_active();
    }
}

/// Headless element attachment sub-API mirroring `controller.element` in `home/sessions/search.ts`.
#[derive(Clone)]
pub struct HomeSessionSearchElement {
    controller: HomeSessionSearchController,
}

impl HomeSessionSearchElement {
    pub fn set_root(&self, attached: bool) {
        self.controller.state.lock().unwrap().root_attached = attached;
    }

    pub fn set_input(&self, attached: bool) {
        let mut state = self.controller.state.lock().unwrap();
        state.input_attached = attached;
        // A route shortcut can request focus before the native view mounts.
        if attached && state.focused {
            state.focus_requests += 1;
        }
    }

    pub fn set_list(&self, attached: bool) {
        self.controller.state.lock().unwrap().list_attached = attached;
    }
}

/// Headless Home session search controller matching `HomeSessionSearchController`.
#[derive(Clone)]
pub struct HomeSessionSearchController {
    home: HomeController,
    sessions: Arc<dyn HomeSessionSearchSource>,
    command: Arc<Mutex<CommandController>>,
    language: LanguageContext,
    state: Arc<Mutex<HomeSessionSearchState>>,
    registration_id: Arc<Mutex<Option<u64>>>,
}

impl HomeSessionSearchController {
    pub fn query_api(&self) -> HomeSessionSearchQuery {
        HomeSessionSearchQuery {
            controller: self.clone(),
        }
    }

    pub fn result_api(&self) -> HomeSessionSearchResult {
        HomeSessionSearchResult {
            controller: self.clone(),
        }
    }

    pub fn element_api(&self) -> HomeSessionSearchElement {
        HomeSessionSearchElement {
            controller: self.clone(),
        }
    }

    pub fn value(&self) -> String {
        self.state.lock().unwrap().value.clone()
    }

    fn trimmed_query(&self) -> String {
        self.state.lock().unwrap().value.trim().to_owned()
    }

    pub fn open(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.focused && !state.value.trim().is_empty()
    }

    pub fn focused(&self) -> bool {
        self.state.lock().unwrap().focused
    }

    pub fn focus_requests(&self) -> u64 {
        self.state.lock().unwrap().focus_requests
    }

    pub fn root_attached(&self) -> bool {
        self.state.lock().unwrap().root_attached
    }

    pub fn last_scrolled_key(&self) -> Option<String> {
        self.state.lock().unwrap().last_scrolled_key.clone()
    }

    pub fn placeholder(&self) -> String {
        if let Some(project) = self.home.selected_project() {
            let mut params = UiI18nParams::new();
            params.insert(
                "scope".to_owned(),
                UiI18nParamValue::String(display_name(
                    project.name.as_deref(),
                    &project.worktree,
                )),
            );
            return self
                .language
                .t("home.sessions.search.placeholder.scoped", Some(&params));
        }

        if self.home.server_list().len() > 1
            && let Some(conn) = self.home.focused_server()
        {
            let mut params = UiI18nParams::new();
            params.insert(
                "scope".to_owned(),
                UiI18nParamValue::String(server_name(Some(&conn), false)),
            );
            return self
                .language
                .t("home.sessions.search.placeholder.scoped", Some(&params));
        }

        self.language.t("home.sessions.search.placeholder", None)
    }

    pub fn results(&self) -> Vec<HomeSessionRecord> {
        let (query, exact) = {
            let state = self.state.lock().unwrap();
            (state.value.trim().to_lowercase(), state.exact.clone())
        };

        if query.is_empty() {
            return Vec::new();
        }

        let records: Vec<HomeSessionRecord> = self
            .sessions
            .search_records()
            .into_iter()
            .filter(|record| {
                let label = session_label(
                    record.session.title.as_deref(),
                    record.session.parent_id.as_ref().map(|p| p.as_str()),
                );
                format!("{label} {}", record.project_name)
                    .to_lowercase()
                    .contains(&query)
            })
            .collect();

        if let Some(exact_record) = exact
            && !records
                .iter()
                .any(|record| record.session.id == exact_record.session.id)
        {
            let mut out = Vec::with_capacity(records.len() + 1);
            out.push(exact_record);
            out.extend(records);
            return out;
        }

        records
    }

    pub fn active(&self) -> String {
        let records = self.results();
        let highlighted = self.state.lock().unwrap().highlighted.clone();
        if records
            .iter()
            .any(|record| home_session_search_key(record) == highlighted)
        {
            return highlighted;
        }
        records
            .first()
            .map(home_session_search_key)
            .unwrap_or_default()
    }

    pub fn loading(&self) -> bool {
        self.sessions.loading() || self.state.lock().unwrap().looking_up
    }

    pub fn no_results_label(&self) -> String {
        let mut params = UiI18nParams::new();
        params.insert(
            "query".to_owned(),
            UiI18nParamValue::String(self.trimmed_query()),
        );
        self.language
            .t("home.sessions.search.noResults", Some(&params))
    }

    pub fn focus(&self) {
        let mut state = self.state.lock().unwrap();
        if state.input_attached {
            state.focus_requests += 1;
        }
        state.focused = true;
    }

    pub fn close(&self) {
        let mut state = self.state.lock().unwrap();
        state.lookup += 1;
        state.value.clear();
        state.focused = false;
        state.exact = None;
        state.looking_up = false;
    }

    /// Handles a document pointer-down event (`outside` closes the open popover).
    pub fn on_pointer_down(&self, inside_root: bool) {
        if !self.open() || inside_root {
            return;
        }
        self.close();
    }

    fn begin_update(&self, value: &str) -> Option<(u64, String)> {
        let session_id = value.trim().to_owned();
        let mut state = self.state.lock().unwrap();
        state.lookup += 1;
        let current = state.lookup;
        state.value = value.to_owned();
        state.highlighted.clear();
        state.exact = None;
        state.looking_up = false;

        if !looks_like_session_id(&session_id) {
            return None;
        }
        state.looking_up = true;
        Some((current, session_id))
    }

    fn finish_lookup(&self, token: u64, result: Result<Option<HomeSessionRecord>, String>) {
        let mut state = self.state.lock().unwrap();
        if state.lookup != token {
            return;
        }
        match result {
            Ok(record) => {
                state.exact = record;
                state.looking_up = false;
            }
            Err(_) => {
                state.looking_up = false;
            }
        }
    }

    /// Updates the query synchronously, spawning exact session-ID lookup when inside a Tokio runtime.
    pub fn input(&self, value: &str) {
        let Some((token, session_id)) = self.begin_update(value) else {
            return;
        };
        let this = self.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let result = this.sessions.lookup(&session_id).await;
                this.finish_lookup(token, result);
            });
        }
    }

    /// Updates the query and awaits any exact session-ID lookup to completion.
    pub async fn input_async(&self, value: &str) {
        let Some((token, session_id)) = self.begin_update(value) else {
            return;
        };
        let result = self.sessions.lookup(&session_id).await;
        self.finish_lookup(token, result);
    }

    pub fn highlight(&self, record: &HomeSessionRecord) {
        self.state.lock().unwrap().highlighted = home_session_search_key(record);
    }

    pub fn move_by(&self, delta: isize) {
        let records = self.results();
        if records.is_empty() {
            return;
        }
        let current_active = self.active();
        let index = records
            .iter()
            .position(|record| home_session_search_key(record) == current_active)
            .unwrap_or(0);
        let next = ((index as isize + delta).rem_euclid(records.len() as isize)) as usize;
        let next_key = home_session_search_key(&records[next]);
        let mut state = self.state.lock().unwrap();
        state.highlighted = next_key.clone();
        if state.list_attached {
            state.last_scrolled_key = Some(next_key);
        }
    }

    pub fn select(&self, record: &HomeSessionRecord, options: OpenSessionOptions) {
        self.sessions.open(&record.session, options);
        if !options.background {
            self.close();
        }
    }

    pub fn select_active(&self) {
        let active_key = self.active();
        let found = self
            .results()
            .into_iter()
            .find(|item| home_session_search_key(item) == active_key);
        if let Some(record) = found {
            self.select(&record, OpenSessionOptions::default());
        }
    }

    /// Cancels in-flight lookups and unregisters `"home.search"` (`onCleanup`).
    pub fn dispose(&self) {
        self.state.lock().unwrap().lookup += 1;
        let reg_id = self.registration_id.lock().unwrap().take();
        if let Some(id) = reg_id {
            self.command.lock().unwrap().unregister(id);
        }
    }
}

/// Builds a [`HomeSessionSearchController`] mirroring `createHomeSessionSearchController`.
pub fn create_home_session_search_controller(
    input: CreateHomeSessionSearchInput,
) -> HomeSessionSearchController {
    let controller = HomeSessionSearchController {
        home: input.home,
        sessions: input.sessions,
        command: Arc::clone(&input.command),
        language: input.language,
        state: Arc::new(Mutex::new(HomeSessionSearchState::default())),
        registration_id: Arc::new(Mutex::new(None)),
    };

    // Mirrors `onMount(() => { if (layout.home.searchFocus.take()) focus() })`.
    if input.layout.lock().unwrap().take_home_search_focus() {
        controller.focus();
    }

    let ctrl_cmd = controller.clone();
    let reg_id = input.command.lock().unwrap().register(
        Some("home.search".to_owned()),
        Arc::new(move || {
            let ctrl_select = ctrl_cmd.clone();
            vec![CommandOption {
                id: "home.sessions.search.focus".to_owned(),
                title: ctrl_cmd.placeholder(),
                keybind: Some("mod+f".to_owned()),
                hidden: Some(true),
                on_select: Some(Arc::new(move |_, _| {
                    ctrl_select.focus();
                })),
                ..CommandOption::default()
            }]
        }),
    );
    *controller.registration_id.lock().unwrap() = Some(reg_id);

    controller
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::model::{CreateHomeControllerInput, HomeSessionEffects, create_home_controller};
    use crate::home::sessions::records::LocalProject;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{
        ServerConnectionAny, ServersRegistryOptions, create_servers_registry,
    };
    use crate::runtime::server::runtime::{GlobalRuntime, GlobalRuntimeConfig};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::commands::command::CommandSource;
    use crate::shell::state::layout::{HomeProjectSelection, initial_layout};
    use crate::shell::tabs::tabs::TabsController;
    use serde_json::Value;

    fn http_server(url: &str, display_name: Option<&str>) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: display_name.map(str::to_owned),
            label: None,
        })
    }

    fn make_record(id: &str, title: &str, project_name: &str, dir: &str) -> HomeSessionRecord {
        let sid: SessionID = serde_json::from_value(Value::String(id.to_owned())).unwrap();
        HomeSessionRecord {
            session: SessionInfo {
                id: sid,
                parent_id: None,
                fork: None,
                project_id: project::ID::new("prj_1"),
                agent: None,
                model: None,
                cost: USD::ZERO,
                tokens: token_usage::Info::default(),
                outcome: None,
                time: Time {
                    created: DateTimeUtcFromMillis(1),
                    updated: DateTimeUtcFromMillis(10),
                    idle: None,
                    viewed: None,
                    archived: None,
                },
                title: Some(title.to_owned()),
                share: None,
                location: location::Ref {
                    directory: AbsolutePath::new(dir),
                    workspace_id: None,
                },
                subpath: None,
                metadata: None,
                permissions: None,
                revert: None,
            },
            project: LocalProject {
                id: Some("prj_1".to_owned()),
                name: Some(project_name.to_owned()),
                worktree: dir.to_owned(),
                sandboxes: Vec::new(),
                expanded: true,
            },
            project_name: project_name.to_owned(),
        }
    }

    struct StubSearchSource {
        loading: Mutex<bool>,
        records: Mutex<Vec<HomeSessionRecord>>,
        exact: Mutex<Option<HomeSessionRecord>>,
        opened: Mutex<Vec<(String, bool)>>,
    }

    impl HomeSessionSearchSource for StubSearchSource {
        fn loading(&self) -> bool {
            *self.loading.lock().unwrap()
        }

        fn search_records(&self) -> Vec<HomeSessionRecord> {
            self.records.lock().unwrap().clone()
        }

        fn lookup(&self, session_id: &str) -> BoxFuture<Result<Option<HomeSessionRecord>, String>> {
            let match_record = self
                .exact
                .lock()
                .unwrap()
                .clone()
                .filter(|r| r.session.id.as_str() == session_id);
            Box::pin(async move { Ok(match_record) })
        }

        fn open(&self, session: &SessionInfo, options: OpenSessionOptions) {
            self.opened
                .lock()
                .unwrap()
                .push((session.id.as_str().to_owned(), options.background));
        }
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("home.sessions.search.placeholder", "Search sessions"),
            (
                "home.sessions.search.placeholder.scoped",
                "Search sessions in {{scope}}",
            ),
            (
                "home.sessions.search.noResults",
                "No sessions matching \"{{query}}\"",
            ),
        ]);
        lang
    }

    fn make_home(
        servers_list: Vec<ServerConnectionAny>,
        layout: Arc<Mutex<LayoutController>>,
    ) -> HomeController {
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: servers_list.clone(),
            initial_state: Default::default(),
            hydrated: true,
        }));
        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers: Arc::clone(&servers),
            language: test_language(),
            timeline_detail: None,
            platform_kind: PlatformKind::Desktop,
            window_id: None,
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        if let Some(first) = servers_list.first() {
            global.ensure_server_ctx(first).projects().open("/repos/alpha");
        }

        create_home_controller(CreateHomeControllerInput {
            layout,
            global,
            servers,
            tabs: Arc::new(Mutex::new(TabsController::new())),
            effects: HomeSessionEffects::default(),
        })
    }

    #[tokio::test]
    async fn filters_records_navigates_results_looks_up_exact_id_and_manages_focus() {
        let layout = Arc::new(Mutex::new(LayoutController::new(initial_layout(None))));
        layout.lock().unwrap().request_home_search_focus();

        let srv_a = http_server("http://localhost:4096", Some("Local"));
        let srv_b = http_server("https://remote.example", Some("Remote"));
        let home = make_home(vec![srv_a.clone(), srv_b], Arc::clone(&layout));

        let rec1 = make_record("ses_aaa", "Fix login bug", "Alpha", "/repos/alpha");
        let rec2 = make_record("ses_bbb", "Refactor router", "Beta", "/repos/beta");
        let exact_id = "ses_12345678901234567890";
        let exact_rec = make_record(exact_id, "Deep archive", "Gamma", "/repos/gamma");

        let source = Arc::new(StubSearchSource {
            loading: Mutex::new(false),
            records: Mutex::new(vec![rec1.clone(), rec2.clone()]),
            exact: Mutex::new(Some(exact_rec)),
            opened: Mutex::new(Vec::new()),
        });
        let command = Arc::new(Mutex::new(CommandController::new()));

        let search = create_home_session_search_controller(CreateHomeSessionSearchInput {
            home: home.clone(),
            sessions: source.clone(),
            command: Arc::clone(&command),
            language: test_language(),
            layout: Arc::clone(&layout),
        });

        // Consumed queued focus request on mount; attaching input immediately emits focus.
        assert!(search.focused());
        assert_eq!(search.focus_requests(), 0);
        search.element_api().set_input(true);
        assert_eq!(search.focus_requests(), 1);
        search.element_api().set_list(true);

        // Multi-server placeholder scopes to focused server when no project is selected.
        assert_eq!(
            search.query_api().placeholder(),
            "Search sessions in Local"
        );

        // Selecting a project scopes placeholder to that project's display name.
        home.set_selection(HomeProjectSelection {
            server: Some(crate::runtime::server::registry::ServerConnection::key(
                &srv_a,
            )),
            directory: Some("/repos/alpha".to_owned()),
        });
        assert_eq!(
            search.query_api().placeholder(),
            "Search sessions in alpha"
        );

        // Substring search matches title or project name.
        search.query_api().input("beta");
        assert!(search.query_api().open());
        assert_eq!(search.result_api().list().len(), 1);
        assert_eq!(
            search.result_api().active(),
            home_session_search_key(&rec2)
        );

        // Matching multiple records supports wrap-around keyboard navigation.
        search.query_api().input("a");
        assert_eq!(search.result_api().list().len(), 2);
        assert_eq!(
            search.result_api().active(),
            home_session_search_key(&rec1)
        );
        search.result_api().move_by(1);
        assert_eq!(
            search.result_api().active(),
            home_session_search_key(&rec2)
        );
        assert_eq!(
            search.last_scrolled_key().as_deref(),
            Some(home_session_search_key(&rec2).as_str())
        );

        // Background selection keeps search open; foreground closes it.
        search
            .result_api()
            .select(&rec2, OpenSessionOptions { background: true });
        assert!(search.query_api().open());
        search.result_api().select_active();
        assert!(!search.query_api().open());
        assert_eq!(
            *source.opened.lock().unwrap(),
            vec![
                ("ses_bbb".to_owned(), true),
                ("ses_bbb".to_owned(), false),
            ]
        );

        // Exact session-ID lookup prepends remote hit even when not in local records.
        assert!(command.lock().unwrap().trigger(
            "home.sessions.search.focus",
            Some(CommandSource::Keybind),
            None
        ));
        search.query_api().input_async(exact_id).await;
        assert!(!search.result_api().loading());
        let found = search.result_api().list();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].session.id.as_str(), exact_id);

        // Pointer down inside root keeps open; outside closes.
        search.on_pointer_down(true);
        assert!(search.query_api().open());
        search.on_pointer_down(false);
        assert!(!search.query_api().open());

        // No-results label interpolates trimmed query.
        search.query_api().focus();
        search.query_api().input("  nothing  ");
        assert_eq!(
            search.result_api().no_results_label(),
            "No sessions matching \"nothing\""
        );

        search.dispose();
        assert!(command.lock().unwrap().options().is_empty());
    }
}
