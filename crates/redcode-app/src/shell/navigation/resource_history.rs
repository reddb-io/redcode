//! 1:1 port of `packages/app/src/shell/navigation/resource-history.ts`.
//!
//! Small, client-local, demand-driven resource history. No transcripts or process arguments are stored.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResourcePoint {
    pub x: f64,
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub free: Option<f64>,
    pub process: Option<f64>,
}

pub const RETENTION: [u64; 4] = [0, 3_600_000, 21_600_000, 86_400_000];
pub type Retention = u64;

const KEY: &str = "redcode.resource-history.v1";
const MAX_HOSTS: usize = 8;
const MAX_POINTS: usize = 1440;
const MINUTE: f64 = 60_000.0;

const EXECUTION_KEY: &str = "redcode.execution-memory.v1";
const EXECUTION_INTERVAL: f64 = 300_000.0;
const MAX_EXECUTIONS: usize = 32;
const MAX_EXECUTION_POINTS: usize = 288;

pub trait HistoryStorage {
    fn get_item(&self, key: &str) -> Option<String>;
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), String>;
}

#[derive(Clone, Debug)]
struct OrderedMap<V> {
    entries: Vec<(String, V)>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<V> OrderedMap<V> {
    fn get(&self, key: &str) -> Option<&V> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn remove(&mut self, key: &str) -> Option<V> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(pos).1)
    }

    fn insert_at_end(&mut self, key: String, value: V) {
        self.remove(&key);
        self.entries.push((key, value));
    }

    fn keep_last(&mut self, max: usize) {
        if self.entries.len() > max {
            let drop_count = self.entries.len() - max;
            self.entries.drain(0..drop_count);
        }
    }
}

struct History {
    retention: Retention,
    hosts: OrderedMap<Vec<ResourcePoint>>,
}

fn valid_point(value: &ResourcePoint, now: f64) -> bool {
    value.x.is_finite()
        && value.x <= now
        && [value.cpu, value.memory, value.free, value.process]
            .iter()
            .all(|item| match item {
                None => true,
                Some(v) => v.is_finite() && *v >= 0.0,
            })
}

fn parse_point(value: &Value) -> Option<ResourcePoint> {
    let obj = value.as_object()?;
    let x = obj.get("x")?.as_f64()?;
    let opt_num = |field: &str| -> Option<Option<f64>> {
        match obj.get(field) {
            Some(Value::Null) => Some(None),
            Some(v) => v.as_f64().map(Some),
            None => None,
        }
    };
    Some(ResourcePoint {
        x,
        cpu: opt_num("cpu")?,
        memory: opt_num("memory")?,
        free: opt_num("free")?,
        process: opt_num("process")?,
    })
}

fn read(storage: &dyn HistoryStorage, now: f64) -> History {
    let raw = storage.get_item(KEY).unwrap_or_else(|| "{}".to_owned());
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&raw) else {
        return History {
            retention: 3_600_000,
            hosts: OrderedMap::default(),
        };
    };

    let retention = data
        .get("retention")
        .and_then(Value::as_u64)
        .filter(|r| RETENTION.contains(r))
        .unwrap_or(3_600_000);

    let mut hosts = OrderedMap::default();
    if let Some(Value::Object(host_map)) = data.get("hosts") {
        let all: Vec<(&String, &Value)> = host_map.iter().collect();
        let start = all.len().saturating_sub(MAX_HOSTS);
        for (key, value) in &all[start..] {
            let mut filtered: Vec<ResourcePoint> = value
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(parse_point)
                        .filter(|p| valid_point(p, now) && p.x > now - retention as f64)
                        .collect()
                })
                .unwrap_or_default();
            if filtered.len() > MAX_POINTS {
                let drop = filtered.len() - MAX_POINTS;
                filtered.drain(0..drop);
            }
            hosts.insert_at_end((*key).clone(), filtered);
        }
    }

    History { retention, hosts }
}

