//! 1:1 port of `packages/app/src/session/requests/model.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::client::ServerConnectionStatus;
use crate::schema::form::{Info as FormInfo, Metadata as FormMetadata};
use crate::schema::permission::{Reply as PermissionReply, Request as PermissionRequest};
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_message::Info as SessionMessageInfo;
use crate::schema::shell::Info as ShellInfo;
use crate::schema::vault;
use crate::session::requests::background::{
    BackgroundTask, BlockingTask, SessionBackgroundInput, SessionRunStatus,
    create_session_background,
};
use crate::session::requests::session_request_tree::{
    session_form_request, session_permission_request, session_tree_ids,
};
use crate::session::requests::websearch::{WebSearchRequestModel, create_web_search_request};
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type SessionIdAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type DirectoryAccessor = Arc<dyn Fn() -> String + Send + Sync>;
pub type ConnectionStatusAccessor = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;
pub type AutoApproveAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ToastCallback = Arc<dyn Fn(String, String) + Send + Sync>;

/// A pending `vault_request` form with its decoded metadata: which secret the agent asks for and why.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionVaultRequest {
    pub form: FormInfo,
    pub secret: vault::FormRequest,
}

/// Decodes a `Vault.FormRequest` from form metadata, enforcing `kind == "vault"`.
pub fn decode_vault_request(metadata: Option<&FormMetadata>) -> Option<vault::FormRequest> {
    let meta = metadata?;
    let parsed: vault::FormRequest = serde_json::from_value(Value::Object(meta.clone())).ok()?;
    if parsed.kind == vault::FORM_KIND {
        Some(parsed)
    } else {
        None
    }
}

/// Returns `true` if a permission request carries a `metadata.protected` marker
/// (RedRouter key management) and must never be hidden or auto-approved.
pub fn is_protected_permission(request: &PermissionRequest) -> bool {
    request
        .metadata
        .as_ref()
        .is_some_and(|meta| meta.contains_key("protected"))
}

fn form_kind(form: &FormInfo) -> Option<&str> {
    form.metadata
        .as_ref()
        .and_then(|meta| meta.get("kind"))
        .and_then(Value::as_str)
}

/// Data store surface required by [`create_session_request_model`].
pub trait SessionRequestDataSource: Send + Sync {
    fn session_list(&self) -> Vec<SessionInfo>;
    fn session_get(&self, session_id: &str) -> Option<SessionInfo>;
    fn session_status(&self, session_id: &str) -> SessionRunStatus;
    fn session_messages(&self, session_id: &str) -> Vec<SessionMessageInfo>;
    fn session_forms(&self, session_id: &str) -> Vec<FormInfo>;
    fn session_permissions(&self, session_id: &str) -> Vec<PermissionRequest>;
    fn shell_list(&self, directory: &str) -> Vec<ShellInfo>;

    fn shell_sync(&self, directory: &str) -> BoxFuture<Result<(), String>>;
    fn form_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn permission_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
}

