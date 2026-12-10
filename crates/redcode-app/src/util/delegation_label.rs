//! 1:1 port of `packages/util/src/delegation-label.ts`.

use serde_json::{Map, Value};

/// The executor requested by a launch call. Status and cancellation only carry an opaque task ID.
pub fn delegation_label(tool: &str, input: Option<&Map<String, Value>>) -> Option<String> {
    let input = input?;
    let driver = input.get("driver").and_then(Value::as_str)?;
    if tool == "external_delegate" {
        let action = input.get("action").and_then(Value::as_str);
        if action != Some("delegate") || driver == "redcode" {
            return None;
        }
    } else if !matches!(
        tool,
        "redcode_delegate_task"
            | "mcp__redcode__redcode_delegate_task"
            | "redcode/redcode_delegate_task"
    ) {
        return None;
    }

    let executor = match driver {
        "codex" => "Codex",
        "claude" => "Claude",
        "redcode" => "Redcode",
        _ => return None,
    };

    let task = input
        .get("task")
        .and_then(Value::as_str)
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();

    let preview = if task.chars().count() > 80 {
        let cut: String = task.chars().take(79).collect();
        format!("{}…", cut.trim_end())
    } else {
        task
    };

    if preview.is_empty() {
        Some(executor.to_owned())
    } else {
        Some(format!("{executor} · {preview}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn names_the_requested_executor_and_keeps_a_long_brief_on_one_compact_line() {
        assert_eq!(
            delegation_label(
                "external_delegate",
                Some(&map(json!({ "action": "delegate", "driver": "claude", "task": "Check\n logs" })))
            )
            .as_deref(),
            Some("Claude · Check logs")
        );
        assert_eq!(
            delegation_label(
                "mcp__redcode__redcode_delegate_task",
                Some(&map(json!({ "driver": "codex" })))
            )
            .as_deref(),
            Some("Codex")
        );
        assert_eq!(
            delegation_label(
                "redcode/redcode_delegate_task",
                Some(&map(json!({ "driver": "claude" })))
            )
            .as_deref(),
            Some("Claude")
        );
        let long_task = "x".repeat(81);
        assert_eq!(
            delegation_label(
                "redcode_delegate_task",
                Some(&map(json!({ "driver": "redcode", "task": long_task })))
            ),
            Some(format!("Redcode · {}…", "x".repeat(79)))
        );
    }

    #[test]
    fn does_not_infer_a_launch_from_a_status_call_an_unsupported_route_or_an_unrelated_tool() {
        assert_eq!(
            delegation_label(
                "external_delegate",
                Some(&map(json!({ "action": "status", "driver": "claude" })))
            ),
            None
        );
        assert_eq!(
            delegation_label(
                "external_delegate",
                Some(&map(json!({ "action": "delegate", "driver": "redcode" })))
            ),
            None
        );
        assert_eq!(
            delegation_label(
                "another_delegate_task",
                Some(&map(json!({ "driver": "codex" })))
            ),
            None
        );
    }
}
