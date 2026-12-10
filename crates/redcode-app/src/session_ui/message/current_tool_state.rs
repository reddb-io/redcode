//! 1:1 port of `packages/session-ui/src/message/current-tool-state.ts`.

use crate::schema::session_message::{AssistantContent, AssistantTool, ToolState};
use crate::schema::tool::Content;
use serde_json::{Map, Value};

pub fn current_tool_input(tool: &AssistantTool) -> Map<String, Value> {
    match &tool.state {
        ToolState::Streaming(s) => serde_json::from_str::<Value>(&s.input)
            .ok()
            .and_then(|v| match v {
                Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default(),
        ToolState::Running(s) => s.input.clone(),
        ToolState::Completed(s) => s.input.clone(),
        ToolState::Error(s) => s.input.clone(),
    }
}

pub fn current_tool_metadata(tool: &AssistantTool) -> Map<String, Value> {
    match &tool.state {
        ToolState::Streaming(_) => Map::new(),
        ToolState::Running(s) => s.metadata.clone(),
        ToolState::Completed(s) => s.metadata.clone().unwrap_or_default(),
        ToolState::Error(s) => s.metadata.clone().unwrap_or_default(),
    }
}

pub fn current_tool_output(tool: &AssistantTool) -> Option<String> {
    match &tool.state {
        ToolState::Running(s) => s
            .metadata
            .get("output")
            .and_then(Value::as_str)
            .map(str::to_owned),
        ToolState::Completed(s) => {
            let text = s
                .content
                .iter()
                .filter_map(|item| match item {
                    Content::Text(t) => Some(t.text.as_str()),
                    Content::File(_) => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() { None } else { Some(text) }
        }
        ToolState::Error(s) => {
            let content = s.content.as_ref()?;
            let text = content
                .iter()
                .filter_map(|item| match item {
                    Content::Text(t) => Some(t.text.as_str()),
                    Content::File(_) => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() { None } else { Some(text) }
        }
        ToolState::Streaming(_) => None,
    }
}

pub fn current_tool_error(tool: &AssistantTool) -> Option<&str> {
    match &tool.state {
        ToolState::Error(s) => Some(s.error.message.as_str()),
        _ => None,
    }
}

pub fn shell_result_failed(metadata: &Map<String, Value>) -> bool {
    // Shell completion reports the process outcome in metadata, not the tool status.
    metadata.get("timeout").and_then(Value::as_bool) == Some(true)
        || metadata
            .get("exit")
            .and_then(Value::as_f64)
            .is_some_and(|code| code != 0.0)
}

pub fn execute_tool_failed(metadata: &Map<String, Value>) -> bool {
    // Code Mode can report failed nested calls in a completed tool result.
    if metadata.get("error").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    metadata
        .get("toolCalls")
        .and_then(Value::as_array)
        .is_some_and(|calls| {
            calls.iter().any(|call| {
                call.as_object()
                    .and_then(|obj| obj.get("status"))
                    .and_then(Value::as_str)
                    == Some("error")
            })
        })
}

pub fn current_tool_failed(tool: &AssistantTool) -> bool {
    matches!(tool.state, ToolState::Error(_))
        || (tool.name == "execute" && execute_tool_failed(&current_tool_metadata(tool)))
        || (tool.name == "shell"
            && matches!(tool.state, ToolState::Completed(_))
            && shell_result_failed(&current_tool_metadata(tool)))
}

pub fn current_tool_has_loaded_files(tool: &AssistantTool) -> bool {
    let ToolState::Completed(ref s) = tool.state else {
        return false;
    };
    if tool.name != "read" {
        return false;
    }
    s.metadata
        .as_ref()
        .and_then(|m| m.get("loaded"))
        .and_then(Value::as_array)
        .is_some_and(|loaded| loaded.iter().any(Value::is_string))
}

pub fn read_image_path(input: &Map<String, Value>) -> Option<String> {
    let path = input.get("path").and_then(Value::as_str)?;
    let lower = path.to_ascii_lowercase();
    let is_image = [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif", ".bmp", ".ico",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));
    if !is_image {
        return None;
    }
    Some(path.replace('\\', "/"))
}

/// Plain file reads render as one comma-separated row; images and loaded instructions keep their own rows.
pub fn current_tool_grouped_read(tool: &AssistantTool) -> bool {
    tool.name == "read"
        && !matches!(tool.state, ToolState::Error(_))
        && read_image_path(&current_tool_input(tool)).is_none()
        && !current_tool_has_loaded_files(tool)
}

pub fn current_content_default_open(
    content: &AssistantContent,
    shell_expanded: bool,
    edit_expanded: bool,
) -> Option<bool> {
    let AssistantContent::Tool(tool) = content else {
        return None;
    };
    // Errored tools render the error card, which starts collapsed.
    if matches!(tool.state, ToolState::Error(_)) {
        return Some(false);
    }
    if tool.name == "shell" || tool.name == "execute" {
        return Some(shell_expanded);
    }
    if tool.name == "patch" {
        return Some(edit_expanded);
    }
    if tool.name != "edit" && tool.name != "write" {
        return None;
    }
    if !edit_expanded {
        return Some(false);
    }
    let metadata = current_tool_metadata(tool);
    let Some(files) = metadata.get("files").and_then(Value::as_array) else {
        return Some(true);
    };
    if files.is_empty() {
        return Some(true);
    }
    Some(!files.iter().all(|file| {
        file.as_object()
            .and_then(|obj| obj.get("status"))
            .and_then(Value::as_str)
            == Some("deleted")
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use crate::schema::session_error;
    use crate::schema::session_message::{
        AssistantToolTime, ToolStateCompleted, ToolStateError, ToolStateRunning, ToolStateStreaming,
    };
    use crate::schema::tool::{FileContent, TextContent};
    use serde_json::json;

    fn time() -> AssistantToolTime {
        AssistantToolTime {
            created: DateTimeUtcFromMillis(1),
            ran: None,
            completed: None,
        }
    }

    fn map_of(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn decodes_complete_streaming_input() {
        let tool = AssistantTool {
            id: "tool_streaming".to_owned(),
            name: "edit".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Streaming(ToolStateStreaming {
                input: r#"{"path":"src/session.ts"}"#.to_owned(),
            }),
            time: time(),
        };
        assert_eq!(
            current_tool_input(&tool),
            map_of(json!({ "path": "src/session.ts" }))
        );
        assert_eq!(current_tool_metadata(&tool), Map::new());
    }

    #[test]
    fn uses_empty_input_until_streaming_json_is_complete() {
        let tool = AssistantTool {
            id: "tool_partial".to_owned(),
            name: "edit".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Streaming(ToolStateStreaming {
                input: r#"{"path":"#.to_owned(),
            }),
            time: time(),
        };
        assert_eq!(current_tool_input(&tool), Map::new());
    }

    #[test]
    fn preserves_running_input_and_metadata() {
        let input = map_of(json!({ "command": "bun test src/timeline" }));
        let metadata = map_of(json!({
            "background": true,
            "output": "Running timeline tests..."
        }));
        let tool = AssistantTool {
            id: "tool_running".to_owned(),
            name: "shell".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Running(ToolStateRunning {
                input: input.clone(),
                metadata: metadata.clone(),
            }),
            time: time(),
        };
        assert_eq!(current_tool_input(&tool), input);
        assert_eq!(current_tool_metadata(&tool), metadata);
        assert_eq!(
            current_tool_output(&tool).as_deref(),
            Some("Running timeline tests...")
        );
    }

    #[test]
    fn reads_completed_text_without_converting_file_content() {
        let metadata = map_of(json!({ "loaded": ["src/session.ts"] }));
        let tool = AssistantTool {
            id: "tool_completed".to_owned(),
            name: "read".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: map_of(json!({ "path": "src/session.ts" })),
                content: vec![
                    Content::Text(TextContent {
                        text: "first".to_owned(),
                    }),
                    Content::File(FileContent {
                        mime: "text/plain".to_owned(),
                        uri: "file:///src/session.ts".to_owned(),
                        name: Some("session.ts".to_owned()),
                    }),
                    Content::Text(TextContent {
                        text: "second".to_owned(),
                    }),
                ],
                metadata: Some(metadata.clone()),
            }),
            time: time(),
        };
        assert_eq!(current_tool_output(&tool).as_deref(), Some("first\nsecond"));
        assert_eq!(current_tool_metadata(&tool), metadata);
    }

    #[test]
    fn keeps_structured_errors_at_current_boundary() {
        let tool = AssistantTool {
            id: "tool_error".to_owned(),
            name: "shell".to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Error(ToolStateError {
                input: map_of(json!({ "command": "bun test" })),
                error: session_error::Error {
                    r#type: "ToolExecutionError".to_owned(),
                    message: "Command failed".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
                content: None,
                metadata: None,
            }),
            time: time(),
        };
        assert_eq!(current_tool_error(&tool), Some("Command failed"));
        assert_eq!(current_tool_output(&tool), None);
    }

    fn completed_tool(name: &str, files: Vec<Value>) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: format!("tool_{name}"),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Completed(ToolStateCompleted {
                input: Map::new(),
                content: vec![Content::Text(TextContent {
                    text: "done".to_owned(),
                })],
                metadata: Some(map_of(json!({ "files": files }))),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(1),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(2)),
            },
        }))
    }

    fn errored_tool(name: &str) -> AssistantContent {
        AssistantContent::Tool(Box::new(AssistantTool {
            id: format!("tool_{name}"),
            name: name.to_owned(),
            executed: None,
            provider_state: None,
            provider_result_state: None,
            state: ToolState::Error(ToolStateError {
                input: Map::new(),
                error: session_error::Error {
                    r#type: "ToolError".to_owned(),
                    message: "Tool execution interrupted".to_owned(),
                    status: None,
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
                content: None,
                metadata: Some(Map::new()),
            }),
            time: AssistantToolTime {
                created: DateTimeUtcFromMillis(1),
                ran: None,
                completed: Some(DateTimeUtcFromMillis(2)),
            },
        }))
    }

    #[test]
    fn uses_shell_disclosure_preference() {
        assert_eq!(
            current_content_default_open(&completed_tool("shell", vec![]), true, false),
            Some(true)
        );
        assert_eq!(
            current_content_default_open(&completed_tool("execute", vec![]), false, true),
            Some(false)
        );
    }

    #[test]
    fn uses_file_change_disclosure_preference() {
        assert_eq!(
            current_content_default_open(&completed_tool("edit", vec![]), false, true),
            Some(true)
        );
        assert_eq!(
            current_content_default_open(&completed_tool("write", vec![]), false, false),
            Some(false)
        );
        assert_eq!(
            current_content_default_open(&completed_tool("patch", vec![]), false, false),
            Some(false)
        );
        assert_eq!(
            current_content_default_open(&completed_tool("patch", vec![]), false, true),
            Some(true)
        );
    }

    #[test]
    fn collapses_errored_tools_regardless_of_disclosure_preferences() {
        assert_eq!(
            current_content_default_open(&errored_tool("shell"), true, true),
            Some(false)
        );
        assert_eq!(
            current_content_default_open(&errored_tool("execute"), true, true),
            Some(false)
        );
        assert_eq!(
            current_content_default_open(&errored_tool("edit"), true, true),
            Some(false)
        );
        assert_eq!(
            current_content_default_open(&errored_tool("patch"), false, false),
            Some(false)
        );
    }

    #[test]
    fn opens_deletion_only_patches() {
        assert_eq!(
            current_content_default_open(
                &completed_tool(
                    "patch",
                    vec![
                        json!({ "file": "src/one.ts", "patch": "", "additions": 0, "deletions": 1, "status": "deleted" }),
                        json!({ "file": "src/two.ts", "patch": "", "additions": 0, "deletions": 1, "status": "deleted" }),
                    ]
                ),
                false,
                true
            ),
            Some(true)
        );
    }
}
