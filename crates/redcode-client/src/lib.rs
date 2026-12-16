//! Typed Rust SDK for the Redcode server daemon (`redcode serve`), designed as the
//! data & streaming foundation for a native Rust / GPUI Desktop client.

pub mod client;
#[path = "../../../apps/shared/agents_protocol.rs"]
pub mod agents_protocol;
#[path = "../../../apps/shared/agents_forms.rs"]
pub mod agents_forms;
#[path = "../../../apps/shared/agents_history.rs"]
pub mod agents_history;
#[path = "../../../apps/shared/agents_operations.rs"]
pub mod agents_operations;
#[path = "../../../apps/shared/agents_workspace.rs"]
pub mod agents_workspace;
#[path = "../../../apps/shared/agent_plans.rs"]
pub mod agent_plans;
#[path = "../../../apps/shared/computer_use.rs"]
pub mod computer_use;
#[path = "../../../apps/shared/browser_tabs.rs"]
pub mod browser_tabs;
pub mod models;
pub mod pty;
pub mod service;
pub mod sse;

pub use client::{ClientError, RedcodeClient};
pub use models::*;
pub use pty::{build_pty_ws_url, run_pty_websocket, strip_ansi_escapes};
pub use service::{Endpoint, ServiceRegistration, discover_local_service, read_service_file};
pub use sse::{SseDecoder, SseEvent};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_service_registration_and_builds_basic_auth_header() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("service.json");
        std::fs::write(
            &file,
            r#"{"id":"svc-1","version":"0.92.16","url":"http://127.0.0.1:35555/","pid":4242,"password":"secret"}"#,
        )
        .expect("write service.json");

        let reg = read_service_file(&file).expect("read service.json");
        assert_eq!(reg.pid, 4242);
        let endpoint = Endpoint::from_registration(&reg);
        assert_eq!(endpoint.url, "http://127.0.0.1:35555");
        let wildcard = Endpoint::new("http://0.0.0.0:35555/", None);
        assert_eq!(wildcard.url, "http://127.0.0.1:35555");
        // base64("opencode:secret") == "b3BlbmNvZGU6c2VjcmV0"
        assert_eq!(
            endpoint.authorization_header().as_deref(),
            Some("Basic b3BlbmNvZGU6c2VjcmV0")
        );
    }

    #[test]
    fn deserializes_acp_harnesses_tunnel_workers_checkpoints_and_review_reports() {
        let harness: HarnessSnapshot = serde_json::from_value(json!({
            "providers": [{
                "id": "gemini-acp",
                "driver": "acp",
                "label": "Gemini ACP",
                "executable": "gemini",
                "installed": true,
                "version": "acp-v1"
            }, {
                "id": "antigravity-default",
                "driver": "antigravity",
                "label": "Default",
                "executable": "agy",
                "installed": true,
                "version": "1.5.24",
                "authenticated": true,
                "limits": [{
                    "window": "model",
                    "model": "Gemini · 5-hour",
                    "used": 28.0,
                    "resetsAt": "2026-12-12T15:00:00.000Z"
                }]
            }],
            "runs": []
        }))
        .expect("decode HarnessSnapshot");
        assert_eq!(harness.providers[0].driver, HarnessDriver::Acp);
        assert_eq!(harness.providers[1].driver, HarnessDriver::Antigravity);
        assert_eq!(harness.providers[1].limits.len(), 1);
        assert_eq!(harness.providers[1].limits[0].used, 28.0);

        let workers: WorkerSnapshot = serde_json::from_value(json!({
            "available": true,
            "workers": [
                {
                    "connection": "online",
                    "platform": "linux",
                    "worker": {
                        "id": "rpi-01",
                        "kind": "tunnel",
                        "tokenEnv": "cred_abc",
                        "directories": ["/workspace"],
                        "tags": ["k8s", "arm64"]
                    }
                },
                {
                    "connection": "online",
                    "worker": {
                        "id": "local-1",
                        "kind": "local",
                        "directories": ["/repo"],
                        "tags": []
                    }
                }
            ],
            "batches": []
        }))
        .expect("decode WorkerSnapshot");
        assert!(workers.workers[0].worker.is_tunnel());
        assert_eq!(workers.workers[0].worker.display_address(), "tunnel://rpi-01");
        assert_eq!(workers.workers[1].worker.display_address(), "local");

        let form: FormInfo = serde_json::from_value(json!({
            "id": "frm_1",
            "sessionID": "ses_1",
            "title": "Publish PR Review",
            "metadata": { "kind": "checkpoint", "summary": "Ready to post" },
            "fields": [
                {
                    "key": "decision",
                    "type": "string",
                    "title": "Decision",
                    "required": true,
                    "options": [
                        { "value": "approve", "label": "Approve" },
                        { "value": "reject", "label": "Reject" }
                    ]
                },
                {
                    "key": "publish",
                    "type": "boolean",
                    "title": "Publish immediately",
                    "default": false
                }
            ]
        }))
        .expect("decode FormInfo");
        assert!(form.is_checkpoint());
        assert_eq!(form.fields.len(), 2);
        assert_eq!(form.fields[0].key(), Some("decision"));

        let diff: DataEnvelope<Vec<FileDiffInfo>> = serde_json::from_value(json!({
            "data": [{
                "file": "src/main.rs",
                "patch": "@@ -1,1 +1,2 @@\n fn main() {}\n+// hello",
                "additions": 1,
                "deletions": 0,
                "status": "modified"
            }]
        }))
        .expect("decode FileDiffInfo envelope");
        assert_eq!(diff.data[0].additions, 1);

        let shell: DataEnvelope<ShellInfo> = serde_json::from_value(json!({
            "location": { "directory": "/repo" },
            "data": {
                "id": "sh_1",
                "status": "exited",
                "command": "cargo test",
                "cwd": "/repo",
                "shell": "pwsh",
                "exit": 0
            }
        }))
        .expect("decode ShellInfo envelope");
        assert_eq!(shell.data.exit, Some(0));

        let out: DataEnvelope<ShellOutput> = serde_json::from_value(json!({
            "location": { "directory": "/repo" },
            "data": {
                "output": "test result: ok.\n",
                "cursor": 17,
                "size": 17,
                "truncated": false
            }
        }))
        .expect("decode ShellOutput envelope");
        assert_eq!(out.data.cursor, 17);

        let report: ReviewReport = serde_json::from_value(json!({
            "target": "#42",
            "verdict": "request_changes",
            "risk": "high",
            "summary": "Race condition in lease renewal.",
            "findings": [{
                "severity": "high",
                "file": "packages/server/src/workers.ts",
                "line": 240,
                "title": "Unbounded retry",
                "detail": "Retries without backoff."
            }],
            "testsVerified": true
        }))
        .expect("decode ReviewReport");
        assert_eq!(report.verdict, ReviewVerdict::RequestChanges);
        assert_eq!(report.findings.len(), 1);

        let messages: DataEnvelope<Vec<SessionMessage>> = serde_json::from_value(json!({
            "data": [
                { "id": "msg_1", "type": "user", "text": "Review PR #42" },
                {
                    "id": "msg_2",
                    "type": "assistant",
                    "agent": "review",
                    "content": [
                        { "type": "text", "text": "Checking diff..." },
                        { "type": "tool", "id": "tc_1", "name": "git_diff", "state": { "status": "completed" } }
                    ]
                }
            ]
        }))
        .expect("decode SessionMessage envelope");
        assert_eq!(messages.data.len(), 2);
        match &messages.data[1] {
            SessionMessage::Assistant { content, .. } => {
                assert_eq!(content[1].tool_status(), Some("completed"));
            }
            other => panic!("unexpected message: {other:?}"),
        }

        let perms: DataEnvelope<Vec<PermissionRequest>> = serde_json::from_value(json!({
            "data": [{
                "id": "per_1",
                "sessionID": "ses_1",
                "action": "bash",
                "resources": ["cargo test"],
                "message": "Run tests"
            }]
        }))
        .expect("decode PermissionRequest envelope");
        assert_eq!(perms.data[0].action, "bash");
    }

    #[test]
    fn decodes_chunked_sse_events_across_partial_lines() {
        let mut decoder = SseDecoder::new();
        assert!(decoder.feed(": heartbeat\n\n").is_empty());
        assert!(decoder.feed("id: 10\nevent: message\nda").is_empty());
        let events = decoder.feed("ta: {\"type\":\"todo.updated\"}\ndata: line2\r\n\r\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: Some("message".to_owned()),
                id: Some("10".to_owned()),
                data: "{\"type\":\"todo.updated\"}\nline2".to_owned(),
            }]
        );
    }

    #[test]
    fn deserializes_agents_models_todos_and_session_tokens() {
        let agents: DataEnvelope<Vec<AgentInfo>> = serde_json::from_value(json!({
            "data": [{
                "id": "creator",
                "name": "Creator",
                "description": "Primary coding agent",
                "mode": "primary",
                "hidden": false,
                "model": { "providerID": "openai", "id": "gpt-5.4", "variant": "high" }
            }]
        }))
        .expect("decode AgentInfo");
        assert_eq!(agents.data[0].id, "creator");
        assert_eq!(
            agents.data[0]
                .model
                .as_ref()
                .and_then(|m| m.variant.as_deref()),
            Some("high")
        );

        let models: DataEnvelope<Vec<ModelInfo>> = serde_json::from_value(json!({
            "data": [{
                "id": "gpt-5.4",
                "modelID": "gpt-5.4",
                "providerID": "openai",
                "name": "GPT-5.4",
                "enabled": true,
                "status": "active",
                "variants": [{ "id": "low" }, { "id": "high" }],
                "reasoningVariantIDs": ["low", "medium", "high"],
                "limit": { "context": 200000, "output": 16384 }
            }]
        }))
        .expect("decode ModelInfo");
        assert_eq!(models.data[0].limit.context, 200_000);
        assert_eq!(
            models.data[0].variant_ids(),
            vec!["low".to_owned(), "medium".to_owned(), "high".to_owned()]
        );

        let session: SessionInfo = serde_json::from_value(json!({
            "id": "ses_1",
            "title": "Demo",
            "location": { "directory": "/repo" },
            "cost": 4.54,
            "tokens": { "input": 40000, "output": 2000, "reasoning": 1000, "cache": { "read": 9000, "write": 0 } },
            "model": { "providerID": "openai", "id": "gpt-5.4", "variant": "high" }
        }))
        .expect("decode SessionInfo with tokens");
        assert_eq!(session.tokens.as_ref().map(TokenUsage::total), Some(52_000.0));

        let todos: DataEnvelope<Vec<TodoInfo>> = serde_json::from_value(json!({
            "data": [{
                "id": "t_1",
                "title": "Wire SSE streaming",
                "content": "Full task body",
                "status": "in_progress",
                "priority": "high"
            }]
        }))
        .expect("decode TodoInfo");
        assert_eq!(todos.data[0].display_label(), "Wire SSE streaming");
    }

    #[test]
    fn builds_pty_websocket_url_and_strips_ansi() {
        let ep = Endpoint::new("http://127.0.0.1:35555", None);
        let ws = build_pty_ws_url(&ep, "pty_1", "tok_abc", r"C:\Users\filip\repo");
        assert!(ws.starts_with("ws://127.0.0.1:35555/api/pty/pty_1/connect?"));
        assert!(ws.contains("location%5Bdirectory%5D="));
        assert!(ws.contains("ticket=tok_abc"));
        assert_eq!(strip_ansi_escapes("\x1b[32mOK\x1b[0m\r\nDone"), "OK\nDone");
    }
}
