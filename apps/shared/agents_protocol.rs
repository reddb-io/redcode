//! Actions shared by the two native desktops. Keep the target bound to the
//! reviewed snapshot, including across refreshes of the same session.
use serde_json::{Value, json};

/// Connection guidance for built-in harnesses in both native desktops.
pub fn official_provider_hint(driver: &str) -> Option<&'static str> {
    match driver {
        "codex" => Some("Codex app-server · Sign in through Codex or Sign in with ChatGPT"),
        "claude" => Some("Claude Agent SDK · Use an API key or a supported cloud provider"),
        "antigravity" => Some("Antigravity ACP · Sign in through the official agy CLI"),
        _ => None,
    }
}

fn name(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

pub const CLI_FIELDS: [&str; 5] = [
    "Instance ID",
    "Display name",
    "Executable",
    "Home directory (optional)",
    "Arguments (JSON array, optional)",
];

pub fn cli_config(driver: &str, values: &[&str]) -> Result<Value, &'static str> {
    let [id, label, executable, home, args] = values else {return Err("Incomplete provider settings.")};
    let id = id.trim();
    if !matches!(driver, "codex" | "antigravity" | "acp" | "claude")
        || !name(id)
        || matches!(id, "codex" | "antigravity" | "acp" | "claude")
        || id.starts_with("codex-chatgpt-")
    {
        return Err("Use a unique instance ID with letters, digits, hyphens or underscores.");
    }
    if executable.trim().is_empty() || label.trim().is_empty() {
        return Err("Enter a display name and an executable on the server.");
    }
    let arguments = if args.trim().is_empty() {
        vec![]
    } else {
        serde_json::from_str::<Vec<String>>(args.trim())
            .map_err(|_| "Arguments must be a JSON array of strings.")?
    };
    let mut body = json!({"driver":driver, "id":id, "label":label.trim(), "executable":executable.trim(), "arguments":arguments});
    if !home.trim().is_empty() {
        body["home"] = json!(home.trim());
    }
    Ok(body)
}

pub fn cli_run(driver: &str, id: &str, directory: &str, model: &str) -> Value {
    let mut body = json!({"driver":driver, "providerInstanceID":id, "directory":directory, "permissionMode":"default"});
    if !model.trim().is_empty() {
        body["model"] = json!(model.trim());
    }
    body
}

pub fn cli_status(value: &Value) -> &'static str {
    match (
        value["installed"].as_bool(),
        value["authenticated"].as_bool(),
    ) {
        (Some(false), _) => "Not installed",
        (Some(true), Some(true)) => "Authenticated",
        (Some(true), Some(false)) => "Sign-in required",
        (Some(true), None) => "Installed · authentication unknown",
        _ => "Not checked",
    }
}

pub fn pending_batches(snapshot: &Value) -> impl Iterator<Item = &str> {
    snapshot["batches"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|batch| {
            let id = batch["id"].as_str()?;
            let pending = batch["report"]["tasks"].as_array()?.iter().any(|task| {
                !matches!(
                    task["state"].as_str(),
                    Some("succeeded" | "failed" | "interrupted")
                )
            });
            (pending && name(id)).then_some(id)
        })
}

pub fn worker_answer(batch: &str, task: &str, request: &str, decision: &str) -> Option<Value> {
    if !name(batch) || !name(task) || request.is_empty() || !matches!(decision, "once" | "reject") {
        return None;
    }
    Some(json!({"kind":"permission","task":task,"requestID":request,"decision":decision}))
}

pub fn prepare(revision: u64, inspection: &Value) -> Option<Value> {
    let target = inspection["directory"].as_str()?;
    let head = inspection["head"].as_str()?;
    if revision == 0
        || target.is_empty()
        || head.is_empty()
        || inspection["target"] != target
        || inspection["dirty"] != false
        || inspection["targetDirty"] != false
    {
        return None;
    }
    Some(json!({"revision":revision,"target":target,"targetHead":head}))
}

