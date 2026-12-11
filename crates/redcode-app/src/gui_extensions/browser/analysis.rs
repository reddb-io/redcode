//! 1:1 port of `packages/gui-extensions/src/browser/analysis.ts`.

use anyhow::{Error, Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn de_finite<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<f64, D::Error> {
    let v = f64::deserialize(deserializer)?;
    if !v.is_finite() {
        return Err(de::Error::custom("expected finite number"));
    }
    Ok(v)
}

fn de_opt_finite<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<f64>, D::Error> {
    let v = f64::deserialize(deserializer)?;
    if !v.is_finite() {
        return Err(de::Error::custom("expected finite number"));
    }
    Ok(Some(v))
}

fn de_opt_string<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

fn de_finite_vec<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<f64>, D::Error> {
    let items = Vec::<f64>::deserialize(deserializer)?;
    if items.iter().any(|v| !v.is_finite()) {
        return Err(de::Error::custom("expected finite numbers"));
    }
    Ok(items)
}

fn de_opt_finite_vec<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<f64>>, D::Error> {
    de_finite_vec(deserializer).map(Some)
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn f64_key(v: f64) -> u64 {
    if v == 0.0 {
        0.0_f64.to_bits()
    } else {
        v.to_bits()
    }
}

fn is_safe_nonneg_int(v: f64) -> Option<u64> {
    if v.is_finite() && v.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(&v) {
        Some(v as u64)
    } else {
        None
    }
}

fn as_usize_index(v: f64) -> Option<usize> {
    is_safe_nonneg_int(v).and_then(|n| usize::try_from(n).ok())
}

fn js_number_to_string(v: f64) -> String {
    if v == 0.0 {
        "0".to_string()
    } else {
        v.to_string()
    }
}

#[derive(Deserialize)]
struct TraceEventInput {
    #[serde(default, deserialize_with = "de_opt_string")]
    name: Option<String>,
    #[serde(default, deserialize_with = "de_opt_string")]
    ph: Option<String>,
    #[serde(default, deserialize_with = "de_opt_finite")]
    #[allow(dead_code)]
    pid: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_finite")]
    #[allow(dead_code)]
    tid: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_finite")]
    #[allow(dead_code)]
    ts: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_finite")]
    dur: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TraceInput {
    trace_events: Vec<TraceEventInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CpuCallFrameInput {
    function_name: String,
    url: String,
    #[serde(deserialize_with = "de_finite")]
    line_number: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CpuNodeInput {
    #[serde(deserialize_with = "de_finite")]
    id: f64,
    call_frame: CpuCallFrameInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CpuInput {
    #[serde(deserialize_with = "de_finite")]
    start_time: f64,
    #[serde(deserialize_with = "de_finite")]
    end_time: f64,
    nodes: Vec<CpuNodeInput>,
    #[serde(default, deserialize_with = "de_opt_finite_vec")]
    samples: Option<Vec<f64>>,
    #[serde(default, deserialize_with = "de_opt_finite_vec")]
    time_deltas: Option<Vec<f64>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum HeapTypeEntry {
    Scalar(#[allow(dead_code)] String),
    Table(Vec<String>),
}

#[derive(Deserialize)]
struct HeapMetaInput {
    node_fields: Vec<String>,
    node_types: Vec<HeapTypeEntry>,
    edge_fields: Vec<String>,
    edge_types: Vec<HeapTypeEntry>,
}

#[derive(Deserialize)]
struct HeapSnapshotInput {
    meta: HeapMetaInput,
}

#[derive(Deserialize)]
struct HeapInput {
    snapshot: HeapSnapshotInput,
    #[serde(deserialize_with = "de_finite_vec")]
    nodes: Vec<f64>,
    #[serde(deserialize_with = "de_finite_vec")]
    edges: Vec<f64>,
    strings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceMetric {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceEventSummary {
    pub name: String,
    pub count: usize,
    pub total_ms: f64,
    pub max_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceAnalysis {
    pub metrics: Vec<TraceMetric>,
    pub events: Vec<TraceEventSummary>,
    pub insights: Vec<String>,
}

pub fn analyze_trace(value: &Value, limit: Option<usize>) -> Result<TraceAnalysis> {
    let limit = limit.unwrap_or(100);
    let trace: TraceInput = serde_json::from_value(value.clone()).map_err(|_| {
        Error::msg(
            "Selected file is not a Chromium performance trace. Use a fileID returned by browser.trace.stop for this tab; CPU profiles and heap snapshots use their own analysis tools.",
        )
    })?;

    let mut events: HashMap<String, TraceEventSummary> = HashMap::new();
    let mut long_tasks: Vec<f64> = Vec::new();

    for event in &trace.trace_events {
        if event.ph.as_deref() != Some("X") {
            continue;
        }
        let Some(name) = event.name.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(dur) = event.dur else {
            continue;
        };
        let duration = dur / 1000.0;
        let item = events
            .entry(name.to_string())
            .or_insert_with(|| TraceEventSummary {
                name: truncate_chars(name, 2_048),
                count: 0,
                total_ms: 0.0,
                max_ms: 0.0,
            });
        item.count += 1;
        item.total_ms += duration;
        item.max_ms = item.max_ms.max(duration);

        if (name == "RunTask" || name == "ThreadControllerImpl::RunTask") && duration > 50.0 {
            long_tasks.push(duration);
        }
    }

    let mut sorted_events: Vec<TraceEventSummary> = events.into_values().collect();
    sorted_events.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms));
    sorted_events.truncate(limit);

    let blocking: f64 = long_tasks.iter().map(|duration| duration - 50.0).sum();
    let long_task_insight = if !long_tasks.is_empty() {
        format!(
            "{} recorded tasks exceeded 50 ms; inspect their stacks in the exported trace.",
            long_tasks.len()
        )
    } else {
        "No tasks over 50 ms were observed in the retained trace. This is not proof that the page has no long tasks.".to_string()
    };

    Ok(TraceAnalysis {
        metrics: vec![
            TraceMetric {
                name: "recordedEvents".to_string(),
                value: trace.trace_events.len() as f64,
                unit: "count".to_string(),
            },
            TraceMetric {
                name: "longTasks".to_string(),
                value: long_tasks.len() as f64,
                unit: "count".to_string(),
            },
            TraceMetric {
                name: "longTaskBlocking".to_string(),
                value: blocking,
                unit: "ms".to_string(),
            },
        ],
        events: sorted_events,
        insights: vec![
            "Event durations can overlap and must not be summed into total page time.".to_string(),
            long_task_insight,
            "This renderer-process trace does not calculate LCP, INP, CLS, or Lighthouse performance scores.".to_string(),
        ],
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuFunction {
    pub name: String,
    pub url: String,
    pub line: f64,
    pub self_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuAnalysis {
    pub duration_ms: f64,
    pub functions: Vec<CpuFunction>,
}

pub fn analyze_cpu(value: &Value, limit: Option<usize>) -> Result<CpuAnalysis> {
    let limit = limit.unwrap_or(100);
    let profile: CpuInput = serde_json::from_value(value.clone()).map_err(|_| {
        Error::msg(
            "Selected file is not a CPU profile. Use a fileID returned by browser.cpu.stop for this tab, not a trace or heap snapshot.",
        )
    })?;

    let mut times: HashMap<u64, f64> = HashMap::new();
    if let Some(samples) = &profile.samples {
        let deltas = profile.time_deltas.as_deref().unwrap_or(&[]);
        for (index, &id) in samples.iter().enumerate() {
            let delta = deltas.get(index).copied().unwrap_or(0.0) / 1000.0;
            *times.entry(f64_key(id)).or_insert(0.0) += delta;
        }
    }

    let mut functions: Vec<CpuFunction> = profile
        .nodes
        .iter()
        .map(|node| CpuFunction {
            name: truncate_chars(&node.call_frame.function_name, 2_048),
            url: truncate_chars(&node.call_frame.url, 100_000),
            line: (node.call_frame.line_number + 1.0).max(0.0),
            self_ms: times.get(&f64_key(node.id)).copied().unwrap_or(0.0),
        })
        .filter(|node| node.self_ms > 0.0)
        .collect();

    functions.sort_by(|a, b| b.self_ms.total_cmp(&a.self_ms));
    functions.truncate(limit);

    Ok(CpuAnalysis {
        duration_ms: ((profile.end_time - profile.start_time) / 1000.0).max(0.0),
        functions,
    })
}

fn malformed_heap() -> Error {
    Error::msg(
        "Heap snapshot layout is unsupported or incomplete. Use a complete capture from browser.heap.snapshot; if this tool produced it, report a parser/Chromium compatibility issue instead of repeatedly capturing the same heap.",
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeapNode {
    pub id: f64,
    pub name: String,
    pub r#type: String,
    pub self_bytes: f64,
    pub edge_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeapClassSummary {
    pub name: String,
    pub count: usize,
    pub bytes: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeapSummary {
    pub nodes: usize,
    pub edges: usize,
    pub self_bytes: f64,
    pub classes: Vec<HeapClassSummary>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeapQueryResult {
    pub nodes: Vec<HeapNode>,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeapEdgeLink {
    pub name: String,
    pub node: HeapNode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeapObjectDetail {
    pub node: HeapNode,
    pub references: Vec<HeapEdgeLink>,
    pub retainers: Vec<HeapEdgeLink>,
    pub truncated: bool,
}

#[derive(Debug)]
struct HeapFieldIndexes {
    node_type: usize,
    name: usize,
    id: usize,
    size: usize,
    count: usize,
    edge_type: usize,
    edge_name: usize,
    to: usize,
}

#[derive(Debug)]
pub struct ParsedHeap {
    nodes: Vec<f64>,
    edges: Vec<f64>,
    strings: Vec<String>,
    types: Vec<String>,
    edge_types: Vec<String>,
    width: usize,
    edge_width: usize,
    indexes: HeapFieldIndexes,
    self_bytes: f64,
    classes: BTreeMap<String, HeapClassSummary>,
}

impl ParsedHeap {
    fn node(&self, offset: usize) -> HeapNode {
        let name = as_usize_index(self.nodes[offset + self.indexes.name])
            .and_then(|idx| self.strings.get(idx))
            .map(|s| truncate_chars(s, 100_000))
            .unwrap_or_default();
        let node_type = as_usize_index(self.nodes[offset + self.indexes.node_type])
            .and_then(|idx| self.types.get(idx))
            .cloned()
            .unwrap_or_else(|| "unknown".to_string());
        HeapNode {
            id: self.nodes[offset + self.indexes.id],
            name,
            r#type: node_type,
            self_bytes: self.nodes[offset + self.indexes.size],
            edge_count: self.nodes[offset + self.indexes.count] as usize,
        }
    }

    pub fn summary(&self, limit: Option<usize>) -> HeapSummary {
        let limit = limit.unwrap_or(100);
        let mut classes: Vec<HeapClassSummary> = self.classes.values().cloned().collect();
        classes.sort_by(|a, b| b.bytes.total_cmp(&a.bytes));
        classes.truncate(limit);
        HeapSummary {
            nodes: self.nodes.len() / self.width,
            edges: self.edges.len() / self.edge_width,
            self_bytes: self.self_bytes,
            classes,
        }
    }

    pub fn classes(&self) -> &BTreeMap<String, HeapClassSummary> {
        &self.classes
    }

    pub fn query(&self, name: &str, limit: Option<usize>) -> HeapQueryResult {
        let limit = limit.unwrap_or(100);
        let needle = name.to_lowercase();
        let mut found = Vec::new();

        for offset in (0..self.nodes.len()).step_by(self.width) {
            let item = self.node(offset);
            if item.name.to_lowercase().contains(&needle) {
                found.push(item);
            }
        }

        let truncated = found.len() > limit;
        found.sort_by(|a, b| b.self_bytes.total_cmp(&a.self_bytes));
        found.truncate(limit);
        HeapQueryResult {
            nodes: found,
            truncated,
        }
    }

    pub fn object(&self, id: f64, limit: Option<usize>) -> Result<HeapObjectDetail> {
        let limit = limit.unwrap_or(100);
        let target = (0..self.nodes.len())
            .step_by(self.width)
            .find(|&offset| self.nodes[offset + self.indexes.id] == id);

        let Some(target) = target else {
            bail!(
                "Object ID was not found in this heap snapshot. Call browser.heap.query with the same tabID and fileID, then copy an exact returned object id. Object IDs cannot be reused across snapshots."
            );
        };

        let mut references = Vec::new();
        let mut retainers = Vec::new();
        let mut edge_offset = 0usize;
        let mut truncated = false;

        for offset in (0..self.nodes.len()).step_by(self.width) {
            let count = self.nodes[offset + self.indexes.count] as usize;
            for _ in 0..count {
                let to = self.edges[edge_offset + self.indexes.to] as usize;
                if offset == target || to == target {
                    let edge_type = as_usize_index(self.edges[edge_offset + self.indexes.edge_type])
                        .and_then(|idx| self.edge_types.get(idx))
                        .map(String::as_str);
                    let raw = self.edges[edge_offset + self.indexes.edge_name];
                    let raw_name = if edge_type == Some("element") || edge_type == Some("hidden") {
                        js_number_to_string(raw)
                    } else {
                        as_usize_index(raw)
                            .and_then(|idx| self.strings.get(idx))
                            .cloned()
                            .unwrap_or_default()
                    };
                    let name = truncate_chars(&raw_name, 100_000);

                    if offset == target {
                        if references.len() < limit {
                            references.push(HeapEdgeLink {
                                name: name.clone(),
                                node: self.node(to),
                            });
                        } else {
                            truncated = true;
                        }
                    }

                    // A weak edge (WeakRef, WeakMap key) does not keep the target alive, so it is not a retainer.
                    if to == target && edge_type != Some("weak") {
                        if retainers.len() < limit {
                            retainers.push(HeapEdgeLink {
                                name,
                                node: self.node(offset),
                            });
                        } else {
                            truncated = true;
                        }
                    }
                }
                edge_offset += self.edge_width;
            }
        }

        Ok(HeapObjectDetail {
            node: self.node(target),
            references,
            retainers,
            truncated,
        })
    }
}

pub fn parse_heap(value: &Value) -> Result<ParsedHeap> {
    let heap: HeapInput = serde_json::from_value(value.clone()).map_err(|_| {
        Error::msg(
            "Selected file is not a V8 heap snapshot. Use a fileID returned by browser.heap.snapshot for this tab, not a trace or CPU profile.",
        )
    })?;

    let fields = &heap.snapshot.meta.node_fields;
    let edge_fields = &heap.snapshot.meta.edge_fields;
    let width = fields.len();
    let edge_width = edge_fields.len();

    let find = |list: &[String], name: &str| list.iter().position(|f| f == name);
    let (
        Some(node_type),
        Some(name),
        Some(id),
        Some(size),
        Some(count),
        Some(edge_type),
        Some(edge_name),
        Some(to),
    ) = (
        find(fields, "type"),
        find(fields, "name"),
        find(fields, "id"),
        find(fields, "self_size"),
        find(fields, "edge_count"),
        find(edge_fields, "type"),
        find(edge_fields, "name_or_index"),
        find(edge_fields, "to_node"),
    )
    else {
        return Err(malformed_heap());
    };

    if width == 0
        || edge_width == 0
        || !heap.nodes.len().is_multiple_of(width)
        || !heap.edges.len().is_multiple_of(edge_width)
    {
        return Err(malformed_heap());
    }

    let types = match heap.snapshot.meta.node_types.get(node_type) {
        Some(HeapTypeEntry::Table(t)) => t.clone(),
        _ => {
            bail!(
                "Heap snapshot type tables are unsupported. Use a complete capture from browser.heap.snapshot and report the compatibility issue if it persists."
            );
        }
    };
    let edge_types = match heap.snapshot.meta.edge_types.get(edge_type) {
        Some(HeapTypeEntry::Table(t)) => t.clone(),
        _ => {
            bail!(
                "Heap snapshot type tables are unsupported. Use a complete capture from browser.heap.snapshot and report the compatibility issue if it persists."
            );
        }
    };

    let indexes = HeapFieldIndexes {
        node_type,
        name,
        id,
        size,
        count,
        edge_type,
        edge_name,
        to,
    };

    let mut classes: BTreeMap<String, HeapClassSummary> = BTreeMap::new();
    let mut self_bytes = 0.0;
    let mut edge_total: u128 = 0;

    for offset in (0..heap.nodes.len()).step_by(width) {
        let raw_edge_count = heap.nodes[offset + indexes.count];
        let Some(edge_count) = is_safe_nonneg_int(raw_edge_count) else {
            return Err(malformed_heap());
        };
        edge_total = edge_total
            .checked_add(edge_count as u128)
            .ok_or_else(malformed_heap)?;

        let item_name = as_usize_index(heap.nodes[offset + indexes.name])
            .and_then(|idx| heap.strings.get(idx))
            .map(|s| truncate_chars(s, 2_048))
            .unwrap_or_default();
        let item_size = heap.nodes[offset + indexes.size];
        let entry = classes
            .entry(item_name.clone())
            .or_insert_with(|| HeapClassSummary {
                name: item_name,
                count: 0,
                bytes: 0.0,
            });
        entry.count += 1;
        entry.bytes += item_size;
        self_bytes += item_size;
    }

    // Edge counts drive the traversal below; a downloaded file can claim trillions of edges it does not carry.
    if edge_total.checked_mul(edge_width as u128) != Some(heap.edges.len() as u128) {
        return Err(malformed_heap());
    }

    for offset in (indexes.to..heap.edges.len()).step_by(edge_width) {
        let to_val = heap.edges[offset];
        let Some(to_idx) = as_usize_index(to_val) else {
            return Err(malformed_heap());
        };
        if to_idx >= heap.nodes.len() || !to_idx.is_multiple_of(width) {
            return Err(malformed_heap());
        }
    }

    Ok(ParsedHeap {
        nodes: heap.nodes,
        edges: heap.edges,
        strings: heap.strings,
        types,
        edge_types,
        width,
        edge_width,
        indexes,
        self_bytes,
        classes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn trace_analysis_reports_observed_durations_without_inventing_web_vitals() {
        let result = analyze_trace(
            &json!({
                "traceEvents": [
                    { "name": "RunTask", "ph": "X", "dur": 75_000 },
                    { "name": "Paint", "ph": "X", "dur": 2_500 },
                    { "name": "Paint", "ph": "X", "dur": 1_000 },
                    { "name": "marker", "ph": "i" }
                ]
            }),
            None,
        )
        .unwrap();

        assert_eq!(
            result.metrics,
            vec![
                TraceMetric {
                    name: "recordedEvents".to_string(),
                    value: 4.0,
                    unit: "count".to_string(),
                },
                TraceMetric {
                    name: "longTasks".to_string(),
                    value: 1.0,
                    unit: "count".to_string(),
                },
                TraceMetric {
                    name: "longTaskBlocking".to_string(),
                    value: 25.0,
                    unit: "ms".to_string(),
                },
            ]
        );
        assert!(result.events.contains(&TraceEventSummary {
            name: "Paint".to_string(),
            count: 2,
            total_ms: 3.5,
            max_ms: 2.5,
        }));
    }

    #[test]
    fn cpu_analysis_attributes_sample_intervals_to_their_functions() {
        let result = analyze_cpu(
            &json!({
                "startTime": 0,
                "endTime": 6000,
                "nodes": [
                    { "id": 1, "callFrame": { "functionName": "first", "url": "a.js", "lineNumber": 0 } },
                    { "id": 2, "callFrame": { "functionName": "second", "url": "b.js", "lineNumber": 2 } }
                ],
                "samples": [1, 2, 1],
                "timeDeltas": [1000, 2000, 3000]
            }),
            None,
        )
        .unwrap();

        assert_eq!(result.duration_ms, 6.0);
        assert_eq!(
            result.functions,
            vec![
                CpuFunction {
                    name: "first".to_string(),
                    url: "a.js".to_string(),
                    line: 1.0,
                    self_ms: 4.0,
                },
                CpuFunction {
                    name: "second".to_string(),
                    url: "b.js".to_string(),
                    line: 3.0,
                    self_ms: 2.0,
                },
            ]
        );
    }

    #[test]
    fn heap_queries_and_object_links_use_snapshot_ids_and_shallow_sizes() {
        let heap = parse_heap(&json!({
            "snapshot": {
                "meta": {
                    "node_fields": ["type", "name", "id", "self_size", "edge_count"],
                    "node_types": [["object"], "string", "number", "number", "number"],
                    "edge_fields": ["type", "name_or_index", "to_node"],
                    "edge_types": [["property", "weak"], "string", "node"]
                }
            },
            // root -next-> child, plus a WeakRef whose weak "target" edge points at child too.
            "nodes": [0, 0, 1, 10, 1, 0, 1, 3, 20, 0, 0, 3, 5, 8, 1],
            "edges": [0, 2, 5, 1, 4, 5],
            "strings": ["root", "child", "next", "WeakRef", "target"]
        }))
        .unwrap();

        let summary = heap.summary(None);
        assert_eq!(summary.nodes, 3);
        assert_eq!(summary.edges, 2);
        assert_eq!(summary.self_bytes, 38.0);

        let query = heap.query("", Some(1));
        assert!(query.truncated);
        assert_eq!(query.nodes.len(), 1);
        assert_eq!(query.nodes[0].id, 3.0);
        assert_eq!(query.nodes[0].self_bytes, 20.0);

        let obj1 = heap.object(1.0, None).unwrap();
        assert_eq!(obj1.references.len(), 1);
        assert_eq!(obj1.references[0].name, "next");
        assert_eq!(obj1.references[0].node.id, 3.0);

        let obj5 = heap.object(5.0, None).unwrap();
        assert_eq!(obj5.references.len(), 1);
        assert_eq!(obj5.references[0].name, "target");
        assert_eq!(obj5.references[0].node.id, 3.0);

        // The weak edge is visible from its owner but never counts as keeping the child alive.
        let obj3 = heap.object(3.0, None).unwrap();
        assert_eq!(obj3.retainers.len(), 1);
        assert_eq!(obj3.retainers[0].name, "next");
        assert_eq!(obj3.retainers[0].node.id, 1.0);

        let missing = heap.object(99.0, None).unwrap_err();
        assert!(missing.to_string().contains("Object ID was not found"));
    }

    #[test]
    fn heap_parsing_rejects_edge_counts_and_targets_the_file_does_not_carry() {
        let meta = json!({
            "node_fields": ["type", "name", "id", "self_size", "edge_count"],
            "node_types": [["object"], "string", "number", "number", "number"],
            "edge_fields": ["type", "name_or_index", "to_node"],
            "edge_types": [["property"], "string", "node"]
        });

        // A trillion claimed edges with an empty edge array must fail at parse time, not traverse.
        let err1 = parse_heap(&json!({
            "snapshot": { "meta": meta },
            "nodes": [0, 0, 1, 10, 1e12],
            "edges": [],
            "strings": ["root"]
        }))
        .unwrap_err();
        assert!(err1.to_string().contains("unsupported or incomplete"));

        let err2 = parse_heap(&json!({
            "snapshot": { "meta": meta },
            "nodes": [0, 0, 1, 10, 1],
            "edges": [0, 0, 7],
            "strings": ["root"]
        }))
        .unwrap_err();
        assert!(err2.to_string().contains("unsupported or incomplete"));
    }

    #[test]
    fn wrong_capture_formats_identify_the_matching_capture_tool() {
        let trace_err = analyze_trace(&json!({ "nodes": [] }), None).unwrap_err();
        assert!(trace_err.to_string().contains("browser.trace.stop"));

        let cpu_err = analyze_cpu(&json!({ "traceEvents": [] }), None).unwrap_err();
        assert!(cpu_err.to_string().contains("browser.cpu.stop"));

        let heap_err = parse_heap(&json!({ "traceEvents": [] })).unwrap_err();
        assert!(heap_err.to_string().contains("browser.heap.snapshot"));
    }
}
