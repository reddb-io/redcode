//! Data retained by Home. Do not cache raw responses, paths, prompts, or credentials.
use super::home_metrics;
use serde_json::Value;
use std::collections::VecDeque;

pub const HISTORY: usize = 48;
pub const PERIODS: [(&str, &str); 5] = [
    ("all", "All"),
    ("today", "Today"),
    ("yesterday", "Yesterday"),
    ("last_7d", "7d"),
    ("last_30d", "30d"),
];

pub fn body(value: &Value) -> &Value {
    value.get("data").unwrap_or(value)
}

fn label(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(80)
        .collect()
}

#[derive(Default)]
pub struct Activity {
    pub sessions: Option<u64>,
    pub prompts: Option<u64>,
    pub steps: Option<u64>,
    pub cost: Option<f64>,
    pub daily: Vec<(String, u64)>,
    pub models: Vec<(String, String, u64)>,
}
impl Activity {
    pub fn read(data: &Value) -> Self {
        let v = body(data);
        let daily = v["activity"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .rev()
            .take(30)
            .rev()
            .filter_map(|d| Some((label(&d["date"]), d["steps"].as_u64()?)))
            .collect();
        let mut models: Vec<_> = v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = label(&m["model"]["id"]);
                if id.is_empty() {
                    return None;
                }
                Some((label(&m["model"]["providerID"]), id, m["steps"].as_u64()?))
            })
            .collect();
        models.sort_by_key(|m| std::cmp::Reverse(m.2));
        models.truncate(4);
        Self {
            sessions: v["sessions"].as_u64(),
            prompts: v["prompts"].as_u64(),
            steps: v["steps"].as_u64(),
            cost: v["cost"].as_f64(),
            daily,
            models,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Sample {
    pub cpu: Option<f64>,
    pub used: Option<f64>,
    pub total: Option<f64>,
    pub desktop: Option<f64>,
    pub server: Option<f64>,
    pub executions: Option<u64>,
    pub clients: Option<u64>,
    pub client_kinds: [Option<u64>; 3],
}
impl Sample {
    pub fn read(resources: &Value, system: &Value, desktop: Option<u64>) -> Self {
        let (cpu, used, total) = home_metrics::parse_host_resources(resources);
        let sys = body(system);
        let clients = &sys["clients"];
        Self {
            cpu,
            used,
            total,
            desktop: desktop.map(|n| n as f64),
            server: sys["memory"]
                .as_f64()
                .or_else(|| body(resources)["process"]["residentBytes"].as_f64()),
            executions: sys["activity"]["activeExecutions"].as_u64(),
            clients: clients["total"].as_u64(),
            client_kinds: ["desktop", "web", "tui"].map(|k| clients[k].as_u64()),
        }
    }
    pub fn record(self, history: &mut VecDeque<Self>) {
        if history.len() >= HISTORY {
            history.pop_front();
        }
        history.push_back(self);
    }
}

#[derive(Default)]
pub struct Runtime {
    pub requests: Option<u64>,
    pub errors: Option<u64>,
    pub latency: [Option<f64>; 2],
    pub throughput: Option<f64>,
    pub workers: Option<(usize, usize)>,
    pub runs: Option<usize>,
    pub bound: usize,
    pub desktops: Vec<(String, String, String)>,
}
impl Runtime {
    pub fn read(performance: &Value, workers: &Value, harness: &Value) -> Self {
        let perf = body(performance);
        let mut result = Self {
            requests: perf["requests"].as_u64(),
            errors: perf["errors"].as_u64(),
            latency: ["latencyP50", "latencyP95"].map(|k| perf[k].as_f64()),
            throughput: perf["throughputP50"].as_f64(),
            workers: body(workers)["workers"].as_array().map(|items| {
                (
                    items.iter().filter(|v| v["connection"] == "online").count(),
                    items.len(),
                )
            }),
            ..Self::default()
        };
        if let Some(items) = body(harness)["runs"].as_array() {
            result.runs = Some(items.len());
            for run in items {
                let binding = &run["computerUse"];
                if !matches!(
                    run["state"].as_str(),
                    Some("ready" | "running" | "starting" | "waiting")
                ) || binding["capabilityID"].as_str().is_none_or(str::is_empty)
                    || binding["hostID"].as_str().is_none_or(str::is_empty)
                {
                    continue;
                }
                result.bound += 1;
                if result.desktops.len() < 6 {
                    result.desktops.push((
                        label(&run["driver"]),
                        label(&binding["hostID"]),
                        label(&run["state"]),
                    ));
                }
            }
        }
        result
    }
}
