//! Per-window interaction state. Drafts and retry IDs belong to a single native run.
use std::collections::{BTreeMap, BTreeSet};
use serde_json::Value;

#[derive(Default)]
pub struct Control {
    pub inspecting: Option<String>,
    pub pending: BTreeSet<String>,
    pub drafts: BTreeMap<String, String>,
    retry: BTreeMap<String, (String, String)>,
    pub workspace: String,
    pub servers: Vec<String>,
    pub selected: BTreeSet<String>,
    pub revision: u64,
}

impl Control {
    pub fn begin(&mut self, run: &str, text: &str) -> Option<String> {
        if text.is_empty() || !self.pending.insert(run.to_owned()) {
            return None;
        }
        if let Some((prior, id)) = self.retry.get(run) && prior == text {
            return Some(id.clone());
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let id = format!("desktop-{}-{stamp}-{run}", std::process::id());
        self.retry.insert(run.to_owned(), (text.to_owned(), id.clone()));
        Some(id)
    }

    pub fn finish(&mut self, run: &str, success: bool) {
        self.pending.remove(run);
        if success {
            self.retry.remove(run);
        }
    }
}

pub fn can_steer(detail: &Value) -> bool {
    detail.pointer("/run/state").and_then(Value::as_str) == Some("running")
        && detail.pointer("/run/capabilities/steer").and_then(Value::as_bool) == Some(true)
        && detail["requests"].as_array().is_none_or(Vec::is_empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn retries_are_isolated_and_repeat_clicks_are_ignored() {
        let mut state = Control::default();
        let id = state.begin("a", "next").unwrap();
        assert!(state.begin("a", "next").is_none());
        assert_ne!(state.begin("b", "next").unwrap(), id);
        state.finish("a", false);
        assert_eq!(state.begin("a", "next").unwrap(), id);
        state.finish("a", true);
        assert_ne!(state.begin("a", "next").unwrap(), id);
    }

    #[test]
    fn steer_requires_a_running_capable_agent_with_no_requests() {
        let mut v = json!({"run":{"state":"running","capabilities":{"steer":false}}});
        assert!(!can_steer(&v));
        v["run"]["capabilities"]["steer"] = json!(true);
        assert!(can_steer(&v));
        v["requests"] = json!([{"kind":"question"}]);
        assert!(!can_steer(&v));
    }
}