fn write(storage: &mut dyn HistoryStorage, history: &History) {
    let mut hosts_obj = Map::new();
    for (k, points) in &history.hosts.entries {
        if let Ok(val) = serde_json::to_value(points) {
            hosts_obj.insert(k.clone(), val);
        }
    }
    let mut root = Map::new();
    root.insert("retention".to_owned(), Value::from(history.retention));
    root.insert("hosts".to_owned(), Value::Object(hosts_obj));
    if let Ok(serialized) = serde_json::to_string(&Value::Object(root)) {
        let _ = storage.set_item(KEY, &serialized);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedHistory {
    pub retention: Retention,
    pub points: Vec<ResourcePoint>,
}

pub fn load_history(storage: &mut dyn HistoryStorage, host: &str, now: f64) -> LoadedHistory {
    let history = read(storage, now);
    write(storage, &history);
    LoadedHistory {
        retention: history.retention,
        points: history.hosts.get(host).cloned().unwrap_or_default(),
    }
}

pub fn set_history_retention(
    storage: &mut dyn HistoryStorage,
    retention: Retention,
    now: f64,
) {
    let mut history = read(storage, now);
    history.retention = if RETENTION.contains(&retention) {
        retention
    } else {
        0
    };
    let cutoff = now - history.retention as f64;
    for (_, points) in &mut history.hosts.entries {
        points.retain(|point| point.x > cutoff);
    }
    write(storage, &history);
    prune_execution_history(storage, history.retention, now);
}

pub fn record_history(
    storage: &mut dyn HistoryStorage,
    host: &str,
    point: ResourcePoint,
    now: f64,
) {
    let mut history = read(storage, now);
    if history.retention == 0 || !valid_point(&point, now) {
        return;
    }
    let mut points = history.hosts.get(host).cloned().unwrap_or_default();
    let minute = (point.x / MINUTE).floor();
    if let Some(last) = points.last()
        && (last.x / MINUTE).floor() >= minute
    {
        return;
    }
    points.push(point);
    if points.len() > MAX_POINTS {
        let drop = points.len() - MAX_POINTS;
        points.drain(0..drop);
    }
    history.hosts.insert_at_end(host.to_owned(), points);
    history.hosts.keep_last(MAX_HOSTS);
    write(storage, &history);
}

pub type ExecutionPoint = [f64; 2];
type ExecutionHostMap = OrderedMap<Vec<ExecutionPoint>>;
type ExecutionHistory = OrderedMap<ExecutionHostMap>;

fn read_executions(
    storage: &dyn HistoryStorage,
    retention: Retention,
    now: f64,
) -> ExecutionHistory {
    let raw = storage
        .get_item(EXECUTION_KEY)
        .unwrap_or_else(|| "{}".to_owned());
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&raw) else {
        return ExecutionHistory::default();
    };
    let mut history = ExecutionHistory::default();
    let hosts: Vec<(&String, &Value)> = data.iter().collect();
    let host_start = hosts.len().saturating_sub(MAX_HOSTS);
    let cutoff = now - retention as f64;

    for (host, entries_val) in &hosts[host_start..] {
        let mut host_map = ExecutionHostMap::default();
        if let Some(entries_obj) = entries_val.as_object() {
            let entries: Vec<(&String, &Value)> = entries_obj.iter().collect();
            let entry_start = entries.len().saturating_sub(MAX_EXECUTIONS);
            for (id, points_val) in &entries[entry_start..] {
                let mut filtered: Vec<ExecutionPoint> = points_val
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                let pair = p.as_array()?;
                                if pair.len() != 2 {
                                    return None;
                                }
                                let t = pair[0].as_f64()?;
                                let mem = pair[1].as_f64()?;
                                if t.is_finite()
                                    && t <= now
                                    && t > cutoff
                                    && mem.is_finite()
                                    && mem >= 0.0
                                {
                                    Some([t, mem])
                                } else {
                                    None
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if filtered.len() > MAX_EXECUTION_POINTS {
                    let drop = filtered.len() - MAX_EXECUTION_POINTS;
                    filtered.drain(0..drop);
                }
                host_map.insert_at_end((*id).clone(), filtered);
            }
        }
        history.insert_at_end((*host).clone(), host_map);
    }
    history
}

fn write_executions(storage: &mut dyn HistoryStorage, history: &ExecutionHistory) {
    let mut root = Map::new();
    for (host, host_map) in &history.entries {
        let mut entries_obj = Map::new();
        for (id, points) in &host_map.entries {
            if let Ok(val) = serde_json::to_value(points) {
                entries_obj.insert(id.clone(), val);
            }
        }
        root.insert(host.clone(), Value::Object(entries_obj));
    }
    if let Ok(serialized) = serde_json::to_string(&Value::Object(root)) {
        let _ = storage.set_item(EXECUTION_KEY, &serialized);
    }
}

fn prune_execution_history(storage: &mut dyn HistoryStorage, retention: Retention, now: f64) {
    let pruned = read_executions(storage, retention, now);
    write_executions(storage, &pruned);
}

pub fn execution_history(
    storage: &mut dyn HistoryStorage,
    host: &str,
    now: f64,
) -> HashMap<String, Vec<ExecutionPoint>> {
    let retention = read(storage, now).retention;
    let history = read_executions(storage, retention, now);
    write_executions(storage, &history);
    history
        .get(host)
        .map(|m| m.entries.iter().cloned().collect())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExecutionSample<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub resident_bytes: Option<f64>,
}

pub fn record_executions(
    storage: &mut dyn HistoryStorage,
    host: &str,
    entries: &[ExecutionSample<'_>],
    now: f64,
) {
    let retention = read(storage, now).retention;
    if retention == 0 {
        return;
    }
    let mut history = read_executions(storage, retention, now);
    let mut current = history.remove(host).unwrap_or_default();
    let bucket = (now / EXECUTION_INTERVAL).floor();
    for entry in entries.iter().take(MAX_EXECUTIONS) {
        let Some(resident_bytes) = entry.resident_bytes else {
            continue;
        };
        if !resident_bytes.is_finite() || resident_bytes < 0.0 {
            continue;
        }
        let id = format!("{}:{}", entry.kind, entry.id);
        let mut points = current.get(&id).cloned().unwrap_or_default();
        if let Some(last) = points.last()
            && (last[0] / EXECUTION_INTERVAL).floor() >= bucket
        {
            continue;
        }
        points.push([now, resident_bytes]);
        if points.len() > MAX_EXECUTION_POINTS {
            let drop = points.len() - MAX_EXECUTION_POINTS;
            points.drain(0..drop);
        }
        current.insert_at_end(id, points);
    }
    current.keep_last(MAX_EXECUTIONS);
    history.insert_at_end(host.to_owned(), current);
    history.keep_last(MAX_HOSTS);
    write_executions(storage, &history);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MemoryStorage {
        data: HashMap<String, String>,
    }

    impl HistoryStorage for MemoryStorage {
        fn get_item(&self, key: &str) -> Option<String> {
            self.data.get(key).cloned()
        }
        fn set_item(&mut self, key: &str, value: &str) -> Result<(), String> {
            self.data.insert(key.to_owned(), value.to_owned());
            Ok(())
        }
    }

    struct BrokenStorage;

    impl HistoryStorage for BrokenStorage {
        fn get_item(&self, _key: &str) -> Option<String> {
            Some("{bad".to_owned())
        }
        fn set_item(&mut self, _key: &str, _value: &str) -> Result<(), String> {
            Err("quota".to_owned())
        }
    }

    #[test]
    fn limits_retention_samples_and_hosts_and_can_disable_saved_history() {
        let mut storage = MemoryStorage::default();
        let now = 200_000_000.0;
        let point = ResourcePoint {
            x: now - 120_000.0,
            cpu: Some(10.0),
            memory: Some(1.0),
            free: Some(2.0),
            process: Some(0.5),
        };
        set_history_retention(&mut storage, 86_400_000, now);
        record_history(&mut storage, "host", point, now);
        record_history(
            &mut storage,
            "host",
            ResourcePoint {
                x: point.x + 1000.0,
                ..point
            },
            now,
        );
        assert_eq!(load_history(&mut storage, "host", now).points.len(), 1);
        assert_eq!(
            load_history(&mut storage, "host", now + 86_400_000.0)
                .points
                .len(),
            0
        );
        for i in 0..9 {
            record_history(
                &mut storage,
                &i.to_string(),
                ResourcePoint { x: now, ..point },
                now,
            );
        }
        assert_eq!(load_history(&mut storage, "0", now).points.len(), 0);
        assert_eq!(load_history(&mut storage, "8", now).points.len(), 1);
        set_history_retention(&mut storage, 0, now);
        record_history(&mut storage, "8", ResourcePoint { x: now, ..point }, now);
        assert_eq!(load_history(&mut storage, "8", now).points.len(), 0);
    }

    #[test]
    fn recovers_from_invalid_or_unavailable_client_storage() {
        let mut storage = BrokenStorage;
        assert!(load_history(&mut storage, "host", 10_000.0).points.is_empty());
        set_history_retention(&mut storage, 86_400_000, 10_000.0);
        record_history(
            &mut storage,
            "host",
            ResourcePoint {
                x: 9000.0,
                cpu: None,
                memory: None,
                free: None,
                process: Some(1.0),
            },
            10_000.0,
        );
    }

    #[test]
    fn bounds_execution_samples_and_deletes_them_when_retention_is_disabled() {
        let mut storage = MemoryStorage::default();
        let now = 200_000_000.0;
        set_history_retention(&mut storage, 86_400_000, now);
        for i in 0..40 {
            let id = i.to_string();
            record_executions(
                &mut storage,
                "host",
                &[ExecutionSample {
                    kind: "task",
                    id: &id,
                    resident_bytes: Some(100.0),
                }],
                now,
            );
        }
        assert_eq!(execution_history(&mut storage, "host", now).len(), 32);
        record_executions(
            &mut storage,
            "host",
            &[ExecutionSample {
                kind: "task",
                id: "39",
                resident_bytes: Some(200.0),
            }],
            now + 1000.0,
        );
        assert_eq!(
            execution_history(&mut storage, "host", now + 1000.0)["task:39"].len(),
            1
        );
        assert_eq!(
            execution_history(&mut storage, "host", now + 86_400_000.0)["task:39"],
            Vec::<ExecutionPoint>::new()
        );
        set_history_retention(&mut storage, 0, now + 1000.0);
        assert_eq!(
            execution_history(&mut storage, "host", now + 1000.0)["task:39"],
            Vec::<ExecutionPoint>::new()
        );
    }
}
