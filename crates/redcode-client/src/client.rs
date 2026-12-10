//! Async HTTP + SSE client for communicating with a local or remote Redcode server.

use crate::models::{
    ActiveSessionInfo, AgentInfo, ArtifactInfo, AutomationInfo, CommandInfo, CreatorComponentInfo,
    CreatorPluginInfo, CredentialInfo, DataEnvelope, DesignInfo, FileDiffInfo, ForeignSessionInfo,
    ForeignSourceInfo, FormInfo, FsEntry, GoalState, HarnessSnapshot, InboxItem, McpServerInfo,
    McpToolInfo, MemoryCaptureInfo, ModelInfo, ModelRef, MonitorInfo, PermissionReply,
    PermissionRequest, ProjectInfo, PromptAttachment, PromptDelivery, ProviderInfo,
    PtyConnectToken, PtyInfo, RemoteAccessInfo, SavedPermissionInfo, ServerInfo, SessionInfo,
    SessionMessage, ShellInfo, ShellOutput, SkillInfo, TodoInfo, VcsInfo, WorkerInvitation,
    WorkerSnapshot, WorktreeInfo,
};
use crate::service::Endpoint;
use crate::sse::{SseDecoder, SseEvent};
use reqwest::{Client, Method, RequestBuilder};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tokio::sync::mpsc;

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

/// Typed client for Redcode's HTTP & SSE API (`redcode serve`).
#[derive(Clone)]
pub struct RedcodeClient {
    http: Client,
    endpoint: Endpoint,
}

