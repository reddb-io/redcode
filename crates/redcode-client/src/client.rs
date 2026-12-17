//! Async HTTP + SSE client for communicating with a local or remote Redcode server.

use crate::models::{
    ActiveSessionInfo, AgentInfo, ArtifactInfo, AutomationInfo, BranchInfo, CommandInfo,
    CreatorComponentInfo, CreatorPluginInfo, CredentialInfo, DataEnvelope, DesignInfo,
    FileDiffInfo, ForeignSessionInfo, ForeignSourceInfo, FormInfo, FsEntry, GoalState,
    HarnessSnapshot, InboxItem, McpServerInfo, McpToolInfo, MemoryCaptureInfo, ModelInfo, ModelRef,
    MonitorInfo, PermissionReply, PermissionRequest, PluginInfo, ProjectInfo, PromptAttachment,
    PromptDelivery, ProviderInfo, PtyConnectToken, PtyInfo, ReferenceInfo, RemoteAccessInfo,
    SavedPermissionInfo, ServerInfo, SessionInfo, SessionMessage, ShellInfo, ShellOutput,
    SkillInfo, TodoInfo, VcsInfo, WebSearchProviderInfo, WorkerInvitation, WorkerSnapshot,
    WorktreeInfo,
};
use crate::service::Endpoint;
use crate::sse::{SseDecoder, SseEvent};
use reqwest::{Client, Method, RequestBuilder};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tokio::sync::mpsc;

/// Server result for a comparison against an exact worktree snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSaveStatus {
    Saved,
    Conflict,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EditorQuery {
    Files,
    Text,
    Symbols,
    Outline,
    Problems,
}

#[derive(Debug, serde::Deserialize)]
pub struct EditorTarget {
    pub path: String,
    pub line: usize,
    pub label: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct EditorResults {
    pub status: String,
    pub items: Vec<EditorTarget>,
    pub truncated: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct EditorIssue {
    pub line: usize,
    pub severity: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct EditorLocation {
    pub path: String,
    pub line: usize,
    pub character: usize,
    pub label: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct RenameEdit {
    pub path: String,
    pub original: String,
    pub text: String,
    pub count: usize,
}

#[derive(Debug, serde::Deserialize)]
pub struct EditorNavigation {
    pub status: String,
    pub items: Vec<EditorLocation>,
    pub hover: String,
    pub edits: Vec<RenameEdit>,
    pub truncated: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct EditorDiagnostics {
    pub status: String,
    pub items: Vec<EditorIssue>,
    pub truncated: bool,
}

#[derive(Debug)]
pub enum ClientError {
    Http(reqwest::Error),
    Status { status: u16, body: String },
    Decode(serde_json::Error),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(err) => write!(f, "HTTP transport error: {err}"),
            Self::Status { status, body } => write!(f, "Server returned HTTP {status}: {body}"),
            Self::Decode(err) => write!(f, "Failed to decode server JSON: {err}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<reqwest::Error> for ClientError {
    fn from(value: reqwest::Error) -> Self {
        Self::Http(value)
    }
}

impl From<serde_json::Error> for ClientError {
    fn from(value: serde_json::Error) -> Self {
        Self::Decode(value)
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn local_ide_handoff_uses_the_parsed_host() {
        for (url, expected) in [
            ("http://localhost:4096", true),
            ("https://127.0.0.1:35555", true),
            ("http://[::1]:3000", true),
            ("http://localhost.example.org", false),
            ("https://127.0.0.1.example.org", false),
        ] {
            let client = RedcodeClient::new(Endpoint::new(url, None));
            assert_eq!(client.is_loopback(), expected, "{url}");
        }
    }

    #[test]
    fn history_search_encodes_scope_and_literal_terms() {
        let client = RedcodeClient::new(Endpoint::new("http://localhost:35555", None));
        let request = client.session_search_request(" Fix 100% & C++ ", true, Some(r"D:\code & docs"))
            .build().unwrap();
        let params: BTreeMap<_, _> = request.url().query_pairs().into_owned().collect();
        assert_eq!(params["parentID"], "null");
        assert_eq!(params["archived"], "only");
        assert_eq!(params["search"], "Fix 100% & C++");
        assert_eq!(params["directory"], r"D:\code & docs");
        let all = client.session_search_request("hello", false, None).build().unwrap();
        assert!(all.url().query_pairs().any(|(k, v)| k == "archived" && v == "exclude"));
        assert!(!all.url().query_pairs().any(|(k, _)| k == "directory"));
    }
}

/// Typed client for Redcode's HTTP & SSE API (`redcode serve`).
#[derive(Clone)]
pub struct RedcodeClient {
    http: Client,
    endpoint: Endpoint,
    provider_directory: String,
}

impl RedcodeClient {
    pub fn new(endpoint: Endpoint) -> Self {
        Self {
            http: Client::new(),
            endpoint,
            provider_directory: String::new(),
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub fn is_loopback(&self) -> bool {
        reqwest::Url::parse(&self.endpoint.url).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        })
    }

    /// Keep provider sign-in, polling and catalog maintenance on the same project.
    pub fn for_provider_directory(&self, directory: &str) -> Self {
        Self {
            provider_directory: directory.to_owned(),
            ..self.clone()
        }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.endpoint.url, path);
        let mut req = self.http.request(method, url);
        if let Some(auth) = self.endpoint.authorization_header() {
            req = req.header("authorization", auth);
        }
        if path.starts_with("/api/integration")
            || path.starts_with("/api/provider/")
            || path.starts_with("/api/experimental/provider/")
        {
            self.with_location(req, &self.provider_directory)
        } else {
            req
        }
    }

    fn with_location(&self, req: RequestBuilder, directory: &str) -> RequestBuilder {
        if directory.trim().is_empty() {
            req
        } else {
            req.query(&[("location[directory]", directory)])
        }
    }

    async fn send_json<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T, ClientError> {
        let response = req.send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(ClientError::Status {
                status: status.as_u16(),
                body: text,
            });
        }
        Ok(serde_json::from_str(&text)?)
    }

    async fn send_json_or_empty(&self, req: RequestBuilder) -> Result<Value, ClientError> {
        let response = req.send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(ClientError::Status {
                status: status.as_u16(),
                body: text,
            });
        }
        if status.as_u16() == 204 || text.trim().is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }

    async fn send_empty(&self, req: RequestBuilder) -> Result<(), ClientError> {
        let response = req.send().await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            return Err(ClientError::Status { status, body });
        }
        Ok(())
    }

    pub async fn server_info(&self) -> Result<ServerInfo, ClientError> {
        self.send_json(self.request(Method::GET, "/api/info")).await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, ClientError> {
        self.list_sessions_filtered(None, 100).await
    }

    pub async fn session_info(&self, id: &str) -> Result<Option<SessionInfo>, ClientError> {
        if id.is_empty()
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Ok(None);
        }
        let req = self.request(Method::GET, &format!("/api/session/{id}"));
        let envelope: DataEnvelope<SessionInfo> = self.send_json(req).await?;
        Ok((envelope.data.id == id).then_some(envelope.data))
    }

    pub async fn list_sessions_filtered(
        &self,
        archived: Option<bool>,
        limit: usize,
    ) -> Result<Vec<SessionInfo>, ClientError> {
        let mut req = self.request(Method::GET, "/api/session").query(&[
            ("limit", limit.to_string()),
            ("order", "desc".to_owned()),
        ]);
        if let Some(arch) = archived {
            req = req.query(&[("archived", if arch { "only" } else { "exclude" })]);
        }
        let envelope: DataEnvelope<Vec<SessionInfo>> = self.send_json(req).await?;
        Ok(envelope.data)
    }

    fn session_search_request(&self, search: &str, archived: bool, directory: Option<&str>) -> RequestBuilder {
        let request = self.request(Method::GET, "/api/session").query(&[
            ("search", search.trim()),
            ("parentID", "null"),
            ("limit", "100"),
            ("order", "desc"),
            ("archived", if archived { "only" } else { "exclude" }),
        ]);
        match directory {
            Some(path) => request.query(&[("directory", path)]),
            None => request,
        }
    }

    pub async fn search_sessions(
        &self, search: &str, archived: bool, directory: Option<&str>,
    ) -> Result<Vec<SessionInfo>, ClientError> {
        let request = self.session_search_request(search, archived, directory);
        let response: DataEnvelope<Vec<SessionInfo>> = self.send_json(request).await?;
        Ok(response.data)
    }

    pub async fn list_active_sessions(
        &self,
    ) -> Result<BTreeMap<String, ActiveSessionInfo>, ClientError> {
        let envelope: DataEnvelope<BTreeMap<String, ActiveSessionInfo>> = self
            .send_json(self.request(Method::GET, "/api/session/active"))
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_agents(&self, directory: &str) -> Result<Vec<AgentInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<AgentInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/agent"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_models(&self, directory: &str) -> Result<Vec<ModelInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<ModelInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/model"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn default_model(&self, directory: &str) -> Result<Option<ModelInfo>, ClientError> {
        let envelope: DataEnvelope<Option<ModelInfo>> = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/model/default"), directory),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_todos(&self, session_id: &str) -> Result<Vec<TodoInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/todo");
        let envelope: DataEnvelope<Vec<TodoInfo>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn switch_agent(&self, session_id: &str, agent: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/agent");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "agent": agent })),
        )
        .await
    }

    pub async fn switch_model(
        &self,
        session_id: &str,
        model: &ModelRef,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/model");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "model": model })),
        )
        .await
    }

    pub async fn update_session_group(&self, id: &str, group: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{id}");
        self.send_empty(self.request(Method::PATCH, &path).json(&json!({ "threadGroup": group }))).await
    }

    pub async fn update_session_title(
        &self,
        session_id: &str,
        title: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}");
        self.send_empty(
            self.request(Method::PATCH, &path)
                .json(&json!({ "title": title })),
        )
        .await
    }

    pub async fn archive_session(
        &self,
        session_id: &str,
        archived: bool,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/archive");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "archived": archived })),
        )
        .await
    }

