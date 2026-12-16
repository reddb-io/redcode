//! A batch keeps one idempotency key per instruction and run across partial failures.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const PARALLEL_SENDS: usize = 4;

pub fn eligible(state: &str) -> bool {
    matches!(state, "ready" | "running" | "waiting")
}

#[derive(Default)]
pub struct Batch {
    pub targets: BTreeSet<String>,
    pub sending: bool,
    pub report: String,
    retry: BTreeMap<String, (Arc<str>, String)>,
}

impl Batch {
    pub fn prepare(&mut self, text: &str) -> Vec<(String, String)> {
        if self.sending || text.trim().is_empty() || self.targets.is_empty() {
            return Vec::new();
        }
        self.sending = true;
        self.report.clear();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let instruction: Arc<str> = text.into();
        self.targets
            .iter()
            .map(|run| {
                let id = self
                    .retry
                    .get(run)
                    .filter(|(body, _)| body.as_ref() == text)
                    .map(|(_, id)| id.clone())
                    .unwrap_or_else(|| format!("batch-{}-{stamp}-{run}", std::process::id()));
                self.retry
                    .insert(run.clone(), (instruction.clone(), id.clone()));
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