impl RedcodeClient {
    pub fn new(endpoint: Endpoint) -> Self {
        Self {
            http: Client::new(),
            endpoint,
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.endpoint.url, path);
        let mut req = self.http.request(method, url);
        if let Some(auth) = self.endpoint.authorization_header() {
            req = req.header("authorization", auth);
        }
        req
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
        let envelope: DataEnvelope<Vec<SessionInfo>> = self
            .send_json(self.request(Method::GET, "/api/session?limit=50&order=desc"))
            .await?;
        Ok(envelope.data)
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
            .send_json(
                self.request(Method::GET, "/api/agent")
                    .query(&[("directory", directory)]),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn list_models(&self, directory: &str) -> Result<Vec<ModelInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<ModelInfo>> = self
            .send_json(
                self.request(Method::GET, "/api/model")
                    .query(&[("directory", directory)]),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn default_model(&self, directory: &str) -> Result<Option<ModelInfo>, ClientError> {
        let envelope: DataEnvelope<Option<ModelInfo>> = self
            .send_json(
                self.request(Method::GET, "/api/model/default")
                    .query(&[("directory", directory)]),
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
            let files: Vec<Value> = attachments
                .iter()
                .map(|a| {
                    json!({
                        "url": format!("file://{}", a.path.replace('\\', "/")),
                        "filename": a.name,
                        "mime": a.mime.clone().unwrap_or_else(|| "application/octet-stream".into()),
                    })
                })
                .collect();
            payload.insert("files".to_owned(), Value::Array(files));
        }
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&Value::Object(payload)),
        )
        .await
    }

    // ---------- M2: Commands, Skills, Inbox, Goal ----------

    pub async fn list_commands(&self, directory: &str) -> Result<Vec<CommandInfo>, ClientError> {
        let envelope: DataEnvelope<Vec<CommandInfo>> = self
            .send_json(
                self.request(Method::GET, "/api/command")
                    .query(&[("directory", directory)]),
            )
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
            .send_json(
                self.request(Method::GET, "/api/skill")
                    .query(&[("directory", directory)]),
            )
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

    pub async fn get_goal(&self, session_id: &str) -> Result<GoalState, ClientError> {
        let path = format!("/api/experimental/session/{session_id}/goal");
        let body: Value = self.send_json(self.request(Method::GET, &path)).await?;
        let target = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(target).unwrap_or(GoalState {
            active: false,
            status: None,
            goal: None,
            summary: None,
            iteration: None,
            max_iterations: None,
        }))
    }

    pub async fn start_goal(
        &self,
        session_id: &str,
        goal: &str,
        max_iterations: Option<u32>,
    ) -> Result<(), ClientError> {
        let path = format!("/api/experimental/session/{session_id}/goal");
        let mut payload = serde_json::Map::new();
        payload.insert("goal".to_owned(), json!(goal));
        if let Some(max) = max_iterations {
            payload.insert("maxIterations".to_owned(), json!(max));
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
            .send_json(
                self.request(Method::GET, "/api/pty")
                    .query(&[("directory", directory)]),
            )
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
                self.request(Method::POST, "/api/pty")
                    .query(&[("directory", directory)])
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
                self.request(Method::POST, &path)
                    .query(&[("directory", directory)])
                    .header("x-opencode-ticket", "1"),
            )
            .await?;
        Ok(envelope.data)
    }

    pub async fn remove_pty(&self, directory: &str, pty_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/pty/{pty_id}");
        self.send_empty(
            self.request(Method::DELETE, &path)
                .query(&[("directory", directory)]),
        )
        .await
    }

    pub async fn fs_list(
        &self,
        directory: &str,
        subpath: Option<&str>,
    ) -> Result<Vec<FsEntry>, ClientError> {
        let mut req = self
            .request(Method::GET, "/api/fs/list")
            .query(&[("directory", directory)]);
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
            .send_json(self.request(Method::GET, "/api/fs/find").query(&[
                ("directory", directory),
                ("query", query),
                ("limit", &limit.to_string()),
            ]))
            .await?;
        Ok(envelope.data)
    }

    pub async fn fs_read_text(&self, directory: &str, rel_path: &str) -> Result<String, ClientError> {
        let clean = rel_path.trim_start_matches(['/', '\\']).replace('\\', "/");
        let path = format!("/api/fs/read/{clean}");
        let resp = self
            .request(Method::GET, &path)
            .query(&[("directory", directory)])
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
            .send_json(
                self.request(Method::GET, "/api/vcs")
                    .query(&[("directory", directory)]),
            )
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
                self.request(Method::GET, "/api/creator/component")
                    .query(&[("directory", directory)]),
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
                self.request(Method::GET, "/api/creator/plugin")
                    .query(&[("directory", directory)]),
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
        let body: Value = self
            .send_json(self.request(Method::GET, "/api/experimental/session/import/sessions"))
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
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn create_automation(
        &self,
        session_id: &str,
        name: &str,
        schedule: &str,
        prompt: &str,
    ) -> Result<Value, ClientError> {
        let path = format!("/api/session/{session_id}/automation");
        self.send_json(self.request(Method::POST, &path).json(&json!({
            "name": name,
            "schedule": schedule,
            "prompt": prompt
        })))
        .await
    }

    pub async fn run_automation(
        &self,
        session_id: &str,
        automation_id: &str,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/automation/{automation_id}/run");
        self.send_empty(self.request(Method::POST, &path)).await
    }

    pub async fn list_global_attention(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/attention"))
            .await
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
                self.request(Method::GET, "/api/permission/request")
                    .query(&[("directory", directory)]),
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

    pub async fn interrupt_harness_run(&self, run_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}/interrupt");
        self.send_empty(self.request(Method::POST, &path)).await
    }

    pub async fn close_harness_run(&self, run_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/harness/runs/{run_id}");
        self.send_empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn session_stats(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/experimental/session/stats"))
            .await
    }

    pub async fn list_worktrees(&self, directory: &str) -> Result<Vec<WorktreeInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/worktree")
                    .query(&[("directory", directory)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn create_worktree(
        &self,
        directory: &str,
        name: Option<&str>,
    ) -> Result<Value, ClientError> {
        let payload = match name.filter(|s| !s.trim().is_empty()) {
            Some(n) => json!({ "name": n }),
            None => json!({}),
        };
        self.send_json(
            self.request(Method::POST, "/api/worktree")
                .query(&[("directory", directory)])
                .json(&payload),
        )
        .await
    }

    pub async fn list_project_environments(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/project-environments"))
            .await
    }

    pub async fn list_worker_environments(&self) -> Result<Value, ClientError> {
        self.send_json(self.request(Method::GET, "/api/worker-environments"))
            .await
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
            .send_json(
                self.request(Method::GET, "/api/provider")
                    .query(&[("directory", directory)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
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
        let path = format!("/api/integration/{integration_id}/connect/key");
        self.send_json(
            self.request(Method::POST, &path)
                .json(&json!({ "key": api_key })),
        )
        .await
    }

    pub async fn list_mcp_servers(
        &self,
        directory: &str,
    ) -> Result<Vec<McpServerInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/mcp")
                    .query(&[("directory", directory)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn list_mcp_tools(&self, directory: &str) -> Result<Vec<McpToolInfo>, ClientError> {
        let body: Value = self
            .send_json(
                self.request(Method::GET, "/api/mcp/tool")
                    .query(&[("directory", directory)]),
            )
            .await?;
        let arr = body.get("data").cloned().unwrap_or(body);
        Ok(serde_json::from_value(arr).unwrap_or_default())
    }

    pub async fn mcp_connect(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}/connect");
        self.send_empty(
            self.request(Method::POST, &path)
                .query(&[("directory", directory)]),
        )
        .await
    }

    pub async fn mcp_disconnect(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}/disconnect");
        self.send_empty(
            self.request(Method::POST, &path)
                .query(&[("directory", directory)]),
        )
        .await
    }

    pub async fn mcp_remove(&self, directory: &str, server: &str) -> Result<(), ClientError> {
        let path = format!("/api/experimental/mcp/{server}");
        self.send_empty(
            self.request(Method::DELETE, &path)
                .query(&[("directory", directory)]),
        )
        .await
    }

    pub async fn mcp_restart_all(&self, directory: &str) -> Result<(), ClientError> {
        self.send_empty(
            self.request(Method::POST, "/api/experimental/mcp/restart")
                .query(&[("directory", directory)]),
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
        self.send_json(
            self.request(Method::GET, "/api/lsp")
                .query(&[("directory", directory)]),
        )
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

    pub async fn get_config(&self, directory: &str) -> Result<Value, ClientError> {
        self.send_json(
            self.request(Method::GET, "/api/config")
                .query(&[("directory", directory)]),
        )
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
            .send_json(
                self.request(Method::GET, "/api/shell")
                    .query(&[("directory", directory)]),
            )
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
                self.request(Method::POST, "/api/shell")
                    .query(&[("directory", directory)])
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
            .send_json(
                self.request(Method::GET, &path)
                    .query(&[("directory", directory)]),
            )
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
            .send_json(self.request(Method::GET, &path).query(&[
                ("directory", directory),
                ("cursor", &cursor.to_string()),
                ("limit", &limit.to_string()),
            ]))
            .await?;
        Ok(envelope.data)
    }

    pub async fn kill_shell(&self, directory: &str, shell_id: &str) -> Result<(), ClientError> {
        let path = format!("/api/shell/{shell_id}");
        self.send_empty(
            self.request(Method::DELETE, &path)
                .query(&[("directory", directory)]),
        )
        .await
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
