//! Per-window interaction state. Drafts and retry IDs belong to a single native run.
use reddb_design_system_gpui::gpui::{Entity, component::input::InputState};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Control {
    pub batch: Batch,
    pub filter: usize,
    pub page_size: usize,
    pub poll: u64,
    pub output: BTreeMap<String, reddb_design_system_gpui::gpui::ScrollHandle>,
    pub output_limit: BTreeMap<String, usize>,
    pub selection: BTreeMap<String, std::ops::Range<usize>>,
    pub answers: BTreeMap<(String, String, String), Entity<InputState>>,
    pub declines: BTreeMap<(String, String), Entity<InputState>>,
    pub loading: Option<String>,
    pub stale: bool,
    pub usage_limits: bool,
    pub limit_target: Option<crate::agents_hub::usage_limits::LimitTarget>,
    pub checking_limits: bool,
    pub inspecting: Option<String>,
    pub pending: BTreeSet<String>,
    pub drafts: BTreeMap<String, String>,
    retry: BTreeMap<String, (String, String)>,
    pub workspace: String,
    pub servers: Vec<String>,
    pub selected: BTreeSet<String>,
    pub revision: u64,
}

#[derive(Default)]
pub struct Batch {
    pub targets: BTreeSet<String>,
    pub sending: bool,
    pub report: String,
    retry: BTreeMap<String, (String, String)>,
}

impl Batch {
    pub fn prepare(&mut self, text: &str) -> Vec<(String, String)> {
        if self.sending || text.is_empty() || self.targets.is_empty() {
            return Vec::new();
        }
        self.sending = true;
        self.report.clear();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        self.targets
            .iter()
            .map(|run| {
                let id = self
                    .retry
                    .get(run)
                    .filter(|(body, _)| body == text)
                    .map(|(_, id)| id.clone())
                    .unwrap_or_else(|| format!("batch-{}-{stamp}-{run}", std::process::id()));
                self.retry
                    .insert(run.clone(), (text.to_owned(), id.clone()));
                (run.clone(), id)
            })
            .collect()
    }

    pub fn finish(&mut self, failures: BTreeMap<String, String>) {
        let total = self.targets.len();
        self.sending = false;
        self.targets.retain(|run| failures.contains_key(run));
        self.retry.retain(|run, _| failures.contains_key(run));
        self.report = format!(
            "Accepted by {} of {total} runs.",
            total - self.targets.len()
        );
        for (run, reason) in failures {
            self.report.push_str(&format!("\n{run} · {reason}"));
        }
    }
}

impl Control {
    pub fn begin(&mut self, run: &str, text: &str) -> Option<String> {
        if text.is_empty() || !self.pending.insert(run.to_owned()) {
            return None;
        }
        if let Some((prior, id)) = self.retry.get(run)
            && prior == text
        {
            return Some(id.clone());
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = format!("desktop-{}-{stamp}-{run}", std::process::id());
        self.retry
            .insert(run.to_owned(), (text.to_owned(), id.clone()));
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
        && detail
            .pointer("/run/capabilities/steer")
            .and_then(Value::as_bool)
            == Some(true)
        && detail["requests"].as_array().is_none_or(Vec::is_empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn bulk_delivery_retries_only_failed_runs_with_their_original_prompt_ids() {
        let mut batch = Batch::default();
        batch.targets.extend(["first".into(), "second".into()]);
        let sent = batch.prepare("review");
        assert!(batch.prepare("review").is_empty());
        batch.finish(BTreeMap::from([("second".into(), "Unavailable".into())]));
        assert!(batch.report.contains("second · Unavailable"));
        assert_eq!(batch.prepare("review"), vec![sent[1].clone()]);
        batch.finish(BTreeMap::default());
        assert!(batch.targets.is_empty());
        assert!(batch.prepare("review").is_empty());
    }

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