    pub async fn delete_session(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn fork_session(
        &self,
        session_id: &str,
        before: Option<&str>,
    ) -> Result<SessionInfo, ClientError> {
        let path = format!("/api/session/{session_id}/fork");
        let payload = match before {
            Some(msg_id) => json!({ "before": msg_id }),
            None => json!({}),
        };
        let envelope: DataEnvelope<SessionInfo> = self
            .send_json(self.request(Method::POST, &path).json(&payload))
            .await?;
        Ok(envelope.data)
    }

    pub async fn create_session(
        &self,
        directory: &str,
        title: Option<&str>,
        agent: Option<&str>,
    ) -> Result<SessionInfo, ClientError> {
        let mut payload = serde_json::Map::new();
        payload.insert("location".to_owned(), json!({ "directory": directory }));
        if let Some(title) = title {
            payload.insert("title".to_owned(), json!(title));
        }
        if let Some(agent) = agent {
            payload.insert("agent".to_owned(), json!(agent));
        }
        let envelope: DataEnvelope<SessionInfo> = self
            .send_json(
                self.request(Method::POST, "/api/session")
                    .json(&Value::Object(payload)),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_messages(&self, session_id: &str) -> Result<Vec<SessionMessage>, ClientError> {
        let path = format!("/api/session/{session_id}/message?limit=100");
        let envelope: DataEnvelope<Vec<SessionMessage>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    /// Fetch newest first on the wire, then expose chronological rows to the desktop.
    pub async fn message_page(
        &self,
        session_id: &str,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<(Vec<SessionMessage>, Option<String>), ClientError> {
        #[derive(serde::Deserialize)]
        struct Cursor {
            next: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct Page {
            data: Vec<SessionMessage>,
            cursor: Option<Cursor>,
        }
        let path = format!("/api/session/{session_id}/message");
        let request = self.request(Method::GET, &path).query(&[("limit", limit)]);
        let request = match cursor {
            Some(value) => request.query(&[("cursor", value)]),
            None => request.query(&[("order", "desc")]),
        };
        let mut page: Page = self.send_json(request).await?;
        page.data.reverse();
        Ok((page.data, page.cursor.and_then(|cursor| cursor.next)))
    }

    pub async fn list_session_diffs(
        &self,
        session_id: &str,
    ) -> Result<Vec<FileDiffInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/diff?scope=session&context=3");
        let envelope: DataEnvelope<Vec<FileDiffInfo>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn send_prompt(&self, session_id: &str, text: &str) -> Result<(), ClientError> {
        self.send_prompt_with_options(session_id, text, None, &[])
            .await
    }

    pub async fn send_prompt_with_options(
        &self,
        session_id: &str,
        text: &str,
        delivery: Option<PromptDelivery>,
        attachments: &[PromptAttachment],
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/prompt");
        let mut payload = serde_json::Map::new();
        payload.insert("text".to_owned(), json!(text));
        if let Some(d) = delivery {
            payload.insert("delivery".to_owned(), json!(d));
        }
        if !attachments.is_empty() {
            let files: Vec<Value> = attachments.iter().map(Self::prompt_file).collect();
            payload.insert("files".to_owned(), Value::Array(files));
        }
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&Value::Object(payload)),
        )
        .await
    }

    pub async fn prompt_context(&self, sid: &str, mid: &str) -> Result<Value,ClientError> {
        let path=format!("/api/session/{sid}/message/{mid}");
        let result:DataEnvelope<Value>=self.send_json(self.request(Method::GET,&path)).await?;
        Ok(result.data)
    }

    pub async fn last_prompt_context(&self, sid:&str) -> Result<Option<Value>,ClientError>{
        let result:DataEnvelope<Vec<Value>>=self.send_json(self.request(Method::GET,&format!("/api/session/{sid}/message?limit=1&order=desc"))).await?;
        Ok(result.data.into_iter().next().filter(|v|v["type"]=="user"))
    }

    pub fn inline_image(uri: &str) -> Option<Vec<u8>> {
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        let (kind,data)=uri.split_once(";base64,")?;
        if !matches!(kind,"data:image/png"|"data:image/jpeg"|"data:image/webp"|"data:image/gif") || data.len()>16*1024*1024{return None}
        STANDARD.decode(data).ok()
    }

    pub fn prompt_file(a: &PromptAttachment) -> Value {
        let uri = if a.path.starts_with("data:")
            || a.path.starts_with("file://")
            || a.path.starts_with("media:")
        {
            a.path.clone()
        } else {
            reqwest::Url::from_file_path(&a.path)
                .map(|u| u.to_string())
                .unwrap_or_else(|_| format!("file://{}", a.path.replace('\\', "/")))
        };
        json!({"uri":uri,"name":a.name})
    }

    pub async fn can_rewrite_inbox(&self, session: &str) -> Result<bool, ClientError> {
        let value: Value = self
            .send_json(self.request(Method::GET, &format!("/api/session/{session}")))
            .await?;
        let info = value.get("data").unwrap_or(&value);
        Ok(info["id"] == session && info["revert"].is_null() && info["time"]["archived"].is_null())
    }

    pub async fn admit_inbox(&self, session: &str, body: &Value) -> Result<(), ClientError> {
        self.send_empty(
            self.request(Method::POST, &format!("/api/session/{session}/prompt"))
                .json(body),
        )
        .await
    }

    // ---------- M2: Commands, Skills, Inbox, Goal ----------

    pub async fn list_commands(&self, directory: &str) -> Result<Vec<CommandInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<CommandInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/command"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn run_command_in_session(
        &self,
        session_id: &str,
        name: &str,
        arguments: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/command");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "name": name, "arguments": arguments })),
        )
        .await
    }

    pub async fn list_skills(&self, directory: &str) -> Result<Vec<SkillInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<SkillInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/skill"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_inbox(&self, session_id: &str) -> Result<Vec<InboxItem>, ClientError> {
        let path = format!("/api/session/{session_id}/inbox");
        let envelope: DataEnvelope<Vec<InboxItem>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn cancel_inbox_item(
        &self,
        session_id: &str,
        inbox_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/inbox/{inbox_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn update_inbox_delivery(
        &self,
        session_id: &str,
        inbox_id: &str,
        delivery: PromptDelivery,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/inbox/{inbox_id}");
        self.send_empty(
            self.request(Method::PATCH, &path)
                .json(&json!({ "delivery": delivery })),
        )
        .await
    }

    pub async fn get_goal(&self, session_id: &str) -> Result<Option<GoalState>, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/goal");
        let body: Value = self.send_json(self.request(Method::GET, &path)).await?;
        let target = body.get("data").cloned().unwrap_or(body);
        Ok(GoalState::decode(target)?)
    }

    pub async fn start_goal(
        &self,
        session_id: &str,
        goal: &str,
        max_iterations: Option<u32>,
    ) -> Result<(), ClientError> {
        let path = format!("/api/experimental/session/{session_id}/goal");
        let mut payload = serde_json::Map::new();
        payload.insert("objective".to_owned(), json!(goal));
        if let Some(max) = max_iterations {
            payload.insert("maxTurns".to_owned(), json!(max));
        }
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&Value::Object(payload)),
        )
        .await
    }

    pub async fn control_goal(&self, session_id: &str, action: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/session/{session_id}/goal/control");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "action": action })),
        )
        .await
    }

    // ---------- M3: PTY WebSocket, FS Explorer, Context, Artifacts, Revert ----------

