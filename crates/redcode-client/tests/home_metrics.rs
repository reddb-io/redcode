//! Shared data rules and the bounded Rune presentation model. No network or provider.
#[path = "../../../apps/shared/home_metrics.rs"]
mod home_metrics;
#[path = "../../../apps/desktop-rune/insights.rs"]
mod insights;
use insights::{Activity, Runtime, Sample};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[test]
fn client_summary_accounts_for_other_surfaces_without_guessing_missing_counts() {
    use home_metrics::client_summary;
    assert_eq!(
        client_summary(Some(3), [Some(1), Some(0), Some(0)]),
        "1 desktop · 0 web · 0 TUI · 2 other"
    );
    assert_eq!(
        client_summary(None, [None, Some(0), None]),
        "— desktop · 0 web · — TUI"
    );
    assert_eq!(
        client_summary(Some(2), [Some(1), Some(1), Some(0)]),
        "1 desktop · 1 web · 0 TUI"
    );
}

#[test]
fn periods_and_empty_data_are_unambiguous() {
    let now = 40 * 86_400_000 + 300;
    let bounds = |i: usize| home_metrics::bounds(insights::PERIODS[i].0, now);
    assert_eq!(bounds(0), (None, None));
    assert_eq!(bounds(1), (Some(now - 300), Some(now)));
    assert_eq!(bounds(2), (Some(now - 300 - 86_400_000), Some(now - 300)));
    assert_eq!(bounds(3), (Some(now - 7 * 86_400_000), Some(now)));
    assert_eq!(bounds(4), (Some(now - 30 * 86_400_000), Some(now)));
    let sample = Sample::read(&Value::Null, &Value::Null, Some(70));
    assert_eq!(sample.cpu, None);
    assert_eq!(sample.server, None);
    assert_eq!(sample.desktop, Some(70.0));
    assert_eq!(Activity::read(&Value::Null).sessions, None);
    assert_eq!(
        Runtime::read(&Value::Null, &Value::Null, &Value::Null).runs,
        None
    );
}

#[test]
fn activity_and_monitor_use_service_units_and_limit_history() {
    let stats = Activity::read(
        &json!({"data":{"sessions":3,"steps":2,"prompts":1,"cost":0.0,
            "activity":[{"date":"2026-12-12","steps":2}],"models":[
            {"model":{"id":"z","providerID":"test"},"steps":0},
            {"model":{"id":"a","providerID":"two"},"steps":2}
        ]}}),
    );
    assert_eq!(
        (stats.sessions, stats.steps, stats.prompts, stats.cost),
        (Some(3), Some(2), Some(1), Some(0.0))
    );
    assert_eq!(stats.daily[0].1, 2);
    assert_eq!(stats.models[0], ("two".to_string(), "a".to_string(), 2));
    let mut history = VecDeque::new();
    for n in 0..70 {
        Sample::read(&json!({"data":{"cpu":{"utilization":0.25},"memory":{"totalBytes":400,"freeBytes":100}}}),
        &json!({"memory":90,"clients":{"total":1,"desktop":1},"activity":{"activeExecutions":2}}),Some(n)).record(&mut history);
    }
    assert_eq!(history.len(), 48);
    let v = history[0];
    assert_eq!(
        (v.cpu, v.used, v.total),
        (Some(25.0), Some(300.0), Some(400.0))
    );
    assert_eq!((v.desktop, v.server), (Some(22.0), Some(90.0)));
    assert_eq!(
        (v.clients, v.client_kinds, v.executions),
        (Some(1), [Some(1), None, None], Some(2))
    );
}

#[test]
fn computer_use_counts_only_bound_live_runs() {
    let bound = json!({"hostID":"test-machine","capabilityID":"agent-tool:computer-use"});
    let rt = Runtime::read(
        &json!({"requests":10,"errors":1,"latencyP50":14,"throughputP50":11}),
        &json!({"workers":[{"connection":"online"},{"connection":"offline"}]}),
        &json!({"runs":[
          {"driver":"codex","state":"running","computerUse":bound},
          {"driver":"claude","state":"closed","computerUse":bound},
          {"driver":"acp","state":"ready","computerUse":{"hostID":"invalid"}},
          {"driver":"antigravity","state":"waiting"}
        ]}),
    );
    assert_eq!(
        (rt.requests, rt.errors, rt.latency, rt.throughput),
        (Some(10), Some(1), [Some(14.), None], Some(11.))
    );
    assert_eq!(rt.workers, Some((1, 2)));
    assert_eq!((rt.runs, rt.bound), (Some(4), 1));
    assert_eq!(
        rt.desktops,
        vec![(
            "codex".to_string(),
            "test-machine".to_string(),
            "running".to_string()
        )]
    );
}
