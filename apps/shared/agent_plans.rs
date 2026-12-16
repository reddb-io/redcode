//! Shared planner form and revision-bound operations for Rune and GPUI.
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const FIELDS: [&str; 5] = [
    "Goal and constraints",
    "Worker IDs, separated by commas",
    "Coordinator checkout directory",
    "Check · git, bun test, cargo test or npm test",
    "Planner · default, provider/model or rules",
];
pub const GUIDE: &str = "Preview before dispatch. The planner uses the goal, tracked paths, worker tags and reports. Choose rules for offline planning.";
pub fn draft(values: &[&str], available: &[&str]) -> Result<Value, &'static str> {
    let [goal, targets, directory, check, planner] = values else {
        return Err("Fill in the planner fields.");
    };
    let workers = targets.split(',').map(str::trim).collect::<Vec<_>>();
    if !(2..=8).contains(&workers.len())
        || workers.iter().collect::<BTreeSet<_>>().len() != workers.len()
        || workers.iter().any(|id| !available.contains(id))
    {
        return Err("Enter 2–8 distinct registered worker IDs.");
    }
    if goal.trim().is_empty() || goal.encode_utf16().count() > 16000 || directory.trim().is_empty()
    {
        return Err("Enter the goal and the coordinator checkout directory.");
    }
    if !matches!(check.trim(), "git" | "bun test" | "cargo test" | "npm test") {
        return Err("Use git, bun test, cargo test or npm test.");
    }
    let model = planner.trim();
    if model.len() > 200
        || model.chars().any(char::is_whitespace)
        || (!matches!(model, "default" | "rules")
            && !model
                .split_once('/')
                .is_some_and(|(p, m)| !p.is_empty() && !m.is_empty()))
    {
        return Err("Enter default, rules or a connected provider/model.");
    }
    Ok(
        json!({"prompt":goal.trim(),"workers":workers,"directory":directory.trim(),"check":check.trim(),"planner":model}),
    )
}
pub fn strategy(p: &Value) -> Vec<String> {
    let name = p["planner"].as_str().unwrap_or("rules");
    let mut rows = vec![format!("Planner · {name}")];
    rows.extend(
        p["decisions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    rows
}
pub fn caption(p: &Value) -> String {
    let value = |k: &str| p[k].as_str().unwrap_or("—");
    format!(
        "{} · {} · {} · {}",
        value("branch"),
        value("base").chars().take(10).collect::<String>(),
        value("check"),
        value("directory")
    )
}

pub fn steps(p: &Value) -> Vec<(String, String, String)> {
    p["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let s = |k: &str| t[k].as_str().unwrap_or_default();
            let deps = t["dependsOn"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            let after = if deps.is_empty() {
                String::new()
            } else {
                format!(" · after {deps}")
            };
            let mut body = s("instruction").to_owned();
            if !s("specialty").is_empty() {
                body = format!("{} · {body}", s("specialty"));
            }
            for k in ["detail", "result"] {
                if !s(k).is_empty() {
                    body.push_str(" · ");
                    body.push_str(s(k));
                }
            }
            (
                format!("Wave {} · {} · {}{after}", t["wave"], s("id"), s("worker")),
                body,
                s("state").into(),
            )
        })
        .collect()
}

pub fn actions(p: &Value) -> Vec<(&'static str, Value)> {
    let Some(head) = p
        .get("head")
        .or_else(|| p.get("base"))
        .and_then(Value::as_str)
    else {
        return vec![];
    };
    let Some(revision) = p["revision"].as_u64() else {
        return vec![];
    };
    let ops = match p["state"].as_str() {
        Some("draft") => vec![("Run plan", "run"), ("Cancel draft", "cancel")],
        Some("review") if p["changes"].is_string() && p["verification"].is_string() => {
            vec![("Apply reviewed commit", "apply")]
        }
        Some("conflict") if p["changes"].is_string() => vec![
            ("Prefer earlier edits", "ours"),
            ("Prefer incoming edits", "theirs"),
        ],
        Some("failed") if p["verification"].is_string() => {
            let mut ops = vec![("Retry checks", "verify")];
            if p["planner"].as_str().is_some_and(|v| v != "rules")
                && p["repair"] != true
                && p["head"].is_string()
                && p["tasks"].as_array().is_some_and(|t| t.len() < 24)
            {
                ops.push(("Plan a correction", "repair"));
            }
            ops
        }
        Some("verifying") => vec![("Resume checks", "verify")],
        _ => vec![],
    };
    ops.into_iter()
        .map(|(label, action)| {
            (
                label,
                json!({"revision":revision,"action":action,"head":head}),
            )
        })
        .collect()
}
pub fn confirmation(p: &Value) -> String {
    let head = p
        .get("head")
        .unwrap_or(&p["base"])
        .as_str()
        .unwrap_or_default();
    format!(
        "{} · {} · {} · {}",
        p["directory"].as_str().unwrap_or_default(),
        p["branch"].as_str().unwrap_or_default(),
        head,
        p["check"].as_str().unwrap_or_default()
    )
}
/// Keep one copy of the patch and render a bounded window even for generated files.
#[derive(Default)]
pub struct Pages(Vec<usize>);
impl Pages {
    pub fn number(&self) -> usize {
        self.0.len() + 1
    }
    pub fn view<'a>(&self, patch: &'a str) -> (&'a str, Option<usize>) {
        let start = self.0.last().copied().unwrap_or(0);
        let rest = patch.get(start..).unwrap_or_default();
        let mut lines = 0;
        for (offset, ch) in rest.char_indices() {
            if lines >= 40 || offset >= 8192 {
                return (&rest[..offset], Some(start + offset));
            }
            if ch == '\n' {
                lines += 1;
            }
        }
        (rest, None)
    }
    pub fn turn(&mut self, offset: Option<usize>) {
        if let Some(offset) = offset {
            if offset > self.0.last().copied().unwrap_or_default() {
                self.0.push(offset);
            }
        } else {
            self.0.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_pages_preserve_long_unicode_lines_and_line_endings() {
        let patch = format!("{}{}", "é🙂".repeat(4000), "+line\r\n".repeat(98));
        let mut pages = Pages::default();
        let first = pages.view(&patch).0;
        let mut collected = String::new();
        loop {
            let (part, next) = pages.view(&patch);
            assert!(part.len() < 8200);
            collected.push_str(part);
            if next.is_none() {
                break;
            }
            pages.turn(next);
        }
        assert_eq!(collected, patch);
        while pages.number() > 1 {
            pages.turn(None)
        }
        assert_eq!(pages.view(&patch).0, first);
    }
    #[test]
    fn draft_binds_workers_and_review_binds_commit() {
        let ids = ["linux", "arm"];
        assert!(draft(&["goal", "linux,linux", "/repo", "git", "default"], &ids).is_err());
        assert!(draft(&["goal", "linux,arm", "/repo", "build", "rules"], &ids).is_err());
        assert_eq!(
            draft(
                &["goal", "linux, arm", "/repo", "bun test", "provider/model"],
                &ids
            )
            .unwrap()["workers"],
            json!(ids)
        );
        let mut p = json!({"state":"review","base":"abc","head":"def","revision":5,"verification":"Passed"});
        assert!(actions(&p).is_empty());
        p["changes"] = json!("patch");
        assert_eq!(
            actions(&p)[0].1,
            json!({"action":"apply","revision":5,"head":"def"})
        );
        p["state"] = json!("applied");
        assert!(actions(&p).is_empty());
    }
}