/// Server API surface required by [`create_session_request_model`].
pub trait SessionRequestApi: Send + Sync {
    fn session_background(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn permission_reply(
        &self,
        session_id: &str,
        request_id: &str,
        decision: PermissionReply,
    ) -> BoxFuture<Result<(), String>>;
}

/// Inputs for constructing a [`SessionRequestModel`].
pub struct SessionRequestModelInput {
    pub session_id: SessionIdAccessor,
    pub directory: DirectoryAccessor,
    pub connection_status: ConnectionStatusAccessor,
    pub auto_approve: AutoApproveAccessor,
    pub data: Arc<dyn SessionRequestDataSource>,
    pub api: Arc<dyn SessionRequestApi>,
    pub language: LanguageContext,
    pub on_toast: ToastCallback,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionBackgroundRunningSnapshot {
    pub session_id: Option<String>,
    pub blocking: Vec<BlockingTask>,
    pub tasks: Vec<BackgroundTask>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionBackgroundActivitySnapshot {
    pub blocking: Vec<BlockingTask>,
    pub tasks: Vec<BackgroundTask>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionBackgroundSnapshot {
    pub blocking: Vec<BlockingTask>,
    pub tasks: Vec<BackgroundTask>,
    pub running: SessionBackgroundRunningSnapshot,
    pub activity: SessionBackgroundActivitySnapshot,
}

/// Reactive session request and background activity controller mirroring `createSessionRequestModel`.
#[derive(Clone)]
pub struct SessionRequestModel {
    session_id: SessionIdAccessor,
    directory: DirectoryAccessor,
    connection_status: ConnectionStatusAccessor,
    auto_approve: AutoApproveAccessor,
    data: Arc<dyn SessionRequestDataSource>,
    api: Arc<dyn SessionRequestApi>,
    language: LanguageContext,
    on_toast: ToastCallback,
    responding: Arc<Mutex<Option<String>>>,
    websearch: Arc<Mutex<WebSearchRequestModel>>,
}

impl SessionRequestModel {
    pub fn new(input: SessionRequestModelInput) -> Self {
        let connected = (input.connection_status)() == ServerConnectionStatus::Connected;
        Self {
            session_id: input.session_id,
            directory: input.directory,
            connection_status: input.connection_status,
            auto_approve: input.auto_approve,
            data: input.data,
            api: input.api,
            language: input.language,
            on_toast: input.on_toast,
            responding: Arc::new(Mutex::new(None)),
            websearch: Arc::new(Mutex::new(create_web_search_request(connected))),
        }
    }

    pub fn request_sessions(&self) -> Vec<String> {
        let sessions = self.data.session_list();
        let id = (self.session_id)();
        session_tree_ids(&sessions, id.as_deref())
    }

    /// Runs the connected sync effects for shells, forms, and permissions across the session tree.
    pub async fn sync_connected(&self) {
        let connected = (self.connection_status)() == ServerConnectionStatus::Connected;
        self.websearch.lock().unwrap().set_connected(connected);
        let Some(id) = (self.session_id)().filter(|s| !s.is_empty()) else {
            return;
        };
        if !connected {
            return;
        }
        let dir = (self.directory)();
        let _ = self.data.shell_sync(&dir).await;
        let ids = session_tree_ids(&self.data.session_list(), Some(&id));
        for sid in ids {
            let _ = self.data.form_sync(&sid).await;
            let _ = self.data.permission_sync(&sid).await;
        }
    }

    pub fn form_request(&self) -> Option<FormInfo> {
        let sessions = self.data.session_list();
        let id = (self.session_id)();
        let ids = session_tree_ids(&sessions, id.as_deref());
        let forms_by_session: HashMap<String, Vec<FormInfo>> = ids
            .into_iter()
            .map(|sid| {
                let forms = self.data.session_forms(&sid);
                (sid, forms)
            })
            .collect();
        session_form_request(
            &sessions,
            |sid| forms_by_session.get(sid).map(Vec::as_slice),
            id.as_deref(),
        )
        .cloned()
    }

    /// Synchronizes the embedded `WebSearchRequestModel` with the active form request and connection.
    pub fn websearch_request(&self) -> Option<FormInfo> {
        let connected = (self.connection_status)() == ServerConnectionStatus::Connected;
        let current = self
            .form_request()
            .filter(|form| form_kind(form) == Some("websearch.provider"));
        let mut ws = self.websearch.lock().unwrap();
        ws.set_connected(connected);
        ws.set_request(current);
        ws.request().cloned()
    }

    pub fn with_websearch<R>(&self, f: impl FnOnce(&mut WebSearchRequestModel) -> R) -> R {
        let mut ws = self.websearch.lock().unwrap();
        f(&mut ws)
    }

    pub fn vault_request(&self) -> Option<SessionVaultRequest> {
        let form = self.form_request()?;
        let secret = decode_vault_request(form.metadata.as_ref())?;
        Some(SessionVaultRequest { form, secret })
    }

    pub fn question_request(&self) -> Option<FormInfo> {
        if self.websearch_request().is_some() {
            return None;
        }
        if self.vault_request().is_some() {
            return None;
        }
        let form = self.form_request()?;
        if form_kind(&form) == Some("question") {
            Some(form)
        } else {
            None
        }
    }

    pub fn checkpoint_request(&self) -> Option<FormInfo> {
        let form = self.form_request()?;
        if form_kind(&form) == Some("checkpoint") {
            Some(form)
        } else {
            None
        }
    }

    pub fn mcp_request(&self) -> Option<FormInfo> {
        let form = self.form_request()?;
        match form_kind(&form) {
            Some("mcp-elicitation") | Some("form") => Some(form),
            _ => None,
        }
    }

    pub fn permission_request(&self) -> Option<PermissionRequest> {
        let sessions = self.data.session_list();
        let id = (self.session_id)();
        let ids = session_tree_ids(&sessions, id.as_deref());
        let perms_by_session: HashMap<String, Vec<PermissionRequest>> = ids
            .into_iter()
            .map(|sid| {
                let perms = self.data.session_permissions(&sid);
                (sid, perms)
            })
            .collect();
        let request = session_permission_request(
            &sessions,
            |sid| perms_by_session.get(sid).map(Vec::as_slice),
            id.as_deref(),
            |_| true,
        )
        .cloned()?;

        // A protected request (RedRouter key management) is always put to the person, even with auto-approve on.
        if (self.auto_approve)() && !is_protected_permission(&request) {
            return None;
        }
        Some(request)
    }

    pub fn blocked(&self) -> bool {
        let Some(id) = (self.session_id)() else {
            return false;
        };
        if id.is_empty() {
            return false;
        }
        self.permission_request().is_some()
            || self.question_request().is_some()
            || self.checkpoint_request().is_some()
            || self.mcp_request().is_some()
            || self.vault_request().is_some()
            || self.websearch_request().is_some()
    }

    pub fn primary(&self) -> bool {
        let Some(id) = (self.session_id)().filter(|s| !s.is_empty()) else {
            return false;
        };
        self.data
            .session_get(&id)
            .and_then(|s| s.parent_id)
            .is_none()
    }

    /// Inside a subagent, running work is the parent's, so the header lists its siblings.
    pub fn owner(&self) -> Option<String> {
        let id = (self.session_id)().filter(|s| !s.is_empty())?;
        self.data
            .session_get(&id)
            .and_then(|s| s.parent_id.map(|p| p.as_str().to_owned()))
            .or(Some(id))
    }

    pub fn background(&self) -> SessionBackgroundSnapshot {
        let sessions = self.data.session_list();
        let dir = (self.directory)();
        let shells = self.data.shell_list(&dir);
        let is_primary = self.primary();
        let owner_id = self.owner();

        let owner_messages = owner_id
            .as_deref()
            .map(|id| self.data.session_messages(id))
            .unwrap_or_default();
        let running = create_session_background(SessionBackgroundInput {
            session_id: owner_id.as_deref(),
            messages: &owner_messages,
            sessions: &sessions,
            status: |sid| self.data.session_status(sid),
            shells: &shells,
        });

        let desc_id = if is_primary {
            None
        } else {
            (self.session_id)().filter(|s| !s.is_empty())
        };
        let desc_messages = desc_id
            .as_deref()
            .map(|id| self.data.session_messages(id))
            .unwrap_or_default();
        let descendants = create_session_background(SessionBackgroundInput {
            session_id: desc_id.as_deref(),
            messages: &desc_messages,
            sessions: &sessions,
            status: |sid| self.data.session_status(sid),
            shells: &shells,
        });

        let (blocking, tasks) = if is_primary {
            (running.blocking.clone(), running.tasks.clone())
        } else {
            (Vec::new(), Vec::new())
        };

        let activity = if is_primary {
            SessionBackgroundActivitySnapshot {
                blocking: running.blocking.clone(),
                tasks: running.tasks.clone(),
            }
        } else {
            SessionBackgroundActivitySnapshot {
                blocking: descendants.blocking,
                tasks: descendants.tasks,
            }
        };

        SessionBackgroundSnapshot {
            blocking,
            tasks,
            running: SessionBackgroundRunningSnapshot {
                session_id: owner_id,
                blocking: running.blocking,
                tasks: running.tasks,
            },
            activity,
        }
    }

    pub async fn move_to_background(&self) {
        if !self.primary() {
            return;
        }
        let Some(session_id) = (self.session_id)().filter(|s| !s.is_empty()) else {
            return;
        };
        if let Err(error) = self.api.session_background(&session_id).await {
            (self.on_toast)(self.language.t("common.requestFailed", None), error);
        }
    }

    pub fn permission_responding(&self) -> bool {
        let Some(perm) = self.permission_request() else {
            return false;
        };
        self.responding.lock().unwrap().as_deref() == Some(perm.id.as_str())
    }

    pub async fn decide(&self, response: PermissionReply) {
        let Some(perm) = self.permission_request() else {
            return;
        };
        let perm_id = perm.id.as_str().to_owned();
        {
            let mut responding = self.responding.lock().unwrap();
            if responding.as_deref() == Some(perm_id.as_str()) {
                return;
            }
            *responding = Some(perm_id.clone());
        }

        let result = self
            .api
            .permission_reply(perm.session_id.as_str(), &perm_id, response)
            .await;

        if let Err(error) = result {
            (self.on_toast)(self.language.t("common.requestFailed", None), error);
        }

        let mut responding = self.responding.lock().unwrap();
        if responding.as_deref() == Some(perm_id.as_str()) {
            *responding = None;
        }
    }
}

pub fn create_session_request_model(input: SessionRequestModelInput) -> SessionRequestModel {
    SessionRequestModel::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form::{self, Field, StringField};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::permission;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::shell;
    use crate::schema::token_usage;
    use serde_json::{Map, json};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_owned())).unwrap()
    }

