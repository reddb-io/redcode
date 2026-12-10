//! Async HTTP client for communicating with a local or remote Redcode server.

use crate::models::{
    HarnessSnapshot, ServerInfo, SessionInfo, WorkerInvitation, WorkerSnapshot,
};
use crate::service::Endpoint;
use reqwest::{Client, Method, RequestBuilder};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;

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

/// Typed client for Redcode's HTTP API (`redcode serve`).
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

    pub async fn server_info(&self) -> Result<ServerInfo, ClientError> {
        self.send_json(self.request(Method::GET, "/api/info")).await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, ClientError> {
        self.send_json(self.request(Method::GET, "/api/session")).await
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
        self.send_json(
            self.request(Method::POST, "/api/session")
                .json(&Value::Object(payload)),
        )
        .await
    }

    pub async fn send_prompt(&self, session_id: &str, text: &str) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/prompt");
        let response = self
            .request(Method::POST, &path)
            .json(&json!({ "text": text }))
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            return Err(ClientError::Status { status, body });
        }
        Ok(())
    }

    pub async fn reply_form(
        &self,
        session_id: &str,
        form_id: &str,
        answer: &BTreeMap<String, Value>,
    ) -> Result<(), ClientError> {
        let path = format!("/api/session/{session_id}/form/{form_id}/reply");
        let response = self
            .request(Method::POST, &path)
            .json(&json!({ "answer": answer }))
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            return Err(ClientError::Status { status, body });
        }
        Ok(())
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
}