    pub async fn list_ptys(&self, directory: &str) -> Result<Vec<PtyInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<PtyInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/pty"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn create_pty(
        &self,
        directory: &str,
        title: Option<&str>,
    ) -> Result<PtyInfo, ClientError> {
        let mut payload = serde_json::Map::new();
        if let Some(t) = title {
            payload.insert("title".to_owned(), json!(t));
        }
        let envelope: DataEnvelope<PtyInfo> = self
            .send_json(
                self.with_location(self.request(Method::POST, "/api/pty"), directory)
                    .json(&Value::Object(payload)),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn update_pty(
        &self,
        directory: &str,
        pty_id: &str,
        cols: Option<u16>,
        rows: Option<u16>,
        title: Option<&str>,
    ) -> Result<PtyInfo, ClientError> {
        let path = format!("/api/pty/{pty_id}");
        let mut payload = serde_json::Map::new();
        if let Some(t) = title {
            payload.insert("title".to_owned(), json!(t));
        }
        if let (Some(c), Some(r)) = (cols, rows) {
            payload.insert("size".to_owned(), json!({ "cols": c, "rows": r }));
        }
        let envelope: DataEnvelope<PtyInfo> = self
            .send_json(
                self.with_location(self.request(Method::PUT, &path), directory)
                    .json(&Value::Object(payload)),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn create_pty_connect_token(
        &self,
        directory: &str,
        pty_id: &str,
    ) -> Result<PtyConnectToken, ClientError> {
        let path = format!("/api/pty/{pty_id}/connect-token");
        let envelope: DataEnvelope<PtyConnectToken> = self
            .send_json(
                self.with_location(self.request(Method::POST, &path), directory)
                    .header("x-opencode-ticket", "1"),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn remove_pty(&self, directory: &str, pty_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/pty/{pty_id}");
        self.send_empty(self.with_location(self.request(Method::DELETE, &path), directory))
            .await
    }

    pub async fn fs_list(
        &self,
        directory: &str,
        subpath: Option<&str>,
    ) -> Result<Vec<FsEntry>, ClientError> {
        let mut req = self.with_location(self.request(Method::GET, "/api/fs/list"), directory);
        if let Some(p) = subpath.filter(|s| !s.is_empty()) {
            req = req.query(&[("path", p)]);
        }
        let envelope: DataEnvelope<Vec<FsEntry>> = self.send_json(req).await?;
        Ok(envelope.data)
    }

    pub async fn fs_find(
        &self,
        directory: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<FsEntry>, ClientError> {
        let envelope: DataEnvelope<Vec<FsEntry>> = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/fs/find"), directory)
                    .query(&[("query", query), ("limit", &limit.to_string())]),
            )
            .await?;
        Ok(envelope.data)
    }

    /// Only complete responses can back a review editor. Preserve literal URL delimiters
    /// in file names and reject a partial or oversized response before rendering it.
    pub async fn review_source(&self, directory: &str, file: &str) -> Result<Option<Vec<u8>>, ClientError> {
        const LIMIT: usize = 2 * 1024 * 1024;
        let mut req = self.with_location(self.request(Method::GET, "/api/fs/read"), directory).build()?;
        {
            let Ok(mut path) = req.url_mut().path_segments_mut() else { return Ok(None) };
            for part in file.split('/') {
                if matches!(part, "" | "." | "..") || part.contains(['\\', ':']) {
                    return Ok(None);
                }
                path.push(part);
            }
        }
        let mut response = self.http.execute(req).await?;
        if response.status() != reqwest::StatusCode::OK
            || response.content_length().is_some_and(|size| size > LIMIT as u64)
        {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len() + chunk.len() > LIMIT {
                return Ok(None);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Some(bytes))
    }

    pub async fn editor_search(
        &self,
        directory: &str,
        kind: EditorQuery,
        query: &str,
        file: Option<&str>,
    ) -> Result<EditorResults, ClientError> {
        let req = self.request(Method::POST, "/api/experimental/fs/editor-search");
        let mut body = json!({ "kind": kind, "query": query });
        if let Some(file) = file {
            body["path"] = json!(file);
        }
        let response: DataEnvelope<EditorResults> = self
            .send_json(self.with_location(req, directory).json(&body))
            .await?;
        Ok(response.data)
    }

    pub async fn editor_navigate(
        &self,
        directory: &str,
        at: &EditorLocation,
        text: &str,
        operation: &str,
        name: Option<&str>,
    ) -> Result<EditorNavigation, ClientError> {
        let req = self.request(Method::POST, "/api/experimental/fs/editor-navigate");
        let mut body = json!({ "path": at.path, "text": text, "line": at.line,
            "character": at.character, "operation": operation });
        if let Some(name) = name {
            body["name"] = json!(name);
        }
        let result: DataEnvelope<EditorNavigation> = self
            .send_json(self.with_location(req, directory).json(&body))
            .await?;
        Ok(result.data)
    }

    pub async fn editor_check(
        &self,
        directory: &str,
        path: &str,
        text: &str,
    ) -> Result<EditorDiagnostics, ClientError> {
        let req = self.request(Method::POST, "/api/experimental/fs/editor-check");
        let result: DataEnvelope<EditorDiagnostics> = self
            .send_json(self.with_location(req, directory).json(&json!({ "path": path, "text": text })))
            .await?;
        Ok(result.data)
    }

    pub async fn save_review(
        &self,
        directory: &str,
        path: &str,
        original: &str,
        text: &str,
    ) -> Result<ReviewSaveStatus, ClientError> {
        #[derive(serde::Deserialize)]
        struct ReviewResult {
            status: ReviewSaveStatus,
        }
        let request = self.request(Method::POST, "/api/experimental/fs/review-save");
        let result: DataEnvelope<ReviewResult> = self
            .send_json(self.with_location(request, directory).json(&json!({
                "path": path, "original": original, "text": text,
            })))
            .await?;
        Ok(result.data.status)
    }

    pub async fn fs_read_text(&self, directory: &str, rel_path: &str) -> Result<String, ClientError> {
        let clean = rel_path.trim_start_matches(['/', '\\']).replace('\\', "/");
        let path = format!("/api/fs/read/{clean}");
        let resp = self
            .with_location(self.request(Method::GET, &path), directory)
            .send()
            .await?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() {
            return Err(ClientError::Status {
                status: status.as_u16(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn list_context_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<SessionMessage>, ClientError> {
        let path = format!("/api/session/{session_id}/context");
        let envelope: DataEnvelope<Vec<SessionMessage>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn list_artifacts(&self, session_id: &str) -> Result<Vec<ArtifactInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/artifact");
        let envelope: DataEnvelope<Vec<ArtifactInfo>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn share_session(&self, session_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/share");
        self.send_json(self.request(Method::POST, &path)).await
    }

    pub async fn export_session(&self, session_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/export");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn compact_session(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/compact");
        self.send_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    // ---------- M4: Execution Graph, Monitors, VCS, BTW, Creator, Design, Import, Pairing ----------

    pub async fn execution_graph(&self, session_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/execution-graph");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn list_monitors(&self, session_id: &str) -> Result<Vec<MonitorInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/monitor");
        let envelope: DataEnvelope<Vec<MonitorInfo>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn cancel_monitor(
        &self,
        session_id: &str,
        monitor_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/monitor/{monitor_id}/cancel");
        self.send_empty(self.request(Method::POST, &path)).await
    }

    pub async fn vcs_status(&self, directory: &str) -> Result<VcsInfo, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/vcs"), directory))
            .await?;
        let target = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(target).unwrap_or(VcsInfo {
            branch: None,
            remote: None,
            dirty: None,
            ahead: None,
            behind: None,
        }))
    }

    pub async fn vcs_file_status(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(self.with_location(self.request(Method::GET, "/api/vcs/status"), directory))
            .await
    }

    pub async fn generate_btw(
        &self,
        session_id: &str,
        prompt: &str,
    ) -> Result<String, ClientError> {
        let path = format!("/api/session/{session_id}/generate");
        let body: Value = self
            .send_json(
                self.request(Method::POST, &path)
                    .json(&json!({ "prompt": prompt })),
            )
            .await?;
        let text = body
            .get("data")
            .and_then(|d| d.get("text").or(Some(d)))
            .and_then(Value::as_str)
            .or_else(|| body.get("text").and_then(Value::as_str))
            .map(str::to_owned)
            .unwrap_or_else(|| serde_json::to_string_pretty(&body).unwrap_or_default());
        Ok(text)
    }

    pub async fn list_creator_components(
        &self,
        directory: &str,
    ) -> Result<Vec<CreatorComponentInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/creator/component"), directory),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_creator_plugins(
        &self,
        directory: &str,
    ) -> Result<Vec<CreatorPluginInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/creator/plugin"), directory),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_designs(&self, session_id: &str) -> Result<Vec<DesignInfo>, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/design");
        let body: Value = self.send_json(self.request(Method::GET, &path)).await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_foreign_sources(&self) -> Result<Vec<ForeignSourceInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/experimental/session/import/sources"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_foreign_sessions(&self) -> Result<Vec<ForeignSessionInfo>, ClientError> {
        let sources = self.list_foreign_sources().await.unwrap_or_default();
        let mut all = Vec::new();
        for src in sources {
            let source_id = src.id;
            if let Ok(mut items) = self.list_foreign_sessions_for(&source_id).await {
                all.append(&mut items);
            }
        }
        Ok(all)
    }

    pub async fn list_foreign_sessions_for(
        &self,
        source: &str,
    ) -> Result<Vec<ForeignSessionInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/experimental/session/import/sessions")
                    .query(&[("source", source)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn import_foreign_session(
        &self,
        source: &str,
        foreign_id: &str,
        directory: &str,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/experimental/session/import/foreign")
                .json(&json!({ "source": source, "id": foreign_id, "directory": directory })),
        )
        .await
    }

    pub async fn remote_access_status(&self) -> Result<RemoteAccessInfo, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/remote-access"))
            .await?;
        let target = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(target).unwrap_or(RemoteAccessInfo {
            enabled: false,
            url: None,
            mode: None,
            active_codes: Vec::new(),
        }))
    }

    pub async fn create_pairing_code(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::POST, "/api/pair").json(&json!({})))
            .await
    }

    // ---------- M6: Agents Central (Automations, Inbox, Harness ops, Usage, Worktrees, Envs, Resources, Memory) ----------

    pub async fn list_automations(&self) -> Result<Vec<AutomationInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/automations"))
            .await?;
        let arr = body.get("data").unwrap_or(&body);
        let Some(rows)=arr.as_array()else{return Err(ClientError::Status{status:502,body:"Missing automation list.".into()})};
        rows.iter().map(|row|{
            let mut auto:AutomationInfo=serde_json::from_value(row.clone()).map_err(|_|ClientError::Status{status:502,body:"Invalid automation.".into()})?;
            let mut label=crate::agents_operations::schedule_label(row);
            if row["nextAt"].as_u64().is_some(){label.push_str(&format!(" · Next {}",crate::agents_operations::timestamp(&row["nextAt"])));}
            auto.schedule=Some(label);
            Ok(auto)
        }).collect()
    }

    pub async fn create_automation(
        &self,
        session_id: &str,
        body: Value,
    ) -> Result<Value, ClientError> {
        let suffix=if body["condition"].is_object(){"/conditional"}else{""};
        let path = format!("/api/session/{session_id}/automation{suffix}");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&body)).await
    }

    pub async fn automation_history(&self,session:&str,id:&str)->Result<Vec<Value>,ClientError>{
        let path=format!("/api/session/{session}/automation/{id}/history");
        let result:DataEnvelope<Vec<Value>>=self.send_json(self.request(Method::GET,&path)).await?;
        Ok(result.data.into_iter().filter(|r|r["automationID"]==id).collect())
    }

    pub async fn fleet_batch(&self,action:crate::agents_operations::Bulk,ids:&[String])->std::collections::BTreeSet<String>{
        use crate::agents_operations::{Bulk,eligible};
        let mut done=std::collections::BTreeSet::new();
        let Ok(rows)=self.send_json::<Value>(self.request(Method::GET,"/api/session?archived=exclude&limit=500")).await else{return done;};
        let Ok(active)=self.send_json::<Value>(self.request(Method::GET,"/api/session/active")).await else{return done;};
        let attention=if action==Bulk::Archive{self.list_global_attention().await.unwrap_or(Value::Null)}else{Value::Null};
        for id in eligible(action,ids,&rows,&active,&attention){
            let success=match action{
                Bulk::Archive=>self.archive_session(&id,true).await.is_ok(),
                Bulk::Interrupt=>self.interrupt_session(&id).await.unwrap_or(false),
            };
            if success{done.insert(id);}
        }
        done
    }

    pub async fn run_automation(
        &self,
        session_id: &str,
        automation_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/automation/{automation_id}/run");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&crate::agents_operations::run()),
        )
        .await
    }

    pub async fn list_global_attention(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/attention"))
            .await
    }

    pub async fn pending_requests(&self, directory: &str) -> (Vec<FormInfo>, Vec<PermissionRequest>, bool) {
        let (forms, permissions, partial, _) = self.inbox_requests(directory).await;
        (forms, permissions, partial)
    }

    pub async fn inbox_requests(&self, directory: &str) -> (Vec<FormInfo>, Vec<PermissionRequest>, bool, BTreeMap<String, crate::agents_forms::Question>) {
        let mut questions = BTreeMap::new();
        let Ok(response) = self.list_global_attention().await else {
            // Older servers only provide location-scoped lists.
            let forms = self.list_all_forms().await.unwrap_or_default();
            let permissions = self.list_all_permissions(directory).await.unwrap_or_default();
            return (forms, permissions, true, questions);
        };
        let mut partial = response["unavailable"].as_array().is_some_and(|items| !items.is_empty())
            || !response["data"].is_array();
        let mut forms = Vec::new();
        let mut permissions = Vec::new();
        for entry in response["data"].as_array().into_iter().flatten() {
            let Some(session) = entry["session"]["id"].as_str() else { partial = true; continue };
            for value in entry["forms"].as_array().into_iter().flatten() {
                match serde_json::from_value::<FormInfo>(value.clone()) {
                    Ok(form) if form.session_id == session => {
                        if let Some(question) = crate::agents_forms::Question::parse(value) {
                            questions.insert(json!([session, form.id]).to_string(), question);
                        }
                        forms.push(form);
                    }
                    _ => partial = true,
                }
            }
            for value in entry["permissions"].as_array().into_iter().flatten() {
                match serde_json::from_value::<PermissionRequest>(value.clone()) {
                    Ok(permission) if permission.session_id == session => permissions.push(permission),
                    _ => partial = true,
                }
            }
        }
        (forms, permissions, partial, questions)
    }

    pub async fn list_all_forms(&self) -> Result<Vec<FormInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/form"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_all_permissions(
        &self,
        directory: &str,
    ) -> Result<Vec<PermissionRequest>, ClientError> {
        let body: Value = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/permission/request"), directory),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn probe_harness(&self, provider_instance_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/{provider_instance_id}/probe");
        self.send_json(self.request(Method::POST, &path)).await
    }

    pub async fn login_harness(&self, provider_instance_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/{provider_instance_id}/login");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn harness_login_status(
        &self,
        provider_instance_id: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/harness/{provider_instance_id}/login");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn interrupt_harness_run(&self, run_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}/interrupt");
        self.send_empty(self.request(Method::POST, &path)).await
    }

    pub async fn close_harness_run(&self, run_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn session_stats(&self) -> Result<Value, ClientError> {
        self.session_stats_filtered(None, None, None, None).await
    }

    pub async fn session_stats_filtered(
        &self,
        from: Option<i64>,
        to: Option<i64>,
        project: Option<&str>,
        worktree: Option<&str>,
    ) -> Result<Value, ClientError> {
        let mut req = self.request(Method::GET, "/api/experimental/session/stats");
        if let Some(f) = from {
            req = req.query(&[("from", f.to_string())]);
        }
        if let Some(t) = to {
            req = req.query(&[("to", t.to_string())]);
        }
        if let Some(p) = project.filter(|s| !s.trim().is_empty()) {
            req = req.query(&[("project", p)]);
        }
        if let Some(w) = worktree.filter(|s| !s.trim().is_empty()) {
            req = req.query(&[("worktree", w)]);
        }
        self.send_json(req).await
    }

    pub async fn agents_history(&self, days: u32) -> Result<Value, ClientError> {
        let path = crate::agents_history::stats_path(days);
        self.send_json(self.request(Method::GET, &path)).await
    }

    async fn resolve_project_id(&self, project_id_or_dir: &str) -> Option<String> {
        let trimmed = project_id_or_dir.trim();
        if trimmed.is_empty() {
            return None;
        }
        let is_path = trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains(':');
        if !is_path {
            return Some(trimmed.to_owned());
        }
        let norm = trimmed.replace('\\', "/").trim_end_matches('/').to_lowercase();
        let projects = self.list_projects().await.ok()?;
        for proj in projects {
            for candidate in [proj.directory.as_deref(), proj.worktree.as_deref()]
                .into_iter()
                .flatten()
            {
                let c = candidate.replace('\\', "/").trim_end_matches('/').to_lowercase();
                if c == norm || norm.starts_with(&format!("{c}/")) {
                    return Some(proj.id);
                }
            }
        }
        None
    }

    pub async fn worktree_project(&self, dir: &str) -> Option<(String, String)> {
        if dir.trim().is_empty() {
            return None;
        }
        let normalize = |path: &str| {
            if path.contains('\\') || path.as_bytes().get(1) == Some(&b':') {
                path.replace('\\', "/").trim_end_matches('/').to_lowercase()
            } else {
                path.trim_end_matches('/').to_owned()
            }
        };
        let path = normalize(dir);
        let projects = self.list_projects().await.ok()?;
        let roots = projects
            .into_iter()
            .filter(|p| p.id != "global")
            .filter_map(|p| Some((p.id, p.worktree.or(p.directory)?)))
            .collect::<Vec<_>>();
        if let Some(pair) = roots
            .iter()
            .filter(|(_, root)| {
                let root = normalize(root);
                path == root || path.starts_with(&format!("{root}/"))
            })
            .max_by_key(|(_, root)| root.len())
        {
            return Some(pair.clone());
        }
        // Managed checkouts can live outside the canonical project directory.
        let snapshot = self.list_project_environments_for(dir).await.ok()?;
        let id = snapshot.get("data").unwrap_or(&snapshot)["projectID"].as_str()?;
        roots.into_iter().find(|(p, _)| p == id)
    }

    pub async fn list_worktrees(&self, directory_or_project_id: &str) -> Result<Vec<WorktreeInfo>, ClientError> {
        let Some(project_id) = self.resolve_project_id(directory_or_project_id).await else {
            return Ok(Vec::new());
        };
        self.list_worktrees_by_project(&project_id).await
    }

    pub async fn list_worktrees_by_project(
        &self,
        project_id: &str,
    ) -> Result<Vec<WorktreeInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/worktree")
                    .query(&[("projectID", project_id)]),
            )
            .await?;
        let mut arr = body.get("data").cloned().unwrap_or(body);
        if let Some(items) = arr.as_array_mut() {
            for item in items {
                if item["primary"].is_null() && item.is_object() {
                    item["primary"] = json!(
                        item["type"] == "root"
                            || (item["type"].is_null() && item["strategy"].is_null())
                    );
                }
            }
        }
        Ok(serde_json::from_value(arr)?)
    }

    pub async fn worktree_archives(&self, project: &str) -> Result<Vec<Value>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/worktree/archives")
                    .query(&[("projectID", project)]),
            )
            .await?;
        Ok(serde_json::from_value(
            body.get("data").cloned().unwrap_or(body),
        )?)
    }

    pub async fn restore_worktree(
        &self,
        project: &str,
        root: &str,
        archive: &Value,
    ) -> Result<Value, ClientError> {
        let payload =
            crate::agents_workspace::restore(project, root, archive).ok_or_else(|| {
                ClientError::Status {
                    status: 400,
                    body: "Select an archived worktree in this project.".into(),
                }
            })?;
        self.send_json(self.request(Method::POST, "/api/worktree").json(&payload))
            .await
    }

    pub async fn create_worktree(
        &self,
        directory_or_project_id: &str,
        name: Option<&str>,
    ) -> Result<Value, ClientError> {
        let project_id = self
            .resolve_project_id(directory_or_project_id)
            .await
            .ok_or_else(|| ClientError::Status {
                status: 400,
                body: format!("Could not resolve projectID for '{directory_or_project_id}'"),
            })?;
        self.create_worktree_for_project(&project_id, name, None)
            .await
    }

    pub async fn create_worktree_for_project(
        &self,
        project_id: &str,
        name: Option<&str>,
        branch: Option<&str>,
    ) -> Result<Value, ClientError> {
        let mut payload = serde_json::Map::new();
        payload.insert("projectID".to_owned(), json!(project_id));
        if let Some(n) = name.map(str::trim).filter(|s| !s.is_empty()) {
            payload.insert("name".to_owned(), json!(n));
        }
        if let Some(b) = branch.map(str::trim).filter(|s| !s.is_empty()) {
            payload.insert("branch".to_owned(), json!(b));
        }
        self.send_json(
            self.request(Method::POST, "/api/worktree")
                .json(&Value::Object(payload)),
        )
        .await
    }

    pub async fn list_project_environments(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/project-environments"))
            .await
    }

    pub async fn list_project_environments_for(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::GET, "/api/project-environments")
                .query(&[("directory", directory)]),
        )
        .await
    }

    pub async fn list_worker_environments(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/worker-environments"))
            .await
    }
    pub async fn control_environment(&self,id:&str,op:crate::agents_operations::EnvironmentAction)->Result<Value,ClientError>{
        let snapshot=self.list_worker_environments().await?;
        let allowed=snapshot["available"]==true && snapshot["environments"].as_array().into_iter().flatten().any(|env|{
            env["id"]==id && crate::agents_operations::EnvironmentAction::targets(env).any(|action|action==op)
        });
        if !allowed{return Err(ClientError::Status{status:409,body:"Environment state changed. Refresh to retry.".into()});}
        let req=self.request(Method::POST,&op.path(id));
        let req=if op==crate::agents_operations::EnvironmentAction::Register{req.json(&json!({}))}else{req};
        self.send_json_or_empty(req).await
    }

    pub async fn remove_worker(&self, worker_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/workers/{worker_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn probe_worker(&self, worker_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/workers/{worker_id}/probe");
        self.send_json(self.request(Method::POST, &path)).await
    }

    pub async fn host_resources(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/resources"))
            .await
    }

    pub async fn memory_snapshot(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/memory"))
            .await
    }

    pub async fn execution_memory(
        &self,
        worker: Option<&str>,
    ) -> (Option<Value>, Option<Vec<Value>>) {
        let Some(base) = crate::agents_workspace::memory_path(worker) else {
            return (None, None);
        };
        let load = |path: &str| self.send_json::<Value>(self.request(Method::GET, path));
        let snapshot = load(&base)
            .await
            .ok()
            .map(|mut v| v.get_mut("data").map(Value::take).unwrap_or(v));
        let captures = load(&format!("{base}/captures"))
            .await
            .ok()
            .and_then(|mut v| {
                serde_json::from_value(v.get_mut("data").map(Value::take).unwrap_or(v)).ok()
            });
        (snapshot, captures)
    }

    pub async fn capture_action(
        &self,
        op: crate::agents_workspace::Capture,
        kind: &str,
    ) -> Result<String, String> {
        let label = op.label;
        if op.method == "GET" {
            let response = self
                .request(Method::GET, &op.path)
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|_| "Capture download failed.")?;
            let bytes = response
                .bytes()
                .await
                .map_err(|_| "Incomplete capture download.")?;
            let path = crate::agents_workspace::save_capture(&op.path, kind, &bytes)?;
            return Ok(format!("Saved to {}", path.display()));
        }
        let request = match op.payload {
            Some(payload) => self.request(Method::POST, &op.path).json(&payload),
            None => self.request(Method::DELETE, &op.path),
        };
        self.send_json_or_empty(request)
            .await
            .map_err(|_| format!("{label} failed. Refresh the selected target."))?;
        Ok(format!("{label} request accepted."))
    }

    pub async fn list_memory_captures(&self) -> Result<Vec<MemoryCaptureInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/memory/captures"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn start_memory_capture(&self) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/memory/captures")
                .json(&json!({})),
        )
        .await
    }

    pub async fn todo_graph(&self, session_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/todo/graph");
        self.send_json(self.request(Method::GET, &path)).await
    }

    // ---------- M7: Settings (Providers, MCP, Projects, Saved Permissions, Agent Tools, Usage Reporter, Config, System, Credentials, WebSearch) ----------

    pub async fn list_providers(&self, directory: &str) -> Result<Vec<ProviderInfo>, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/provider"), directory))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr)?)
    }

    pub async fn list_integrations(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/integration"))
            .await
    }

    pub async fn connect_integration_key(
        &self,
        integration_id: &str,
        api_key: &str,
    ) -> Result<Value, ClientError> {
        self.connect_key_with_answers(integration_id, json!({"key":api_key}))
            .await
    }

    pub async fn connect_key_with_answers(
        &self,
        integration_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/key");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&payload))
            .await
    }

    pub async fn list_mcp_servers(
        &self,
        directory: &str,
    ) -> Result<Vec<McpServerInfo>, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/mcp"), directory))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_mcp_tools(&self, directory: &str) -> Result<Vec<McpToolInfo>, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/mcp/tool"), directory))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn mcp_add(
        &self,
        directory: &str,
        server: &str,
        config: Value,
    ) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}");
        self.send_empty(
            self.with_location(self.request(Method::PUT, &path), directory)
                .json(&json!({ "config": config })),
        )
        .await
    }

    pub async fn mcp_reload(&self, directory: &str) -> Result<(), ClientError> {
        self.send_empty(
            self.with_location(self.request(Method::POST, "/api/experimental/mcp/reload"), directory),
        )
        .await
    }

    pub async fn mcp_connect(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}/connect");
        self.send_empty(self.with_location(self.request(Method::POST, &path), directory))
            .await
    }

    pub async fn mcp_disconnect(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}/disconnect");
        self.send_empty(self.with_location(self.request(Method::POST, &path), directory))
            .await
    }

    pub async fn mcp_remove(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}");
        self.send_empty(self.with_location(self.request(Method::DELETE, &path), directory))
            .await
    }

    pub async fn mcp_restart_all(&self, directory: &str) -> Result<(), ClientError> {
        self.send_empty(
            self.with_location(
                self.request(Method::POST, "/api/experimental/mcp/restart"),
                directory,
            ),
        )
        .await
    }

    pub async fn list_projects(&self) -> Result<Vec<ProjectInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/project"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_lsp_status(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(self.with_location(self.request(Method::GET, "/api/lsp"), directory))
            .await
    }

    pub async fn list_saved_permissions(&self) -> Result<Vec<SavedPermissionInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/permission/saved"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn remove_saved_permission(&self, id: &str) -> Result<(), ClientError> {
        let path = format!("/api/permission/saved/{id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn list_agent_tools(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/agent-tools"))
            .await
    }

    pub async fn tool_activity(&self, path: &str) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, path).timeout(std::time::Duration::from_secs(10)))
            .await
    }

    pub async fn computer_use_action(
        &self,
        host: &crate::computer_use::Device,
        action: &crate::computer_use::Operation,
    ) -> Result<Value, &'static str> {
        let fresh = self.list_agent_tools().await.map_err(|_| "Host unavailable. Refresh and try again.")?;
        let (path, body) = host.prepare(&fresh, action)?;
        let mut request = self.request(Method::POST, path);
        if let Some(body) = body { request = request.json(&body); }
        self.send_json(request).await.map_err(|_| "Action unconfirmed. Refresh the host and runs before retrying.")
    }

    pub async fn revoke_computer_use(&self, binding: &crate::computer_use::Binding) -> Result<(), &'static str> {
        if !crate::computer_use::safe_id(&binding.run) { return Err("Invalid run ID."); }
        let response: Value = self.send_json(self.request(Method::DELETE, &binding.path())).await
            .map_err(|_| "Revocation unconfirmed. Refresh the run before retrying.")?;
        if !binding.revoked(&response) { return Err("The service did not confirm revocation."); }
        Ok(())
    }

    pub async fn list_credentials(&self) -> Result<Vec<CredentialInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/credential"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn usage_reporter_snapshot(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/usage-reporter"))
            .await
    }

    pub async fn flush_usage_reporter(&self) -> Result<(), ClientError> {
        self.send_empty(self.request(Method::POST, "/api/usage-reporter/flush"))
            .await
    }
    pub async fn flush_usage_reporter_snapshot(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::POST, "/api/usage-reporter/flush")).await
    }


    pub async fn get_config(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(self.with_location(self.request(Method::GET, "/api/config"), directory))
            .await
    }

    pub async fn system_info(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/system"))
            .await
    }

    pub async fn websearch_query(&self, query: &str) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/websearch")
                .json(&json!({ "query": query })),
        )
        .await
    }

    pub async fn interrupt_session(&self, session_id: &str) -> Result<bool, ClientError> {
        let path = format!("/api/session/{session_id}/interrupt");
        let body: Value = self.send_json(self.request(Method::POST, &path)).await?;
        Ok(body
            .get("interrupted")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    pub async fn list_forms(&self, session_id: &str) -> Result<Vec<FormInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/form");
        let envelope: DataEnvelope<Vec<FormInfo>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn reply_form(
        &self,
        session_id: &str,
        form_id: &str,
        answer: &BTreeMap<String, Value>,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/form/{form_id}/reply");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "answer": answer })),
        )
        .await
    }

    pub async fn cancel_form(
        &self,
        session_id: &str,
        form_id: &str,
        message: Option<&str>,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/form/{form_id}");
        let mut req = self.request(Method::DELETE, &path);
        if let Some(msg) = message {
            req = req.query(&[("message", msg)]);
        }
        self.send_empty(req).await
    }

    pub async fn list_permissions(
        &self,
        session_id: &str,
    ) -> Result<Vec<PermissionRequest>, ClientError> {
        let path = format!("/api/session/{session_id}/permission");
        let envelope: DataEnvelope<Vec<PermissionRequest>> =
            self.send_json(self.request(Method::GET, &path)).await?;
        Ok(envelope.data)
    }

    pub async fn reply_permission(
        &self,
        session_id: &str,
        request_id: &str,
        decision: PermissionReply,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/permission/{request_id}/reply");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "decision": decision })),
        )
        .await
    }

    pub async fn list_workers(&self) -> Result<WorkerSnapshot, ClientError> {
        self.send_json(self.request(Method::GET, "/api/workers")).await
    }

    pub async fn list_plans(&self) -> Result<Vec<Value>, ClientError> {
        self.send_json(self.request(Method::GET, "/api/workers/plans")).await
    }

    pub async fn worker_plan(&self, id: Option<&str>, body: Option<Value>) -> Result<Value, ClientError> {
        let path = match id {
            Some(id) if crate::agents_operations::id_ok(id) => format!("/api/workers/plans/{id}"),
            None if body.is_some() => "/api/workers/plans".to_owned(),
            _ => return Err(ClientError::Status {status:400, body:"Invalid plan ID.".into()}),
        };
        let request = match body {
            Some(payload) => self.request(Method::POST, &path).json(&payload),
            None => self.request(Method::GET, &path),
        };
        self.send_json(request).await
    }

    pub async fn invite_worker(
        &self,
        id: &str,
        tags: &[String],
    ) -> Result<WorkerInvitation, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/workers/invitations")
                .json(&json!({ "id": id, "tags": tags })),
        )
        .await
    }

    pub async fn list_harnesses(&self) -> Result<HarnessSnapshot, ClientError> {
        self.send_json(self.request(Method::GET, "/api/harness")).await
    }

    pub async fn list_shells(&self, directory: &str) -> Result<Vec<ShellInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<ShellInfo>> = self
            .send_json(self.with_location(self.request(Method::GET, "/api/shell"), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn run_shell(
        &self,
        directory: &str,
        command: &str,
    ) -> Result<ShellInfo, ClientError> {
        let envelope: DataEnvelope<ShellInfo> = self
            .send_json(
                self.with_location(self.request(Method::POST, "/api/shell"), directory)
                    .json(&json!({ "command": command })),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn get_shell(
        &self,
        directory: &str,
        shell_id: &str,
    ) -> Result<ShellInfo, ClientError> {
        let path = format!("/api/shell/{shell_id}");
        let envelope: DataEnvelope<ShellInfo> = self
            .send_json(self.with_location(self.request(Method::GET, &path), directory))
            .await?;
        Ok(envelope.data)
    }

    pub async fn shell_output(
        &self,
        directory: &str,
        shell_id: &str,
        cursor: u64,
        limit: u64,
    ) -> Result<ShellOutput, ClientError> {
        let path = format!("/api/shell/{shell_id}/output");
        let envelope: DataEnvelope<ShellOutput> = self
            .send_json(
                self.with_location(self.request(Method::GET, &path), directory)
                    .query(&[
                        ("cursor", &cursor.to_string()),
                        ("limit", &limit.to_string()),
                    ]),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn kill_shell(&self, directory: &str, shell_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/shell/{shell_id}");
        self.send_empty(self.with_location(self.request(Method::DELETE, &path), directory))
            .await
    }

    // ---------- Waves 1–5 Deep Parity Endpoints ----------

    /// Direct `!` shell command inside an active session (`POST /api/session/:id/shell`).
    pub async fn session_shell(
        &self,
        session_id: &str,
        command: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/shell");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "command": command })),
        )
        .await
    }

    /// Move a blocking foreground shell/subagent to background (`POST /api/session/:id/background`).
    pub async fn session_background(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/background");
        self.send_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    /// Stage a revert to a specific message (`POST /api/session/:id/revert/stage`).
    pub async fn stage_revert(
        &self,
        session_id: &str,
        message_id: &str,
        files: bool,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/revert/stage");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "messageID": message_id, "files": files })),
        )
        .await
    }

    /// Clear a staged revert / redo (`DELETE /api/session/:id/revert`).
    pub async fn clear_revert(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/revert");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    /// Commit a staged revert (`POST /api/session/:id/revert/commit`).
    pub async fn commit_revert(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/revert/commit");
        self.send_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    /// Move an idle session to another directory/worktree (`POST /api/session/:id/move`).
    pub async fn move_session(
        &self,
        session_id: &str,
        directory: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/move");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "directory": directory })),
        )
        .await
    }

    /// Load a workspace skill into an active session (`POST /api/experimental/session/:id/skill`).
    pub async fn session_load_skill(
        &self,
        session_id: &str,
        skill_name: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/skill");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "name": skill_name })),
        )
        .await
    }

    /// List VCS branches for New Session branch picker (`GET /api/vcs/branch`).
    pub async fn list_vcs_branches(
        &self,
        directory: &str,
        query: Option<&str>,
    ) -> Result<Vec<BranchInfo>, ClientError> {
        let mut req = self.with_location(self.request(Method::GET, "/api/vcs/branch"), directory);
        if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
            req = req.query(&[("query", q)]);
        }
        let body: Value = self.send_json(req).await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        if let Ok(branches) = serde_json::from_value::<Vec<BranchInfo>>(arr.clone()) {
            return Ok(branches);
        }
        if let Some(list) = arr.as_array() {
            return Ok(list
                .iter()
                .filter_map(|v| {
                    v.as_str().map(|name| BranchInfo {
                        name: name.to_owned(),
                        current: false,
                        remote: None,
                    })
                })
                .collect());
        }
        Ok(Vec::new())
    }

    /// Initialize Git in a project directory (`POST /api/vcs/init`).
    pub async fn vcs_init(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.with_location(self.request(Method::POST, "/api/vcs/init"), directory)
                .json(&json!({})),
        )
        .await
    }

    /// Get VCS diff (`working` or `branch` mode, `GET /api/vcs/diff`).
    pub async fn vcs_diff(
        &self,
        directory: &str,
        mode: &str,
    ) -> Result<Vec<FileDiffInfo>, ClientError> {
        let api_mode = if mode == "git" { "working" } else { mode };
        let body: Value = self
            .send_json(
                self.with_location(self.request(Method::GET, "/api/vcs/diff"), directory)
                    .query(&[("mode", api_mode)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    /// List workspace reference directories (`GET /api/reference`).
    pub async fn list_references(
        &self,
        directory: &str,
    ) -> Result<Vec<ReferenceInfo>, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/reference"), directory))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    /// Dual-reasoning System 1 / System 2 status (`GET /api/experimental/intelligence`).
    pub async fn intelligence_status(
        &self,
        session_id: Option<&str>,
    ) -> Result<Value, ClientError> {
        let mut req = self.request(Method::GET, "/api/experimental/intelligence");
        if let Some(sid) = session_id {
            req = req.query(&[("sessionID", sid)]);
        }
        self.send_json(req).await
    }

    /// Dual-reasoning evaluation history (`GET /api/experimental/intelligence/history`).
    pub async fn intelligence_history(
        &self,
        session_id: Option<&str>,
    ) -> Result<Value, ClientError> {
        let mut req = self.request(Method::GET, "/api/experimental/intelligence/history");
        if let Some(sid) = session_id {
            req = req.query(&[("sessionID", sid)]);
        }
        self.send_json(req).await
    }

    /// Set per-session dual-reasoning mode (`default|single|observe|dual`).
    pub async fn set_session_reasoning_mode(
        &self,
        session_id: &str,
        mode: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/intelligence/session/{session_id}");
        self.send_json(
            self.request(Method::PUT, &path)
                .json(&json!({ "reasoning": (mode != "default").then_some(mode) })),
        )
        .await
    }

    /// Save global S1/S2 intelligence configuration (`PUT /api/experimental/intelligence`).
    pub async fn save_intelligence(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::PUT, "/api/experimental/intelligence")
                .json(&payload),
        )
        .await
    }

    /// Discover evaluator models (`POST /api/experimental/intelligence/models`).
    pub async fn discover_intelligence_models(
        &self,
        payload: Value,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/experimental/intelligence/models")
                .json(&payload),
        )
        .await
    }

    /// Probe S1/S2 evaluator (`POST /api/experimental/intelligence/probe`).
    pub async fn probe_intelligence(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/experimental/intelligence/probe")
                .json(&payload),
        )
        .await
    }

    /// List available WebSearch providers for consent dock (`GET /api/websearch/provider`).
    pub async fn websearch_providers(&self) -> Result<Vec<WebSearchProviderInfo>, ClientError> {
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/websearch/provider"))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    /// Session budget (`GET /api/session/:id/budget`).
    pub async fn session_budget(&self, session_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/budget");
        self.send_json(self.request(Method::GET, &path)).await
    }

    /// Server runtime performance metrics for Home dashboard (`GET /api/performance`).
    pub async fn server_performance(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/performance"))
            .await
    }

    /// Hooks status, trust, revoke & import (`GET/POST/DELETE /api/hook`).
    pub async fn list_hooks(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(self.with_location(self.request(Method::GET, "/api/hook"), directory))
            .await
    }

    pub async fn trust_hook(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.with_location(self.request(Method::POST, "/api/hook/trust"), directory)
                .json(&json!({})),
        )
        .await
    }

    pub async fn revoke_hook(&self, directory: &str) -> Result<(), ClientError> {
        self.send_empty(self.with_location(self.request(Method::DELETE, "/api/hook/trust"), directory))
            .await
    }

    pub async fn import_claude_hooks(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.with_location(self.request(Method::POST, "/api/hook/import/claude"), directory)
                .json(&json!({})),
        )
        .await
    }

    /// Session-scoped automations (`GET/POST/DELETE /api/session/:id/automation`).
    pub async fn list_session_automations(
        &self,
        session_id: &str,
    ) -> Result<Vec<AutomationInfo>, ClientError> {
        let path = format!("/api/session/{session_id}/automation");
        let body: Value = self.send_json(self.request(Method::GET, &path)).await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn control_session_automation(
        &self,
        session_id: &str,
        automation_id: &str,
        enabled: bool,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/automation/{automation_id}/control");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "enabled": enabled })),
        )
        .await
    }

    pub async fn remove_session_automation(
        &self,
        session_id: &str,
        automation_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/automation/{automation_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    /// Creator plugin candidates & control (`GET/POST /api/creator/...`).
    pub async fn creator_plugin_candidates(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(
            self.with_location(
                self.request(Method::GET, "/api/creator/plugin/candidates"),
                directory,
            ),
        )
        .await
    }

    pub async fn creator_component_control(
        &self,
        directory: &str,
        component_id: &str,
        enabled: bool,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/creator/component/{component_id}/control");
        self.send_json_or_empty(
            self.with_location(self.request(Method::POST, &path), directory)
                .json(&json!({ "enabled": enabled })),
        )
        .await
    }

    pub async fn creator_plugin_control(
        &self,
        directory: &str,
        plugin_id: &str,
        enabled: bool,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/creator/plugin/{plugin_id}/control");
        self.send_json_or_empty(
            self.with_location(self.request(Method::POST, &path), directory)
                .json(&json!({ "enabled": enabled })),
        )
        .await
    }

    /// Design approve & reopen (`POST /api/experimental/session/:id/design/:did/approve|reopen`).
    pub async fn design_approve(
        &self,
        session_id: &str,
        design_id: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/design/{design_id}/approve");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn design_reopen(
        &self,
        session_id: &str,
        design_id: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/design/{design_id}/reopen");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    /// Plugins & Model Catalog refresh.
    pub async fn list_plugins(&self, directory: &str) -> Result<Vec<PluginInfo>, ClientError> {
        let body: Value = self
            .send_json(self.with_location(self.request(Method::GET, "/api/plugin"), directory))
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn check_plugins(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::POST, "/api/plugin/check").json(&json!({})))
            .await
    }

    pub async fn update_plugin(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.request(Method::POST, "/api/plugin/update")
                .json(&payload),
        )
        .await
    }

    pub async fn refresh_model_catalog(&self) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/model-catalog/refresh")
                .json(&json!({})),
        )
        .await
    }

    /// 5-flow Provider Auth & Multi-Account Credential Management.
    pub async fn get_integration(&self, integration_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn oauth_connect(
        &self,
        integration_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/oauth");
        self.send_json(self.request(Method::POST, &path).json(&payload))
            .await
    }

    pub async fn oauth_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/oauth/{attempt_id}");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn oauth_complete(
        &self,
        integration_id: &str,
        attempt_id: &str,
        code: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/oauth/{attempt_id}/complete");
        self.send_json_or_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "code": code })),
        )
        .await
    }

    pub async fn oauth_cancel(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/oauth/{attempt_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn command_auth_connect(
        &self,
        integration_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/command");
        self.send_json(self.request(Method::POST, &path).json(&payload))
            .await
    }

    pub async fn command_auth_status(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/command/{attempt_id}");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn check_integration(&self, integration_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/check");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn activate_credential(&self, credential_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/credential/{credential_id}/activate");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn update_credential(
        &self,
        credential_id: &str,
        label: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/credential/{credential_id}");
        self.send_json_or_empty(
            self.request(Method::PATCH, &path)
                .json(&json!({ "label": label })),
        )
        .await
    }

    pub async fn remove_credential(&self, credential_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/credential/{credential_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn remove_provider(
        &self,
        provider_id: &str,
        dry_run: bool,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/experimental/provider/{provider_id}/remove");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "dryRun": dry_run })),
        )
        .await
    }

    pub async fn refresh_provider(&self, provider_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/provider/{provider_id}/refresh");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    /// Remote Access HTTPS Tunnel & Pairing management.
    pub async fn configure_remote_access(
        &self,
        relay: &str,
        accept_exposure: bool,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/remote-access")
                .json(&json!({ "relay": relay, "acceptExposure": accept_exposure })),
        )
        .await
    }

    pub async fn disable_remote_access(&self) -> Result<(), ClientError> {
        self.send_empty(self.request(Method::DELETE, "/api/remote-access"))
            .await
    }

    pub async fn cancel_pairing_code(&self, code: &str) -> Result<(), ClientError> {
        let path = format!("/api/pair/{code}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    /// Usage Reporter, Agent Tools, Config, Projects, Worktrees & Harnesses.
    pub async fn configure_usage_reporter(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::PUT, "/api/usage-reporter")
                .json(&payload),
        )
        .await
    }

    pub async fn retry_usage_delivery(
        &self,
        delivery_id: &str,
        current_destination: bool,
    ) -> Result<Value, ClientError> {
        let delivery_id: String = delivery_id.bytes().map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        }).collect();
        let path = format!("/api/usage-reporter/deliveries/{delivery_id}/retry");
        let dest = if current_destination {
            "current"
        } else {
            "original"
        };
        self.send_json(
            self.request(Method::POST, &path)
                .query(&[("destination", dest)]),
        )
        .await
    }

    pub async fn configure_agent_tool(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/agent-tools/config")
                .json(&payload),
        )
        .await
    }

    pub async fn install_agent_tool(&self, id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/agent-tools/{id}/install");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn probe_agent_tool(&self, id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/agent-tools/{id}/probe");
        self.send_json(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn update_config(
        &self,
        directory: &str,
        patch: Value,
    ) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.with_location(self.request(Method::PATCH, "/api/experimental/config"), directory)
                .json(&patch),
        )
        .await
    }

    pub async fn list_config_shells(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/config/shell"))
            .await
    }

    pub async fn update_project(
        &self,
        project_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/project/{project_id}");
        self.send_json(self.request(Method::PATCH, &path).json(&payload))
            .await
    }

    pub async fn delete_project(&self, project_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/project/{project_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn remove_worktree(&self, directory: &str) -> Result<(), ClientError> {
        let project_id = self
            .resolve_project_id(directory)
            .await
            .ok_or_else(|| ClientError::Status {
                status: 400,
                body: format!("Could not resolve projectID for worktree '{directory}'"),
            })?;
        self.remove_worktree_for_project(&project_id, directory, false)
            .await
    }

    pub async fn remove_worktree_for_project(
        &self,
        project_id: &str,
        directory: &str,
        force: bool,
    ) -> Result<(), ClientError> {
        self.send_empty(
            self.request(Method::DELETE, "/api/worktree")
                .json(&json!({ "projectID": project_id, "directory": directory, "force": force })),
        )
        .await
    }

    pub async fn refresh_worktrees(&self, project_id: &str) -> Result<(), ClientError> {
        self.send_empty(
            self.request(Method::POST, "/api/worktree/refresh")
                .json(&json!({ "projectID": project_id })),
        )
        .await
    }

    pub async fn inspect_worktree(
        &self,
        project_id: &str,
        directory: &str,
        target: &str,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/worktree/inspect")
                .json(&json!({ "projectID": project_id, "directory": directory, "target": target })),
        )
        .await
    }

    pub async fn checkpoint_worktree(
        &self,
        project_id: &str,
        directory: &str,
        message: &str,
    ) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.request(Method::POST, "/api/worktree/checkpoint")
                .json(&json!({ "projectID": project_id, "directory": directory, "message": message })),
        )
        .await
    }

    pub async fn integrate_worktree(
        &self,
        project_id: &str,
        directory: &str,
        target: &str,
        head: &str,
        target_head: &str,
    ) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.request(Method::POST, "/api/worktree/integrate")
                .json(&json!({
                    "projectID": project_id,
                    "directory": directory,
                    "target": target,
                    "head": head,
                    "targetHead": target_head,
                })),
        )
        .await
    }

    pub async fn archive_worktree(
        &self,
        project_id: &str,
        directory: &str,
        head: &str,
    ) -> Result<Value, ClientError> {
        self.send_json_or_empty(
            self.request(Method::POST, "/api/worktree/archive")
                .json(&json!({ "projectID": project_id, "directory": directory,"head":head })),
        )
        .await
    }

    pub async fn open_harness_run(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/harness/runs")
                .json(&payload),
        )
        .await
    }

    pub async fn read_harness_run(&self, run_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/runs/{run_id}");
        self.send_json(self.request(Method::GET, &path)).await
    }

    pub async fn prompt_harness_run(
        &self,
        run_id: &str,
        prompt_id: &str,
        text: &str,
        delivery: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}/prompt");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "id": prompt_id, "text": text, "delivery": delivery })),
        )
        .await
    }

    pub async fn resume_harness_run(&self, run_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/runs/{run_id}/resume");
        self.send_json(self.request(Method::POST, &path)).await
    }

    pub async fn answer_harness_run(&self, run_id: &str, answer: Value) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}/answer");
        self.send_empty(self.request(Method::POST, &path).json(&answer)).await
    }

    pub async fn configure_harness(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/harness/config")
                .json(&payload),
        )
        .await
    }

    pub async fn prepare_todo_integration(
        &self,
        session_id: &str,
        task_id: &str,
        revision: u64,
        target_worktree: &str,
    ) -> Result<Value, ClientError> {
        let project = self.resolve_project_id(target_worktree).await.ok_or_else(|| {
            ClientError::Status { status: 400, body: "Select a project checkout.".into() }
        })?;
        let inspection = self.inspect_worktree(&project, target_worktree, target_worktree).await?;
        let snapshot = inspection.get("data").unwrap_or(&inspection);
        let payload = crate::agents_protocol::prepare(revision, snapshot)
            .filter(|_| snapshot["directory"] == target_worktree)
            .ok_or_else(|| ClientError::Status {
                status: 409, body: "Select a clean target with a known revision.".into()
            })?;
        let path = format!("/api/session/{session_id}/todo/{task_id}/integration");
        self.send_json(self.request(Method::POST, &path).json(&payload)).await
    }

    pub async fn apply_todo_integration(
        &self,
        session_id: &str,
        task_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/todo/{task_id}/integration/apply");
        self.send_json(self.request(Method::POST, &path).json(&payload))
            .await
    }

    pub async fn list_voice_connections(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/voice/connections"))
            .await
    }

    pub async fn list_voice_connections_for(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(
            self.with_location(self.request(Method::GET, "/api/voice/connections"), directory),
        )
        .await
    }

    pub async fn create_voice_connection(
        &self,
        directory: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.with_location(self.request(Method::POST, "/api/voice/connections"), directory)
                .json(&payload),
        )
        .await
    }

    pub async fn discover_voice_models(
        &self,
        directory: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        self.send_json(
            self.with_location(self.request(Method::POST, "/api/voice/models"), directory)
                .json(&payload),
        )
        .await
    }

    pub async fn unshare_session(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/share");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn update_session_budget(
        &self,
        session_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/budget");
        self.send_json_or_empty(self.request(Method::PATCH, &path).json(&payload))
            .await
    }

    pub async fn start_memory_capture_with(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/memory/captures")
                .json(&payload),
        )
        .await
    }

    pub async fn cancel_memory_capture(&self, id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/memory/captures/{id}/run");
        self.send_json_or_empty(self.request(Method::DELETE, &path))
            .await
    }

    pub async fn delete_memory_capture(&self, id: &str) -> Result<(), ClientError> {
        let path = format!("/api/memory/captures/{id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn download_memory_capture(&self, id: &str) -> Result<Vec<u8>, ClientError> {
        let path = format!("/api/memory/captures/{id}/download");
        let resp = self.request(Method::GET, &path).send().await?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() {
            return Err(ClientError::Status {
                status: status.as_u16(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        Ok(bytes.to_vec())
    }

    pub async fn workers_attention(&self) -> Result<(Value, BTreeMap<String, crate::agents_forms::Question>), ClientError> {
        let mut schemas = BTreeMap::new();
        let snapshot: Value = self.send_json(self.request(Method::GET, "/api/workers")).await?;
        let mut rows = Vec::new();
        let mut questions = Vec::new();
        let mut unavailable = false;
        for batch in crate::agents_protocol::pending_batches(&snapshot) {
            let path = format!("/api/workers/batches/{batch}/attention");
            let Ok(inbox) = self.send_json::<Value>(self.request(Method::GET, &path)).await else {
                unavailable = true;
                continue;
            };
            unavailable |= inbox["unavailable"].as_array().is_some_and(|v| !v.is_empty());
            for row in inbox["data"].as_array().into_iter().flatten() {
                let task = row["task"]["id"].as_str().unwrap_or_default();
                let attention = &row["attention"];
                for form in attention["forms"].as_array().into_iter().flatten() {
                    let Some(id) = form["id"].as_str() else { continue };
                    if task.is_empty() || id.is_empty() || form["sessionID"].as_str().is_none()
                        || form["sessionID"] != attention["session"]["id"] {
                        unavailable = true;
                        continue;
                    }
                    let key = json!([batch, task, id, form["sessionID"]]).to_string();
                    if let Some(question) = crate::agents_forms::Question::parse(form) {
                        schemas.insert(key.clone(), question);
                    }
                    questions.push(json!({
                        "batch": batch, "task": task, "id": id, "title": form["title"], "key": key
                    }));
                }
                for request in attention["permissions"].as_array().into_iter().flatten() {
                    let Some(id) = request["id"].as_str() else { continue };
                    if request["sessionID"].as_str().is_none() || request["sessionID"] != attention["session"]["id"] {
                        continue;
                    }
                    let Some(allow) = crate::agents_protocol::worker_answer(batch, task, id, "once") else { continue };
                    let Some(deny) = crate::agents_protocol::worker_answer(batch, task, id, "reject") else { continue };
                    let action = request["action"].as_str().unwrap_or_default();
                    let resources = request["resources"].as_array().into_iter().flatten()
                        .filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
                    if resources.is_empty() || action.is_empty() { continue }
                    rows.push(json!({
                        "id":id, "batch":batch, "allow":allow, "deny":deny,
                        "title":format!("{batch} · {task} · {action} · {resources}")
                    }));
                }
            }
        }
        Ok((json!({"data":rows,"questions":questions,"unavailable":unavailable}), schemas))
    }

    pub async fn workers_answer(&self, batch: &str, payload: Value) -> Result<Value, ClientError> {
        if !crate::computer_use::safe_id(batch) {
            return Err(ClientError::Status { status: 400, body: "Invalid worker batch.".into() });
        }
        let path = format!("/api/workers/batches/{batch}/answer");
        self.send_json_or_empty(
            self.request(Method::POST, &path)
                .json(&payload),
        )
        .await
    }

    pub async fn add_worker(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::POST, "/api/workers").json(&payload))
            .await
    }

    pub async fn submit_worker_batch(&self, payload: Value) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::POST, "/api/workers/batches")
                .json(&payload),
        )
        .await
    }

    pub async fn worker_batch_action(&self, batch:&str, action:&str, payload:Value)->Result<Value,ClientError>{
        if !crate::agents_operations::id_ok(batch)||!matches!(action,"control"|"collect"|"recover"){
            return Err(ClientError::Status{status:400,body:"Invalid worker action.".into()});
        }
        let path=format!("/api/workers/batches/{batch}/{action}");
        self.send_json_or_empty(self.request(Method::POST,&path).json(&payload)).await
    }

    pub async fn install_harness(&self, driver: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/{driver}/install");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn cancel_harness_login(
        &self,
        provider_instance_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/harness/{provider_instance_id}/login");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn reconcile_harness_run(&self, run_id: &str) -> Result<Value, ClientError> {
        let path = format!("/api/harness/runs/{run_id}/reconcile");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    pub async fn cancel_command_auth(
        &self,
        integration_id: &str,
        attempt_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/command/{attempt_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn connect_integration_external(
        &self,
        integration_id: &str,
        payload: Value,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/integration/{integration_id}/connect/external");
        self.send_json_or_empty(self.request(Method::POST, &path).json(&payload))
            .await
    }

    pub async fn save_project_environments_recipes(
        &self,
        directory: &str,
        mut payload: Value,
    ) -> Result<Value, ClientError> {
        payload["directory"] = json!(directory);
        self.send_json_or_empty(
            self.request(Method::PUT, "/api/project-environments/recipes")
                .json(&payload),
        )
        .await
    }

    pub async fn run_project_environment(
        &self,
        directory: &str,
        mut payload: Value,
    ) -> Result<Value, ClientError> {
        payload["directory"] = json!(directory);
        self.send_json_or_empty(
            self.request(Method::POST, "/api/project-environments/run")
                .json(&payload),
        )
        .await
    }

    pub async fn ack_event(&self, client_id: &str, cursor: u64) -> Result<(), ClientError> {
        self.send_empty(
            self.request(Method::POST, "/api/event/ack")
                .json(&json!({ "clientID": client_id, "cursor": cursor })),
        )
        .await
    }

    pub async fn mark_session_viewed(&self, session_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/view");
        self.send_empty(self.request(Method::POST, &path).json(&json!({})))
            .await
    }

    /// Resolves the server temporary directory path via `GET /api/info` (`paths.tmp`),
    /// falling back to `GET /api/system` (`paths.tmp`) and finally the local OS temporary directory.
    pub async fn server_tmp_path(&self, _directory: &str) -> Result<String, ClientError> {
        fn extract_tmp(body: &Value) -> Option<String> {
            let paths = body
                .get("paths")
                .or_else(|| body.get("data").and_then(|d| d.get("paths")));
            let data = body.get("data");
            let candidates = [
                paths.and_then(|p| p.get("tmp")),
                data.and_then(|d| d.get("tmp")),
                body.get("tmp"),
            ];
            for candidate in candidates.into_iter().flatten() {
                if let Some(s) = candidate.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    return Some(s.to_owned());
                }
            }
            None
        }

        if let Ok(body) = self.send_json::<Value>(self.request(Method::GET, "/api/info")).await
            && let Some(path) = extract_tmp(&body)
        {
            return Ok(path);
        }

        if let Ok(body) = self.send_json::<Value>(self.request(Method::GET, "/api/system")).await
            && let Some(path) = extract_tmp(&body)
        {
            return Ok(path);
        }

        Ok(std::env::temp_dir().display().to_string())
    }

    /// Uploads raw binary bytes via `POST /api/experimental/fs/write` and returns the resolved path.
    pub async fn fs_write_upload(
        &self,
        directory: &str,
        path: &str,
        bytes: Vec<u8>,
    ) -> Result<String, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::POST, "/api/experimental/fs/write")
                    .query(&[("location[directory]", directory), ("path", path)])
                    .header("content-type", "application/octet-stream")
                    .body(bytes),
            )
            .await?;
        body.get("data")
            .and_then(|d| d.get("path"))
            .and_then(Value::as_str)
            .or_else(|| body.get("path").and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| ClientError::Status {
                status: 502,
                body: format!("Upload response missing path field: {body}"),
            })
    }

    /// Transcribes a base64-encoded 16 kHz mono PCM16 WAV clip via `POST /api/voice/transcribe`.
    pub async fn voice_transcribe(
        &self,
        directory: &str,
        audio_base64: &str,
    ) -> Result<String, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::POST, "/api/voice/transcribe")
                    .query(&[("location[directory]", directory)])
                    .json(&json!({ "audio": audio_base64 })),
            )
            .await?;
        body.get("data")
            .and_then(|d| d.get("text"))
            .and_then(Value::as_str)
            .or_else(|| body.get("text").and_then(Value::as_str))
            .map(str::to_owned)
            .ok_or_else(|| ClientError::Status {
                status: 502,
                body: format!("Voice transcribe response missing text field: {body}"),
            })
    }

    /// Streams live Server-Sent Events from `GET /api/event` into `sender` until closed or cancelled.
    pub async fn stream_events(
        &self,
        sender: mpsc::UnboundedSender<SseEvent>,
    ) -> Result<(), ClientError> {
        let mut response = self
            .request(Method::GET, "/api/event")
            .header("accept", "text/event-stream")
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            return Err(ClientError::Status { status, body });
        }
        let mut decoder = SseDecoder::default();
        while let Some(chunk) = response.chunk().await? {
            let text = String::from_utf8_lossy(&chunk);
            for event in decoder.feed(&text) {
                if sender.send(event).is_err() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