    fn make_session(id: &str, parent: Option<&str>) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_permission(id: &str, session_id: &str, protected: bool) -> PermissionRequest {
        let metadata = if protected {
            let mut m = Map::new();
            m.insert("protected".to_owned(), json!(true));
            Some(m)
        } else {
            None
        };
        PermissionRequest {
            id: permission::ID::parse(id).unwrap(),
            created: None,
            session_id: sid(session_id),
            action: "bash".to_owned(),
            resources: Vec::new(),
            save: None,
            metadata,
            source: None,
            message: None,
        }
    }

    fn make_form(id: &str, session_id: &str, meta: Map<String, Value>) -> FormInfo {
        FormInfo {
            id: form::ID::parse(id).unwrap(),
            session_id: session_id.to_owned(),
            title: "Form".to_owned(),
            metadata: Some(meta),
            fields: vec![Field::String(StringField {
                key: "v".to_owned(),
                ..Default::default()
            })],
        }
    }

    #[derive(Default)]
    struct StubData {
        sessions: Mutex<Vec<SessionInfo>>,
        statuses: Mutex<HashMap<String, SessionRunStatus>>,
        forms: Mutex<HashMap<String, Vec<FormInfo>>>,
        permissions: Mutex<HashMap<String, Vec<PermissionRequest>>>,
        shells: Mutex<Vec<ShellInfo>>,
        synced: Mutex<Vec<String>>,
    }

