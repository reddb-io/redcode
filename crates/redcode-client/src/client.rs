//! Async HTTP + SSE client for communicating with a local or remote Redcode server.

use crate::models::{
    ActiveSessionInfo, AgentInfo, DataEnvelope, FileDiffInfo, FormInfo, HarnessSnapshot, ModelInfo,
    ModelRef, PermissionReply, PermissionRequest, ServerInfo, SessionInfo, SessionMessage,
    ShellInfo, ShellOutput, TodoInfo, WorkerInvitation, WorkerSnapshot,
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
        let path = format!("/api/session/{session_id}/prompt");
        self.send_empty(
            self.request(Method::POST, &path)
                .json(&json!({ "text": text })),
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
