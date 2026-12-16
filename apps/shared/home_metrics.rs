//! Shared Home reporting rules for the two native desktops.
pub fn client_summary(total: Option<u64>, clients: [Option<u64>; 3]) -> String {
    let [desktop, web, tui] = clients;
    let value = |n: Option<u64>| n.map(|i| i.to_string()).unwrap_or_else(|| "—".into());
    let mut text = format!(
        "{} desktop · {} web · {} TUI",
        value(desktop),
        value(web),
        value(tui)
    );
    // The total also includes CLI, API, automation, worker and unknown clients.
    if let (Some(total), [Some(d), Some(w), Some(t)]) = (total, clients) {
        let others = total.saturating_sub(d).saturating_sub(w).saturating_sub(t);
        if others != 0 {
            text.push_str(&format!(" · {others} other"));
        }
    }
    text
}

pub fn bounds(period: &str, now_ms: i64) -> (Option<i64>, Option<i64>) {
    const DAY_MS: i64 = 86_400_000;
    let start_of_today = now_ms - (now_ms % DAY_MS);
    match period {
        "today" => (Some(start_of_today), Some(now_ms)),
        "yesterday" => (Some(start_of_today - DAY_MS), Some(start_of_today)),
        "this_week" => (Some(now_ms - 7 * DAY_MS), Some(now_ms)),
        "last_7d" => (Some(now_ms - 7 * DAY_MS), Some(now_ms)),
        "last_30d" => (Some(now_ms - 30 * DAY_MS), Some(now_ms)),
        "this_month" => (Some(now_ms - 30 * DAY_MS), Some(now_ms)),
        _ => (None, None),
    }
}

/// Extracts `(cpu_pct, host_used_bytes, host_total_bytes)` from the server's `HostResourcesSnapshot`
/// schema (`cpu.utilization` in `0..1`, `memory.{freeBytes,totalBytes}`), with legacy fallbacks.
pub fn parse_host_resources(val: &serde_json::Value) -> (Option<f64>, Option<f64>, Option<f64>) {
    let root = val.get("data").unwrap_or(val);
    let cpu_pct = root
        .get("cpu")
        .and_then(|c| {
            c.get("utilization")
                .and_then(serde_json::Value::as_f64)
                .map(|u| if u <= 1.0 { u * 100.0 } else { u })
                .or_else(|| c.get("percent").and_then(serde_json::Value::as_f64))
        })
        .or_else(|| root.get("cpuPercent").and_then(serde_json::Value::as_f64))
        .map(|v| v.clamp(0.0, 100.0));

    let mem = root.get("memory");
    let total_bytes = mem
        .and_then(|m| m.get("totalBytes").or_else(|| m.get("total")))
        .and_then(serde_json::Value::as_f64)
        .filter(|v| *v > 0.0);
    let used_bytes = mem.and_then(|m| {
        m.get("usedBytes")
            .or_else(|| m.get("used"))
            .and_then(serde_json::Value::as_f64)
            .or_else(|| {
                let total = m.get("totalBytes").and_then(serde_json::Value::as_f64)?;
                let free = m.get("freeBytes").and_then(serde_json::Value::as_f64)?;
                Some((total - free).max(0.0))
            })
    });
    (cpu_pct, used_bytes, total_bytes)
}