    impl SessionRequestDataSource for StubData {
        fn session_list(&self) -> Vec<SessionInfo> {
            self.sessions.lock().unwrap().clone()
        }
        fn session_get(&self, session_id: &str) -> Option<SessionInfo> {
            self.sessions
                .lock()
                .unwrap()
                .iter()
                .find(|s| s.id.as_str() == session_id)
                .cloned()
        }
        fn session_status(&self, session_id: &str) -> SessionRunStatus {
            self.statuses
                .lock()
                .unwrap()
                .get(session_id)
                .copied()
                .unwrap_or(SessionRunStatus::Idle)
        }
        fn session_messages(&self, _session_id: &str) -> Vec<SessionMessageInfo> {
            Vec::new()
        }
        fn session_forms(&self, session_id: &str) -> Vec<FormInfo> {
            self.forms
                .lock()
                .unwrap()
                .get(session_id)
                .cloned()
                .unwrap_or_default()
        }
        fn session_permissions(&self, session_id: &str) -> Vec<PermissionRequest> {
            self.permissions
                .lock()
                .unwrap()
                .get(session_id)
                .cloned()
                .unwrap_or_default()
        }
        fn shell_list(&self, _directory: &str) -> Vec<ShellInfo> {
            self.shells.lock().unwrap().clone()
        }
        fn shell_sync(&self, directory: &str) -> BoxFuture<Result<(), String>> {
            self.synced
                .lock()
                .unwrap()
                .push(format!("shell:{directory}"));
            Box::pin(async { Ok(()) })
        }
        fn form_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.synced
                .lock()
                .unwrap()
                .push(format!("form:{session_id}"));
            Box::pin(async { Ok(()) })
        }
        fn permission_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.synced
                .lock()
                .unwrap()
                .push(format!("perm:{session_id}"));
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct StubApi {
        background_calls: Mutex<Vec<String>>,
        replies: Mutex<Vec<(String, String, PermissionReply)>>,
        fail_reply: Mutex<Option<String>>,
    }

