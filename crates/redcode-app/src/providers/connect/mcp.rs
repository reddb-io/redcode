//! 1:1 port of `packages/app/src/providers/connect/mcp.ts`.

use crate::schema::integration::{
    Attempt, Info as IntegrationInfo, Method as IntegrationMethod,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub type McpFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type McpChangeFn = Arc<dyn Fn(&str, bool) + Send + Sync>;
pub type McpDirectoryAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type McpOnSuccessFn = Arc<dyn Fn() -> McpFuture<Result<(), String>> + Send + Sync>;

/// Controls model exposed to MCP toggle views (`McpControls` in `mcp.ts`).
#[derive(Clone)]
pub struct McpControls {
    pub preview: bool,
    pub states: BTreeMap<String, bool>,
    pub pending: bool,
    pub change: McpChangeFn,
}

impl McpControls {
    pub fn change(&self, name: &str, enabled: bool) {
        (self.change)(name, enabled);
    }
}

impl fmt::Debug for McpControls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpControls")
            .field("preview", &self.preview)
            .field("states", &self.states)
            .field("pending", &self.pending)
            .field("change", &"<fn>")
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpLocationRef {
    pub directory: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum McpServerStatus {
    Connected,
    Disconnected,
    Pending,
    NeedsAuth,
    Failed { error: String },
    Disabled,
    Other { kind: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerInfo {
    pub name: String,
    pub status: McpServerStatus,
    #[serde(rename = "integrationID", skip_serializing_if = "Option::is_none")]
    pub integration_id: Option<String>,
}

/// Input to [`McpToggleMutation::mutate`], mirroring `string | { name, enabled, directory? }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpToggleInput {
    Toggle(String),
    Set {
        name: String,
        enabled: bool,
        directory: Option<String>,
    },
}

/// Host services required by [`use_mcp_toggle`] (ServerSDK, Data, Platform, Language, Toast).
pub trait McpToggleHost: Send + Sync {
    fn default_directory(&self) -> Option<String>;

    fn list_mcp_servers(
        &self,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<Vec<McpServerInfo>, String>>;

    fn connect_mcp(
        &self,
        server: String,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<(), String>>;

    fn disconnect_mcp(
        &self,
        server: String,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<(), String>>;

    fn invalidate_mcp_servers(&self, location: Option<&McpLocationRef>);

    fn sync_mcp_servers(
        &self,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<(), String>>;

    fn cached_mcp_servers(&self, location: Option<&McpLocationRef>) -> Option<Vec<McpServerInfo>>;

    fn get_integration(
        &self,
        integration_id: String,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<Option<IntegrationInfo>, String>>;

    fn connect_integration_oauth(
        &self,
        integration_id: String,
        method_id: String,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<Attempt, String>>;

    fn open_external(&self, url: &str);

    fn invalidate_mcp_resources(&self, location: Option<&McpLocationRef>);

    fn sync_mcp_resources(
        &self,
        location: Option<McpLocationRef>,
    ) -> McpFuture<Result<(), String>>;

    fn translate(&self, key: &str, params: Option<&BTreeMap<String, String>>) -> String;

    fn show_error_toast(&self, title: String, description: String);
}

struct PendingGuard<'a>(&'a AtomicBool);

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Mutation controller returned by [`use_mcp_toggle`].
pub struct McpToggleMutation<H: McpToggleHost> {
    host: Arc<H>,
    directory: Option<McpDirectoryAccessor>,
    on_success: Option<McpOnSuccessFn>,
    pending: AtomicBool,
    last_error: Mutex<Option<String>>,
}

impl<H: McpToggleHost> McpToggleMutation<H> {
    pub fn is_pending(&self) -> bool {
        self.pending.load(Ordering::SeqCst)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().unwrap().clone()
    }

    fn location(&self) -> Option<McpLocationRef> {
        let value = match &self.directory {
            Some(accessor) => accessor(),
            None => self.host.default_directory(),
        };
        value
            .filter(|dir| !dir.is_empty())
            .map(|directory| McpLocationRef { directory })
    }

    async fn run_mutation(&self, input: McpToggleInput) -> Result<(), String> {
        let (name, explicit_enabled, input_dir, is_toggle) = match input {
            McpToggleInput::Toggle(name) => (name, None, None, true),
            McpToggleInput::Set {
                name,
                enabled,
                directory,
            } => (name, Some(enabled), directory, false),
        };

        let location = match input_dir.filter(|d| !d.is_empty()) {
            Some(directory) => Some(McpLocationRef { directory }),
            None => self.location(),
        };

        let servers = self.host.list_mcp_servers(location.clone()).await?;
        let Some(server) = servers.into_iter().find(|item| item.name == name) else {
            return Ok(());
        };
        if server.status == McpServerStatus::Pending && is_toggle {
            return Ok(());
        }

        let enabled =
            explicit_enabled.unwrap_or_else(|| server.status != McpServerStatus::Connected);

        if !enabled {
            self.host
                .disconnect_mcp(name.clone(), location.clone())
                .await?;
        }

        if enabled && server.status != McpServerStatus::NeedsAuth {
            self.host
                .connect_mcp(name.clone(), location.clone())
                .await?;
        }

        self.host.invalidate_mcp_servers(location.as_ref());
        self.host.sync_mcp_servers(location.clone()).await?;
        let current = self
            .host
            .cached_mcp_servers(location.as_ref())
            .and_then(|list| list.into_iter().find(|item| item.name == name));

        if enabled
            && let Some(ref cur) = current
            && cur.status == McpServerStatus::NeedsAuth
            && let Some(ref integration_id) = cur.integration_id
            && !integration_id.is_empty()
        {
            let integration = self
                .host
                .get_integration(integration_id.clone(), location.clone())
                .await?;

            let oauth_method = integration.as_ref().and_then(|info| {
                info.methods.iter().find_map(|item| match item {
                    IntegrationMethod::Oauth(oauth)
                        if oauth.form.as_ref().is_none_or(Vec::is_empty) =>
                    {
                        Some(oauth)
                    }
                    _ => None,
                })
            });

            let Some(method) = oauth_method else {
                let mut params = BTreeMap::new();
                params.insert("name".to_owned(), name);
                return Err(self
                    .host
                    .translate("mcp.auth.interactiveForm", Some(&params)));
            };

            let attempt = self
                .host
                .connect_integration_oauth(
                    integration_id.clone(),
                    method.id.as_str().to_owned(),
                    location.clone(),
                )
                .await?;

            self.host.open_external(&attempt.url);
        }

        self.host.invalidate_mcp_resources(location.as_ref());
        let sync_resources = self.host.sync_mcp_resources(location);
        match &self.on_success {
            Some(cb) => {
                let success_fut = cb();
                tokio::try_join!(sync_resources, success_fut)?;
            }
            None => {
                sync_resources.await?;
            }
        }

        // A successful HTTP response can still leave the MCP connection in a failed state.
        if let Some(McpServerStatus::Failed { error }) = current.as_ref().map(|c| &c.status) {
            return Err(format!("{name}: {error}"));
        }

        Ok(())
    }

    pub async fn mutate(&self, input: McpToggleInput) -> Result<(), String> {
        self.pending.store(true, Ordering::SeqCst);
        let _guard = PendingGuard(&self.pending);

        let result = self.run_mutation(input).await;
        match &result {
            Ok(()) => {
                *self.last_error.lock().unwrap() = None;
            }
            Err(err) => {
                *self.last_error.lock().unwrap() = Some(err.clone());
                let title = self.host.translate("common.requestFailed", None);
                self.host.show_error_toast(title, err.clone());
            }
        }
        result
    }
}

/// Builds an MCP connect/disconnect toggle mutation matching `useMcpToggle` in `mcp.ts`.
pub fn use_mcp_toggle<H: McpToggleHost>(
    host: Arc<H>,
    directory: Option<McpDirectoryAccessor>,
    on_success: Option<McpOnSuccessFn>,
) -> McpToggleMutation<H> {
    McpToggleMutation {
        host,
        directory,
        on_success,
        pending: AtomicBool::new(false),
        last_error: Mutex::new(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form::{Field, StringField};
    use crate::schema::integration::{AttemptID, AttemptMode, AttemptTime, OAuthMethod};
    use crate::schema::integration_id::{IntegrationID, IntegrationMethodID};
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct MockHostState {
        default_dir: Option<String>,
        listed: Vec<McpServerInfo>,
        synced: Vec<McpServerInfo>,
        integration: Option<IntegrationInfo>,
        oauth_url: String,
        events: Vec<String>,
        opened_urls: Vec<String>,
        toasts: Vec<(String, String)>,
    }

    struct MockHost {
        state: Mutex<MockHostState>,
    }

    impl MockHost {
        fn new(state: MockHostState) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(state),
            })
        }
    }

    impl McpToggleHost for MockHost {
        fn default_directory(&self) -> Option<String> {
            self.state.lock().unwrap().default_dir.clone()
        }

        fn list_mcp_servers(
            &self,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Vec<McpServerInfo>, String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("list:{dir}"));
            let items = guard.listed.clone();
            Box::pin(async move { Ok(items) })
        }

        fn connect_mcp(
            &self,
            server: String,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("connect:{server}:{dir}"));
            Box::pin(async { Ok(()) })
        }

        fn disconnect_mcp(
            &self,
            server: String,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("disconnect:{server}:{dir}"));
            Box::pin(async { Ok(()) })
        }

        fn invalidate_mcp_servers(&self, _location: Option<&McpLocationRef>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("invalidate-servers".to_owned());
        }

        fn sync_mcp_servers(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            self.state
                .lock()
                .unwrap()
                .events
                .push("sync-servers".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn cached_mcp_servers(
            &self,
            _location: Option<&McpLocationRef>,
        ) -> Option<Vec<McpServerInfo>> {
            Some(self.state.lock().unwrap().synced.clone())
        }

        fn get_integration(
            &self,
            integration_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Option<IntegrationInfo>, String>> {
            let mut guard = self.state.lock().unwrap();
            guard.events.push(format!("integration-get:{integration_id}"));
            let info = guard.integration.clone();
            Box::pin(async move { Ok(info) })
        }

        fn connect_integration_oauth(
            &self,
            integration_id: String,
            method_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Attempt, String>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("oauth-connect:{integration_id}:{method_id}"));
            let url = guard.oauth_url.clone();
            Box::pin(async move {
                Ok(Attempt {
                    attempt_id: AttemptID("con_1".to_owned()),
                    url,
                    instructions: String::new(),
                    mode: AttemptMode::Auto,
                    time: AttemptTime {
                        created: 0.0,
                        expires: 100.0,
                    },
                })
            })
        }

        fn open_external(&self, url: &str) {
            self.state.lock().unwrap().opened_urls.push(url.to_owned());
        }

        fn invalidate_mcp_resources(&self, _location: Option<&McpLocationRef>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("invalidate-resources".to_owned());
        }

        fn sync_mcp_resources(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            self.state
                .lock()
                .unwrap()
                .events
                .push("sync-resources".to_owned());
            Box::pin(async { Ok(()) })
        }

        fn translate(&self, key: &str, params: Option<&BTreeMap<String, String>>) -> String {
            match key {
                "common.requestFailed" => "Request failed".to_owned(),
                "mcp.auth.interactiveForm" => {
                    let name = params
                        .and_then(|p| p.get("name"))
                        .map(String::as_str)
                        .unwrap_or("");
                    format!("MCP server {name} requires an interactive authentication form")
                }
                _ => key.to_owned(),
            }
        }

        fn show_error_toast(&self, title: String, description: String) {
            self.state.lock().unwrap().toasts.push((title, description));
        }
    }

    #[tokio::test]
    async fn toggles_connect_disconnect_and_skips_pending_string_toggle() {
        let host = MockHost::new(MockHostState {
            default_dir: Some("/repo".to_owned()),
            listed: vec![
                McpServerInfo {
                    name: "docs".to_owned(),
                    status: McpServerStatus::Disconnected,
                    integration_id: None,
                },
                McpServerInfo {
                    name: "busy".to_owned(),
                    status: McpServerStatus::Pending,
                    integration_id: None,
                },
            ],
            synced: vec![McpServerInfo {
                name: "docs".to_owned(),
                status: McpServerStatus::Connected,
                integration_id: None,
            }],
            ..Default::default()
        });

        let success_calls = Arc::new(AtomicUsize::new(0));
        let success_cb = Arc::clone(&success_calls);
        let toggle = use_mcp_toggle(
            Arc::clone(&host),
            None,
            Some(Arc::new(move || {
                let success_cb = Arc::clone(&success_cb);
                Box::pin(async move {
                    success_cb.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
            })),
        );

        // String toggle ignores pending server.
        toggle
            .mutate(McpToggleInput::Toggle("busy".to_owned()))
            .await
            .unwrap();
        assert_eq!(success_calls.load(Ordering::SeqCst), 0);

        // String toggle connects disconnected server.
        toggle
            .mutate(McpToggleInput::Toggle("docs".to_owned()))
            .await
            .unwrap();
        assert_eq!(success_calls.load(Ordering::SeqCst), 1);
        assert!(
            host.state
                .lock()
                .unwrap()
                .events
                .contains(&"connect:docs:/repo".to_owned())
        );

        // Explicit Set with directory override disconnects.
        toggle
            .mutate(McpToggleInput::Set {
                name: "docs".to_owned(),
                enabled: false,
                directory: Some("/override".to_owned()),
            })
            .await
            .unwrap();
        assert!(
            host.state
                .lock()
                .unwrap()
                .events
                .contains(&"disconnect:docs:/override".to_owned())
        );
    }

    #[tokio::test]
    async fn opens_oauth_for_needs_auth_and_rejects_interactive_form_only() {
        let host = MockHost::new(MockHostState {
            default_dir: Some("/repo".to_owned()),
            listed: vec![McpServerInfo {
                name: "linear".to_owned(),
                status: McpServerStatus::NeedsAuth,
                integration_id: Some("int_linear".to_owned()),
            }],
            synced: vec![McpServerInfo {
                name: "linear".to_owned(),
                status: McpServerStatus::NeedsAuth,
                integration_id: Some("int_linear".to_owned()),
            }],
            integration: Some(IntegrationInfo {
                id: IntegrationID::new("int_linear"),
                name: "Linear".to_owned(),
                metadata: None,
                methods: vec![IntegrationMethod::Oauth(OAuthMethod {
                    id: IntegrationMethodID::new("oauth_direct"),
                    label: "OAuth".to_owned(),
                    form: None,
                })],
                connections: vec![],
            }),
            oauth_url: "https://auth.example/linear".to_owned(),
            ..Default::default()
        });

        let toggle = use_mcp_toggle(Arc::clone(&host), None, None);
        toggle
            .mutate(McpToggleInput::Toggle("linear".to_owned()))
            .await
            .unwrap();

        {
            let state = host.state.lock().unwrap();
            assert!(
                !state
                    .events
                    .iter()
                    .any(|e| e.starts_with("connect:linear")),
                "needs_auth should skip mcp.connect"
            );
            assert_eq!(state.opened_urls, vec!["https://auth.example/linear"]);
        }

        // When only an interactive-form OAuth method exists, fail and show toast.
        host.state.lock().unwrap().integration = Some(IntegrationInfo {
            id: IntegrationID::new("int_linear"),
            name: "Linear".to_owned(),
            metadata: None,
            methods: vec![IntegrationMethod::Oauth(OAuthMethod {
                id: IntegrationMethodID::new("oauth_form"),
                label: "OAuth Form".to_owned(),
                form: Some(vec![Field::String(StringField {
                    key: "tenant".to_owned(),
                    ..Default::default()
                })]),
            })],
            connections: vec![],
        });

        let err = toggle
            .mutate(McpToggleInput::Toggle("linear".to_owned()))
            .await
            .unwrap_err();
        assert_eq!(
            err,
            "MCP server linear requires an interactive authentication form"
        );
        assert_eq!(
            host.state.lock().unwrap().toasts,
            vec![("Request failed".to_owned(), err)]
        );
    }

    #[tokio::test]
    async fn reports_failed_status_after_sync_via_error_toast() {
        let host = MockHost::new(MockHostState {
            default_dir: Some("/repo".to_owned()),
            listed: vec![McpServerInfo {
                name: "broken".to_owned(),
                status: McpServerStatus::Disconnected,
                integration_id: None,
            }],
            synced: vec![McpServerInfo {
                name: "broken".to_owned(),
                status: McpServerStatus::Failed {
                    error: "connection refused".to_owned(),
                },
                integration_id: None,
            }],
            ..Default::default()
        });

        let toggle = use_mcp_toggle(Arc::clone(&host), None, None);
        let err = toggle
            .mutate(McpToggleInput::Toggle("broken".to_owned()))
            .await
            .unwrap_err();
        assert_eq!(err, "broken: connection refused");
        assert!(!toggle.is_pending());
        assert_eq!(toggle.last_error().as_deref(), Some("broken: connection refused"));
        assert_eq!(
            host.state.lock().unwrap().toasts,
            vec![(
                "Request failed".to_owned(),
                "broken: connection refused".to_owned()
            )]
        );
    }
}