pub fn apply(task: &Value, request: &str) -> Option<Value> {
    let binding = &task["integration"];
    let head = binding["head"].as_str()?;
    let revision = task["revision"].as_u64()?;
    if head.is_empty() || revision == 0 || request.is_empty() {
        return None;
    }
    let previous = &task["integrationApplication"];
    if previous["head"] == head
        && previous["target"] == binding["target"]
        && previous["targetHead"] == binding["targetHead"]
    {
        if previous["state"] != "pending" {
            return None;
        }
        return Some(json!({"requestID":previous["requestID"].as_str()?,
            "revision":previous["taskRevision"].as_u64()?,"candidateHead":head}));
    }
    Some(json!({"requestID":request,"revision":revision,"candidateHead":head}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_keeps_the_selected_instance_and_literal_arguments() {
        let body = cli_config(
            "acp",
            &[
                "local-agent",
                "Work",
                r"C:\Program Files\Agent.exe",
                "",
                r#"["--name","my agent"]"#,
            ],
        )
        .unwrap();
        assert_eq!(body["arguments"][1], "my agent");
        assert!(body.get("home").is_none());
        assert!(cli_config("acp", &["acp", "Work", "agent", "", "[]"]).is_err());
        assert!(cli_config("acp", &["test", "Work", "agent", "", "--flag"]).is_err());
        let run = cli_run("acp", body["id"].as_str().unwrap(), "/repo", "");
        assert_eq!(run["providerInstanceID"], "local-agent");
        assert_eq!(run["permissionMode"], "default");
        assert!(run.get("model").is_none());
        assert_eq!(cli_status(&json!({"installed":false})), "Not installed");
    }

    #[test]
    fn both_desktops_explain_official_provider_access() {
        assert!(official_provider_hint("codex").unwrap().contains("app-server"));
        assert!(official_provider_hint("claude").unwrap().contains("API key"));
        assert!(official_provider_hint("antigravity").unwrap().contains("ACP"));
        assert_eq!(official_provider_hint("acp"), None);
    }

    #[test]
    fn batch_targets_and_permissions_stay_scoped() {
        let snapshot = json!({"batches":[
            {"id":"ended","report":{"tasks":[{"state":"failed"},{"state":"interrupted"},{"state":"succeeded"}]}},
            {"id":"../other","report":{"tasks":[{"state":"running"}]}},
            {"id":"live","report":{"tasks":[{"state":"running"}]}}
        ]});
        assert_eq!(pending_batches(&snapshot).collect::<Vec<_>>(), ["live"]);
        assert_eq!(
            worker_answer("live", "a", "per_x", "once").unwrap(),
            json!({"kind":"permission","task":"a","requestID":"per_x","decision":"once"})
        );
        assert!(worker_answer("live", "", "per_x", "once").is_none());
        assert!(worker_answer("live", "a", "per_x", "approve").is_none());
    }

    #[test]
    fn preparation_requires_a_clean_target_at_the_inspected_head() {
        let mut snapshot = json!({"directory":"/tmp/project","target":"/tmp/project","head":"abc","dirty":false,"targetDirty":false});
        assert_eq!(
            prepare(4, &snapshot),
            Some(json!({"revision":4,"target":"/tmp/project","targetHead":"abc"}))
        );
        snapshot["dirty"] = json!(true);
        assert!(prepare(4, &snapshot).is_none());
    }

    #[test]
    fn integration_reuses_pending_request_and_never_reapplies() {
        let mut task =
            json!({"revision":7,"integration":{"head":"abc","target":"/tmp/a","targetHead":"def"}});
        assert_eq!(
            apply(&task, "a"),
            Some(json!({"requestID":"a","revision":7,"candidateHead":"abc"}))
        );
        task["integrationApplication"] = json!({"requestID":"a","state":"pending","taskRevision":6,"head":"abc","target":"/tmp/a","targetHead":"def"});
        assert_eq!(
            apply(&task, "b"),
            Some(json!({"requestID":"a","revision":6,"candidateHead":"abc"}))
        );
        task["integrationApplication"]["state"] = json!("applied");
        assert!(apply(&task, "b").is_none());
    }
}