    impl SessionRequestApi for StubApi {
        fn session_background(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.background_calls
                .lock()
                .unwrap()
                .push(session_id.to_owned());
            Box::pin(async { Ok(()) })
        }
        fn permission_reply(
            &self,
            session_id: &str,
            request_id: &str,
            decision: PermissionReply,
        ) -> BoxFuture<Result<(), String>> {
            self.replies.lock().unwrap().push((
                session_id.to_owned(),
                request_id.to_owned(),
                decision,
            ));
            let err = self.fail_reply.lock().unwrap().clone();
            Box::pin(async move {
                match err {
                    Some(msg) => Err(msg),
                    None => Ok(()),
                }
            })
        }
    }

    #[tokio::test]
    async fn hides_unprotected_permissions_under_auto_approve_but_keeps_protected_ones() {
        let data = Arc::new(StubData::default());
        *data.sessions.lock().unwrap() = vec![make_session("ses_root", None)];
        data.permissions.lock().unwrap().insert(
            "ses_root".to_owned(),
            vec![make_permission("per_1", "ses_root", false)],
        );
        let api = Arc::new(StubApi::default());
        let auto_approve = Arc::new(Mutex::new(false));
        let auto_cb = Arc::clone(&auto_approve);

        let model = create_session_request_model(SessionRequestModelInput {
            session_id: Arc::new(|| Some("ses_root".to_owned())),
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            auto_approve: Arc::new(move || *auto_cb.lock().unwrap()),
            data: Arc::clone(&data) as Arc<dyn SessionRequestDataSource>,
            api: Arc::clone(&api) as Arc<dyn SessionRequestApi>,
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        assert!(model.permission_request().is_some());
        assert!(model.blocked());

        *auto_approve.lock().unwrap() = true;
        assert!(model.permission_request().is_none());
        assert!(!model.blocked());

        // Protected permission stays visible even with auto-approve enabled.
        data.permissions.lock().unwrap().insert(
            "ses_root".to_owned(),
            vec![make_permission("per_prot", "ses_root", true)],
        );
        assert_eq!(
            model.permission_request().map(|p| p.id.as_str().to_owned()),
            Some("per_prot".to_owned())
        );
        assert!(model.blocked());

        model.decide(PermissionReply::Once).await;
        assert_eq!(
            *api.replies.lock().unwrap(),
            vec![(
                "ses_root".to_owned(),
                "per_prot".to_owned(),
                PermissionReply::Once
            )]
        );
        assert!(!model.permission_responding());
    }

    #[tokio::test]
    async fn decodes_vault_requests_routes_form_kinds_and_scopes_child_background_work() {
        let data = Arc::new(StubData::default());
        *data.sessions.lock().unwrap() = vec![
            make_session("ses_root", None),
            make_session("ses_child", Some("ses_root")),
            make_session("ses_sibling", Some("ses_root")),
        ];
        data.statuses
            .lock()
            .unwrap()
            .insert("ses_sibling".to_owned(), SessionRunStatus::Running);

        let mut shell_meta = Map::new();
        shell_meta.insert("sessionID".to_owned(), json!("ses_root"));
        data.shells.lock().unwrap().push(ShellInfo {
            id: shell::ID::parse("sh_1").unwrap(),
            status: shell::Status::Running,
            command: "cargo test".to_owned(),
            cwd: "/repo".to_owned(),
            shell: "pwsh".to_owned(),
            file: "/tmp/sh_1".to_owned(),
            pid: None,
            exit: None,
            signal: None,
            metadata: shell_meta,
            time: shell::Time {
                started: 1.0,
                completed: None,
            },
        });

        let vault_meta = json!({
            "kind": "vault",
            "name": "github-token",
            "purpose": "push release"
        })
        .as_object()
        .cloned()
        .unwrap();
        data.forms.lock().unwrap().insert(
            "ses_child".to_owned(),
            vec![make_form("frm_vault", "ses_child", vault_meta)],
        );

        let current_id = Arc::new(Mutex::new(Some("ses_child".to_owned())));
        let id_cb = Arc::clone(&current_id);
        let api = Arc::new(StubApi::default());

        let model = create_session_request_model(SessionRequestModelInput {
            session_id: Arc::new(move || id_cb.lock().unwrap().clone()),
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            auto_approve: Arc::new(|| false),
            data: Arc::clone(&data) as Arc<dyn SessionRequestDataSource>,
            api: Arc::clone(&api) as Arc<dyn SessionRequestApi>,
            language: LanguageContext::default(),
            on_toast: Arc::new(|_, _| {}),
        });

        let vault = model.vault_request().expect("expected vault request");
        assert_eq!(vault.secret.name, "github-token");
        assert_eq!(vault.secret.purpose, "push release");
        assert!(model.question_request().is_none());
        assert!(model.blocked());

        // Inside a child session: `owner` is parent, `background.tasks` is empty (primary-only),
        // `background.running.tasks` lists parent's siblings & shells, and `move_to_background` is a no-op.
        assert!(!model.primary());
        assert_eq!(model.owner().as_deref(), Some("ses_root"));
        let bg = model.background();
        assert!(bg.tasks.is_empty());
        assert_eq!(bg.running.session_id.as_deref(), Some("ses_root"));
        assert_eq!(bg.running.tasks.len(), 2);
        model.move_to_background().await;
        assert!(api.background_calls.lock().unwrap().is_empty());

        // Switch to root session: syncs tree and allows moving to background.
        *current_id.lock().unwrap() = Some("ses_root".to_owned());
        assert!(model.primary());
        model.sync_connected().await;
        let synced = data.synced.lock().unwrap().clone();
        assert!(synced.contains(&"shell:/repo".to_owned()));
        assert!(synced.contains(&"form:ses_root".to_owned()));
        assert!(synced.contains(&"perm:ses_child".to_owned()));

        model.move_to_background().await;
        assert_eq!(*api.background_calls.lock().unwrap(), vec!["ses_root"]);
    }
}
