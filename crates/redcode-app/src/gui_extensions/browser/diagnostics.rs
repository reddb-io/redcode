//! 1:1 port of `packages/gui-extensions/src/browser/diagnostics.ts`.

use super::cdp::{Cdp, CdpUnsubscribe};
use crate::plugin_browser::rpc::{
    Body, ConsoleEntry, ConsoleLevel, ConsoleSource, MAX_TEXT, NetworkRequest, ResourceType,
    UnavailableReason,
};
use crate::util::base64::base64_to_bytes;
use crate::util::uuid::uuid;
use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Values the model must not read; the header name still shows it was sent.
const REDACTED_HEADERS: &[&str] = &[
    "cookie",
    "set-cookie",
    "authorization",
    "proxy-authorization",
];

static TEXT_MIME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:text/|application/(?:json|.*\+json|javascript|xml|.*\+xml|x-www-form-urlencoded))",
    )
    .unwrap()
});

/// Ordered map of HTTP headers preserving insertion order while overwriting duplicate keys in place.
type HeaderMap = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderEntry {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsoleQuery {
    pub level: Option<ConsoleLevel>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleResult {
    pub messages: Vec<ConsoleEntry>,
    pub truncated: bool,
    pub dropped: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkListQuery {
    pub url_contains: Option<String>,
    pub resource_type: Option<ResourceType>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkListResult {
    pub requests: Vec<NetworkRequest>,
    pub truncated: bool,
    pub dropped: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkGetQuery {
    pub id: String,
    pub include_body: Option<bool>,
    pub max_body_chars: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkGetResult {
    pub request: NetworkRequest,
    pub request_headers: Vec<HeaderEntry>,
    pub response_headers: Vec<HeaderEntry>,
    pub headers_truncated: bool,
    pub request_body: Body,
    pub response_body: Body,
}

#[derive(Clone, Debug)]
struct RequestPayload {
    headers: HeaderMap,
    post_data: Option<String>,
    has_post_data: bool,
}

#[derive(Clone, Debug)]
struct ResponsePayload {
    headers: HeaderMap,
    mime_type: String,
}

#[derive(Clone, Copy, Debug, Default)]
struct WireFlags {
    request: bool,
    response: bool,
}

#[derive(Clone, Debug)]
struct WireResponse {
    headers: HeaderMap,
    status_code: u64,
}

#[derive(Clone, Debug, Default)]
struct ExtraStash {
    request: Option<HeaderMap>,
    response: Option<WireResponse>,
}

#[derive(Clone, Debug)]
struct RequestEntry {
    info: NetworkRequest,
    native_id: String,
    session_id: Option<String>,
    /// Monotonic start; unknown for a WebSocket until its handshake is sent.
    started: Option<f64>,
    request: RequestPayload,
    response: Option<ResponsePayload>,
    headers_truncated: bool,
    post_data_truncated: bool,
    redirected: bool,
    /// ExtraInfo arrives once per redirect hop, in order; these mark which hops consumed theirs.
    wire: WireFlags,
}

struct DiagnosticsState {
    messages: VecDeque<ConsoleEntry>,
    /// Insertion-ordered request IDs for `requests`.
    request_order: VecDeque<String>,
    requests: HashMap<String, RequestEntry>,
    /// Chromium reuses one request ID across a redirect chain; every hop ID is retained in order.
    hops: HashMap<String, Vec<String>>,
    /// Network-stack headers and wire status arrive as ExtraInfo events, in either order relative to
    /// the renderer-side events; stash whichever comes first.
    extra: HashMap<String, ExtraStash>,
    scope: String,
    sequence: u64,
    dropped_messages: usize,
    dropped_requests: usize,
    clearing_console: HashSet<String>,
    dirty_console: HashSet<String>,
}

struct DiagnosticsInner {
    cdp: Cdp,
    state: Mutex<DiagnosticsState>,
    unsubscribers: Mutex<Vec<CdpUnsubscribe>>,
}

/// Captures bounded console messages and network request diagnostics for a single tab's [`Cdp`].
#[derive(Clone)]
pub struct Diagnostics {
    inner: Arc<DiagnosticsInner>,
}

fn level_rank(level: ConsoleLevel) -> u8 {
    match level {
        ConsoleLevel::Debug => 0,
        ConsoleLevel::Info => 1,
        ConsoleLevel::Warning => 2,
        ConsoleLevel::Error => 3,
    }
}

fn slice_chars(input: &str, max: usize) -> String {
    input.chars().take(max).collect()
}

fn now_epoch_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn resource_type(kind: &str) -> ResourceType {
    match kind {
        "document" => ResourceType::Document,
        "stylesheet" => ResourceType::Stylesheet,
        "image" => ResourceType::Image,
        "media" => ResourceType::Media,
        "font" => ResourceType::Font,
        "script" => ResourceType::Script,
        "xhr" => ResourceType::Xhr,
        "fetch" => ResourceType::Fetch,
        "eventsource" => ResourceType::Eventsource,
        "websocket" => ResourceType::Websocket,
        "manifest" => ResourceType::Manifest,
        _ => ResourceType::Other,
    }
}

fn parse_headers(value: Option<&Value>) -> HeaderMap {
    let Some(map) = value.and_then(Value::as_object) else {
        return Vec::new();
    };
    map.iter()
        .map(|(k, v)| {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Null => "null".to_owned(),
                other => other.to_string(),
            };
            (k.clone(), text)
        })
        .collect()
}

fn merge_raw_headers(base: &HeaderMap, overlay: &HeaderMap) -> HeaderMap {
    let mut out = base.clone();
    for (k, v) in overlay {
        if let Some(slot) = out.iter_mut().find(|(existing, _)| existing == k) {
            slot.1 = v.clone();
        } else {
            out.push((k.clone(), v.clone()));
        }
    }
    out
}

fn trim_headers(entries: &HeaderMap) -> (HeaderMap, bool) {
    let mut kept: HeaderMap = Vec::new();
    let mut size: usize = 0;
    let mut truncated = entries.len() > 100;

    for (key, value) in entries.iter().take(100) {
        // Lower-case names so renderer and wire copies of one header merge instead of duplicating.
        let lower = key.to_lowercase();
        let name = slice_chars(&lower, 2_048);
        let name_len = name.chars().count();
        let key_len = key.chars().count();

        let text = if REDACTED_HEADERS.contains(&name.as_str()) {
            "<redacted>".to_owned()
        } else {
            value.clone()
        };
        let remaining = 16_000usize.saturating_sub(size).saturating_sub(name_len);

        if remaining == 0 {
            truncated = true;
            break;
        }

        let bounded = slice_chars(&text, 2_000.min(remaining));
        let bounded_len = bounded.chars().count();
        let text_len = text.chars().count();
        truncated |= bounded_len < text_len || name_len < key_len;

        if let Some(slot) = kept.iter_mut().find(|(existing, _)| existing == &name) {
            slot.1 = bounded;
        } else {
            kept.push((name, bounded));
        }
        size += name_len + bounded_len;
    }

    (kept, truncated)
}

fn bounded<T: Serialize + Clone>(items: &[T], limit: usize) -> Vec<T> {
    if limit == 0 {
        return Vec::new();
    }
    let start = items.len().saturating_sub(limit);
    let mut selected = Vec::new();
    let mut size = 0usize;

    for item in items[start..].iter().rev() {
        size += serde_json::to_string(item).unwrap_or_default().len();
        if size > MAX_TEXT {
            break;
        }
        selected.push(item.clone());
    }

    selected.reverse();
    selected
}

fn header_entries(headers: &HeaderMap) -> Vec<HeaderEntry> {
    headers
        .iter()
        .map(|(name, value)| HeaderEntry {
            name: name.clone(),
            value: value.clone(),
        })
        .collect()
}

#[cfg(test)]
fn request_id(info: &NetworkRequest) -> &str {
    match info {
        NetworkRequest::Pending { id, .. }
        | NetworkRequest::Completed { id, .. }
        | NetworkRequest::Failed { id, .. } => id,
    }
}

fn request_url(info: &NetworkRequest) -> &str {
    match info {
        NetworkRequest::Pending { url, .. }
        | NetworkRequest::Completed { url, .. }
        | NetworkRequest::Failed { url, .. } => url,
    }
}

fn request_resource_type(info: &NetworkRequest) -> ResourceType {
    match info {
        NetworkRequest::Pending { resource_type, .. }
        | NetworkRequest::Completed { resource_type, .. }
        | NetworkRequest::Failed { resource_type, .. } => *resource_type,
    }
}

fn request_status_code(info: &NetworkRequest) -> Option<u64> {
    match info {
        NetworkRequest::Pending { status_code, .. }
        | NetworkRequest::Completed { status_code, .. }
        | NetworkRequest::Failed { status_code, .. } => *status_code,
    }
}

fn set_status_code(info: &mut NetworkRequest, code: u64) {
    match info {
        NetworkRequest::Pending { status_code, .. }
        | NetworkRequest::Completed { status_code, .. }
        | NetworkRequest::Failed { status_code, .. } => *status_code = Some(code),
    }
}

fn set_timestamp_ms(info: &mut NetworkRequest, ts: f64) {
    match info {
        NetworkRequest::Pending { timestamp_ms, .. }
        | NetworkRequest::Completed { timestamp_ms, .. }
        | NetworkRequest::Failed { timestamp_ms, .. } => *timestamp_ms = ts,
    }
}

fn to_completed(info: &NetworkRequest, status_override: Option<u64>, duration_ms: f64) -> NetworkRequest {
    match info {
        NetworkRequest::Pending {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
        }
        | NetworkRequest::Completed {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
            ..
        }
        | NetworkRequest::Failed {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
            ..
        } => NetworkRequest::Completed {
            id: id.clone(),
            url: url.clone(),
            method: method.clone(),
            resource_type: *resource_type,
            timestamp_ms: *timestamp_ms,
            status_code: status_override.or(*status_code),
            duration_ms,
        },
    }
}

fn to_failed(info: &NetworkRequest, failure: String, duration_ms: f64) -> NetworkRequest {
    match info {
        NetworkRequest::Pending {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
        }
        | NetworkRequest::Completed {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
            ..
        }
        | NetworkRequest::Failed {
            id,
            url,
            method,
            resource_type,
            timestamp_ms,
            status_code,
            ..
        } => NetworkRequest::Failed {
            id: id.clone(),
            url: url.clone(),
            method: method.clone(),
            resource_type: *resource_type,
            timestamp_ms: *timestamp_ms,
            status_code: *status_code,
            duration_ms,
            failure,
        },
    }
}

impl DiagnosticsState {
    fn next_id(&mut self) -> String {
        self.sequence += 1;
        format!("{}:{}", self.scope, self.sequence)
    }

    fn add_message(
        &mut self,
        level: ConsoleLevel,
        text: String,
        timestamp_ms: f64,
        source: Option<ConsoleSource>,
    ) {
        let id = self.next_id();
        let text_truncated = text.chars().count() > 2_000;
        let clipped = slice_chars(&text, 2_000);
        self.messages.push_back(ConsoleEntry {
            id,
            timestamp_ms,
            level,
            text: clipped,
            text_truncated,
            source,
        });

        if self.messages.len() > 500 {
            self.messages.pop_front();
            self.dropped_messages += 1;
        }
    }

    fn latest_id(&self, key: &str) -> Option<String> {
        self.hops.get(key).and_then(|list| list.last()).cloned()
    }

    fn apply_request_headers(&mut self, id: &str, headers: &HeaderMap) {
        let Some(req) = self.requests.get_mut(id) else {
            return;
        };
        let merged = merge_raw_headers(&req.request.headers, headers);
        let (trimmed, truncated) = trim_headers(&merged);
        req.request.headers = trimmed;
        req.headers_truncated |= truncated;
        req.wire.request = true;
    }

    fn apply_response_info(&mut self, id: &str, wire: &WireResponse) {
        let Some(req) = self.requests.get_mut(id) else {
            return;
        };
        let existing_headers = req
            .response
            .as_ref()
            .map(|r| r.headers.clone())
            .unwrap_or_default();
        let mime_type = req
            .response
            .as_ref()
            .map(|r| r.mime_type.clone())
            .unwrap_or_default();
        let merged = merge_raw_headers(&existing_headers, &wire.headers);
        let (trimmed, truncated) = trim_headers(&merged);
        req.response = Some(ResponsePayload {
            mime_type,
            headers: trimmed,
        });
        req.headers_truncated |= truncated;
        set_status_code(&mut req.info, wire.status_code);
        req.wire.response = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(
        &mut self,
        key: String,
        session_id: Option<String>,
        native_id: String,
        started: Option<f64>,
        wall_time: f64,
        url: String,
        method: String,
        res_type: ResourceType,
        request: RequestPayload,
    ) {
        let (trimmed_headers, headers_truncated) = trim_headers(&request.headers);
        let post_data_truncated = request
            .post_data
            .as_ref()
            .is_some_and(|p| p.chars().count() > 20_000);
        let post_data = request.post_data.map(|p| slice_chars(&p, 20_000));
        let id = self.next_id();

        let entry = RequestEntry {
            native_id,
            session_id,
            started,
            request: RequestPayload {
                headers: trimmed_headers,
                post_data,
                has_post_data: request.has_post_data,
            },
            response: None,
            headers_truncated,
            post_data_truncated,
            redirected: false,
            wire: WireFlags::default(),
            info: NetworkRequest::Pending {
                id: id.clone(),
                url: slice_chars(&url, 16_384),
                method,
                resource_type: res_type,
                timestamp_ms: wall_time * 1000.0,
                status_code: None,
            },
        };

        self.requests.insert(id.clone(), entry);
        self.request_order.push_back(id.clone());
        self.hops.entry(key.clone()).or_default().push(id.clone());

        // A stash can only belong to this hop: earlier hops would have consumed it on arrival.
        if let Some(stashed) = self.extra.remove(&key) {
            if let Some(ref req_headers) = stashed.request {
                self.apply_request_headers(&id, req_headers);
            }
            if let Some(ref wire) = stashed.response {
                self.apply_response_info(&id, wire);
            }
        }

        if self.requests.len() > 500 {
            if let Some(oldest_id) = self.request_order.pop_front()
                && let Some(first) = self.requests.remove(&oldest_id)
            {
                let first_key = format!(
                    "{}:{}",
                    first.session_id.as_deref().unwrap_or(""),
                    first.native_id
                );
                if let Some(list) = self.hops.get_mut(&first_key) {
                    list.retain(|hop_id| hop_id != &oldest_id);
                    if list.is_empty() {
                        self.hops.remove(&first_key);
                    }
                }
            }
            self.dropped_requests += 1;
        }
    }

    fn finish(&mut self, key: &str, timestamp: f64, failure: Option<&str>) {
        let Some(id) = self.latest_id(key) else {
            return;
        };
        let Some(request) = self.requests.get_mut(&id) else {
            return;
        };
        let duration_ms = match request.started {
            None => 0.0,
            Some(started) => ((timestamp - started) * 1000.0).max(0.0),
        };
        request.info = match failure {
            None => to_completed(&request.info, None, duration_ms),
            Some(err) => to_failed(&request.info, slice_chars(err, 2_048), duration_ms),
        };
    }
}

fn discard_console(inner: &Arc<DiagnosticsInner>, session_id: Option<&str>) {
    let key = session_id.unwrap_or("").to_owned();
    let should_start = {
        let mut state = inner.state.lock().unwrap();
        state.dirty_console.insert(key.clone());
        if state.clearing_console.contains(&key) {
            false
        } else {
            state.clearing_console.insert(key.clone());
            true
        }
    };

    if !should_start {
        return;
    }

    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        let mut state = inner.state.lock().unwrap();
        state.dirty_console.remove(&key);
        state.clearing_console.remove(&key);
        return;
    };

    let inner_ref = Arc::clone(inner);
    let sid_owned = session_id.map(str::to_owned);
    handle.spawn(async move {
        // Runtime retains the original logged objects even after releaseObject. We keep only
        // bounded text, so discard Chromium's console storage too, including child-frame targets.
        // Coalesce bursts without leaving entries that arrived during the previous discard alive.
        loop {
            let should_discard = {
                let mut state = inner_ref.state.lock().unwrap();
                if state.dirty_console.remove(&key) {
                    true
                } else {
                    state.clearing_console.remove(&key);
                    false
                }
            };
            if !should_discard {
                break;
            }
            let _ = inner_ref
                .cdp
                .send("Runtime.discardConsoleEntries", json!({}), sid_owned.as_deref())
                .await;
        }
    });
}

fn format_console_arg(arg: &Value) -> String {
    if let Some(value) = arg.get("value") {
        return match value {
            Value::String(s) => s.clone(),
            other => serde_json::to_string(other).unwrap_or_default(),
        };
    }
    arg.get("description")
        .and_then(Value::as_str)
        .or_else(|| arg.get("unserializableValue").and_then(Value::as_str))
        .or_else(|| arg.get("type").and_then(Value::as_str))
        .unwrap_or("")
        .to_owned()
}

fn request_key(session_id: Option<&str>, request_id: &str) -> String {
    format!("{}:{request_id}", session_id.unwrap_or(""))
}

fn hop_without_wire_request(state: &DiagnosticsState, key: &str) -> Option<String> {
    state.hops.get(key)?.iter().find_map(|hop_id| {
        let req = state.requests.get(hop_id)?;
        (!req.wire.request).then(|| hop_id.clone())
    })
}

fn hop_without_wire_response(state: &DiagnosticsState, key: &str) -> Option<String> {
    state.hops.get(key)?.iter().find_map(|hop_id| {
        let req = state.requests.get(hop_id)?;
        (!req.wire.response).then(|| hop_id.clone())
    })
}

fn json_string_field<'a>(obj: &'a Map<String, Value>, key: &str) -> &'a str {
    obj.get(key).and_then(Value::as_str).unwrap_or("")
}

fn json_f64_field(obj: &Map<String, Value>, key: &str) -> f64 {
    obj.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Attaches CDP console, log, and network diagnostic listeners to `cdp`.
pub fn create_diagnostics(cdp: Cdp) -> Diagnostics {
    let inner = Arc::new(DiagnosticsInner {
        cdp: cdp.clone(),
        state: Mutex::new(DiagnosticsState {
            messages: VecDeque::new(),
            request_order: VecDeque::new(),
            requests: HashMap::new(),
            hops: HashMap::new(),
            extra: HashMap::new(),
            scope: uuid(),
            sequence: 0,
            dropped_messages: 0,
            dropped_requests: 0,
            clearing_console: HashSet::new(),
            dirty_console: HashSet::new(),
        }),
        unsubscribers: Mutex::new(Vec::new()),
    });

    let mut unsubs = Vec::new();

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Runtime.consoleAPICalled", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let kind = json_string_field(obj, "type");
            let level = match kind {
                "error" | "assert" => ConsoleLevel::Error,
                "warning" => ConsoleLevel::Warning,
                "debug" => ConsoleLevel::Debug,
                _ => ConsoleLevel::Info,
            };
            let text = obj
                .get("args")
                .and_then(Value::as_array)
                .map(|args| {
                    args.iter()
                        .map(format_console_arg)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let timestamp_ms = json_f64_field(obj, "timestamp");
            let source = obj
                .get("stackTrace")
                .and_then(|st| st.get("callFrames"))
                .and_then(Value::as_array)
                .and_then(|frames| frames.first())
                .and_then(Value::as_object)
                .map(|frame| ConsoleSource {
                    url: slice_chars(json_string_field(frame, "url"), MAX_TEXT),
                    line: frame.get("lineNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
                    column: frame
                        .get("columnNumber")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1,
                });

            inner
                .state
                .lock()
                .unwrap()
                .add_message(level, text, timestamp_ms, source);
            discard_console(&inner, session_id);
        }));
    }

    // Chromium's own messages (CSP refusals, mixed content, failed resource loads, deprecations)
    // are Log entries, not Runtime console calls.
    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Log.entryAdded", move |event, _session_id| {
            let Some(entry) = event.get("entry").and_then(Value::as_object) else {
                return;
            };
            let level = match json_string_field(entry, "level") {
                "verbose" => ConsoleLevel::Debug,
                "warning" => ConsoleLevel::Warning,
                "error" => ConsoleLevel::Error,
                _ => ConsoleLevel::Info,
            };
            let text = json_string_field(entry, "text").to_owned();
            let timestamp_ms = json_f64_field(entry, "timestamp");
            let url = json_string_field(entry, "url");
            let source = if url.is_empty() {
                None
            } else {
                Some(ConsoleSource {
                    url: slice_chars(url, MAX_TEXT),
                    line: entry.get("lineNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
                    column: 1,
                })
            };

            inner
                .state
                .lock()
                .unwrap()
                .add_message(level, text, timestamp_ms, source);
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Runtime.exceptionThrown", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let Some(error) = obj.get("exceptionDetails").and_then(Value::as_object) else {
                return;
            };
            let text = error
                .get("exception")
                .and_then(|ex| ex.get("description"))
                .and_then(Value::as_str)
                .unwrap_or_else(|| json_string_field(error, "text"))
                .to_owned();
            let timestamp_ms = json_f64_field(obj, "timestamp");
            let url = json_string_field(error, "url");
            let source = if url.is_empty() {
                None
            } else {
                Some(ConsoleSource {
                    url: url.to_owned(),
                    line: error.get("lineNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
                    column: error
                        .get("columnNumber")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1,
                })
            };

            inner
                .state
                .lock()
                .unwrap()
                .add_message(ConsoleLevel::Error, text, timestamp_ms, source);
            discard_console(&inner, session_id);
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.requestWillBeSent", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let req_id = json_string_field(obj, "requestId");
            let key = request_key(session_id, req_id);
            let timestamp = json_f64_field(obj, "timestamp");
            let wall_time = json_f64_field(obj, "wallTime");

            let mut state = inner.state.lock().unwrap();
            if let Some(prev_id) = state.latest_id(&key)
                && let Some(redirect) = obj.get("redirectResponse").and_then(Value::as_object)
                && let Some(previous) = state.requests.get_mut(&prev_id)
            {
                let redirect_headers = parse_headers(redirect.get("headers"));
                let prev_headers = previous
                    .response
                    .as_ref()
                    .map(|r| r.headers.clone())
                    .unwrap_or_default();
                // Wire headers for this hop may already be merged in; the renderer copy lacks set-cookie.
                let merged = merge_raw_headers(&redirect_headers, &prev_headers);
                let (trimmed, truncated) = trim_headers(&merged);
                previous.response = Some(ResponsePayload {
                    mime_type: json_string_field(redirect, "mimeType").to_owned(),
                    headers: trimmed,
                });
                previous.headers_truncated |= truncated;
                previous.redirected = true;

                // A cached redirect never gets ExtraInfo; the next hop's must not be attributed to it.
                if !obj
                    .get("redirectHasExtraInfo")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    previous.wire = WireFlags {
                        request: true,
                        response: true,
                    };
                }

                let status = request_status_code(&previous.info)
                    .or_else(|| redirect.get("status").and_then(Value::as_u64));
                let duration_ms = ((timestamp - previous.started.unwrap_or(timestamp)) * 1000.0).max(0.0);
                previous.info = to_completed(&previous.info, status, duration_ms);
            }

            let Some(req_obj) = obj.get("request").and_then(Value::as_object) else {
                return;
            };
            let res_kind = obj
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("other")
                .to_lowercase();
            let payload = RequestPayload {
                headers: parse_headers(req_obj.get("headers")),
                has_post_data: req_obj
                    .get("hasPostData")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                post_data: req_obj
                    .get("postData")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            };
            state.begin(
                key,
                session_id.map(str::to_owned),
                req_id.to_owned(),
                Some(timestamp),
                wall_time,
                json_string_field(req_obj, "url").to_owned(),
                json_string_field(req_obj, "method").to_owned(),
                resource_type(&res_kind),
                payload,
            );
        }));
    }

    // ExtraInfo for a redirect hop can land after the renderer already started the next hop, so it
    // goes to the earliest hop that has not consumed its own rather than to the latest.
    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on(
            "Network.requestWillBeSentExtraInfo",
            move |event, session_id| {
                let Some(obj) = event.as_object() else {
                    return;
                };
                let key = request_key(session_id, json_string_field(obj, "requestId"));
                let headers = parse_headers(obj.get("headers"));
                let mut state = inner.state.lock().unwrap();
                if let Some(hop_id) = hop_without_wire_request(&state, &key) {
                    state.apply_request_headers(&hop_id, &headers);
                } else {
                    state.extra.entry(key).or_default().request = Some(headers);
                }
            },
        ));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.responseReceived", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let key = request_key(session_id, json_string_field(obj, "requestId"));
            let Some(resp) = obj.get("response").and_then(Value::as_object) else {
                return;
            };
            let mut state = inner.state.lock().unwrap();
            let Some(id) = state.latest_id(&key) else {
                return;
            };
            let Some(request) = state.requests.get_mut(&id) else {
                return;
            };
            let resp_headers = parse_headers(resp.get("headers"));
            let existing = request
                .response
                .as_ref()
                .map(|r| r.headers.clone())
                .unwrap_or_default();
            let merged = merge_raw_headers(&resp_headers, &existing);
            let (trimmed, truncated) = trim_headers(&merged);
            request.response = Some(ResponsePayload {
                mime_type: json_string_field(resp, "mimeType").to_owned(),
                headers: trimmed,
            });
            request.headers_truncated |= truncated;
            // ExtraInfo already carries the wire status when it arrived first; the renderer may report 200 for a 304.
            if request_status_code(&request.info).is_none()
                && let Some(status) = resp.get("status").and_then(Value::as_u64)
            {
                set_status_code(&mut request.info, status);
            }
            if !obj
                .get("hasExtraInfo")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                request.wire = WireFlags {
                    request: true,
                    response: true,
                };
            }
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on(
            "Network.responseReceivedExtraInfo",
            move |event, session_id| {
                let Some(obj) = event.as_object() else {
                    return;
                };
                let key = request_key(session_id, json_string_field(obj, "requestId"));
                let wire = WireResponse {
                    headers: parse_headers(obj.get("headers")),
                    status_code: obj.get("statusCode").and_then(Value::as_u64).unwrap_or(0),
                };
                let mut state = inner.state.lock().unwrap();
                if let Some(hop_id) = hop_without_wire_response(&state, &key) {
                    state.apply_response_info(&hop_id, &wire);
                } else {
                    state.extra.entry(key).or_default().response = Some(wire);
                }
            },
        ));
    }

    // WebSockets never emit requestWillBeSent; their handshake is the whole request lifecycle.
    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.webSocketCreated", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let req_id = json_string_field(obj, "requestId");
            let key = request_key(session_id, req_id);
            inner.state.lock().unwrap().begin(
                key,
                session_id.map(str::to_owned),
                req_id.to_owned(),
                None,
                now_epoch_secs(),
                json_string_field(obj, "url").to_owned(),
                "GET".to_owned(),
                ResourceType::Websocket,
                RequestPayload {
                    headers: Vec::new(),
                    post_data: None,
                    has_post_data: false,
                },
            );
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on(
            "Network.webSocketWillSendHandshakeRequest",
            move |event, session_id| {
                let Some(obj) = event.as_object() else {
                    return;
                };
                let key = request_key(session_id, json_string_field(obj, "requestId"));
                let timestamp = json_f64_field(obj, "timestamp");
                let wall_time = json_f64_field(obj, "wallTime");
                let headers = parse_headers(obj.get("request").and_then(|r| r.get("headers")));
                let mut state = inner.state.lock().unwrap();
                let Some(id) = state.latest_id(&key) else {
                    return;
                };
                if let Some(req) = state.requests.get_mut(&id) {
                    req.started = Some(timestamp);
                    set_timestamp_ms(&mut req.info, wall_time * 1000.0);
                }
                state.apply_request_headers(&id, &headers);
            },
        ));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on(
            "Network.webSocketHandshakeResponseReceived",
            move |event, session_id| {
                let Some(obj) = event.as_object() else {
                    return;
                };
                let key = request_key(session_id, json_string_field(obj, "requestId"));
                let Some(resp) = obj.get("response").and_then(Value::as_object) else {
                    return;
                };
                let wire = WireResponse {
                    headers: parse_headers(resp.get("headers")),
                    status_code: resp.get("status").and_then(Value::as_u64).unwrap_or(0),
                };
                let timestamp = json_f64_field(obj, "timestamp");
                let mut state = inner.state.lock().unwrap();
                let Some(id) = state.latest_id(&key) else {
                    return;
                };
                state.apply_response_info(&id, &wire);
                state.finish(&key, timestamp, None);
            },
        ));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.webSocketFrameError", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let key = request_key(session_id, json_string_field(obj, "requestId"));
            let timestamp = json_f64_field(obj, "timestamp");
            let error = json_string_field(obj, "errorMessage");
            inner.state.lock().unwrap().finish(&key, timestamp, Some(error));
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.webSocketClosed", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let key = request_key(session_id, json_string_field(obj, "requestId"));
            let timestamp = json_f64_field(obj, "timestamp");
            let mut state = inner.state.lock().unwrap();
            let is_pending = state
                .latest_id(&key)
                .and_then(|id| state.requests.get(&id))
                .is_some_and(|req| matches!(req.info, NetworkRequest::Pending { .. }));
            if is_pending {
                state.finish(&key, timestamp, Some("Closed before the handshake completed"));
            }
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.loadingFinished", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let key = request_key(session_id, json_string_field(obj, "requestId"));
            let timestamp = json_f64_field(obj, "timestamp");
            inner.state.lock().unwrap().finish(&key, timestamp, None);
        }));
    }

    {
        let inner = Arc::clone(&inner);
        unsubs.push(cdp.on("Network.loadingFailed", move |event, session_id| {
            let Some(obj) = event.as_object() else {
                return;
            };
            let key = request_key(session_id, json_string_field(obj, "requestId"));
            let timestamp = json_f64_field(obj, "timestamp");
            let error_text = json_string_field(obj, "errorText");
            inner
                .state
                .lock()
                .unwrap()
                .finish(&key, timestamp, Some(error_text));
        }));
    }

    *inner.unsubscribers.lock().unwrap() = unsubs;

    Diagnostics { inner }
}

impl Diagnostics {
    /// Clears retained console messages, network requests, redirect hops, and drop counters.
    pub fn clear(&self) {
        let mut state = self.inner.state.lock().unwrap();
        state.messages.clear();
        state.request_order.clear();
        state.requests.clear();
        state.hops.clear();
        state.extra.clear();
        state.dropped_messages = 0;
        state.dropped_requests = 0;
    }

    /// Enables CDP `Runtime`, `Log`, and `Network` domains with bounded buffer sizes.
    pub async fn enable(&self, session_id: Option<&str>) -> Result<()> {
        self.inner
            .cdp
            .send("Runtime.enable", json!({}), session_id)
            .await?;
        self.inner
            .cdp
            .send("Log.enable", json!({}), session_id)
            .await?;
        self.inner
            .cdp
            .send(
                "Network.enable",
                json!({
                    "maxTotalBufferSize": 5 * 1024 * 1024,
                    "maxResourceBufferSize": 1024 * 1024,
                    "maxPostDataSize": 20_000,
                }),
                session_id,
            )
            .await?;
        Ok(())
    }

    /// Returns bounded console messages at or above `input.level` (defaulting to `info`).
    pub fn console(&self, input: &ConsoleQuery) -> ConsoleResult {
        let state = self.inner.state.lock().unwrap();
        let min_rank = level_rank(input.level.unwrap_or(ConsoleLevel::Info));
        let matching: Vec<ConsoleEntry> = state
            .messages
            .iter()
            .filter(|entry| level_rank(entry.level) >= min_rank)
            .cloned()
            .collect();
        let result = bounded(&matching, input.limit.unwrap_or(100));

        ConsoleResult {
            truncated: matching.len() > result.len(),
            messages: result,
            dropped: state.dropped_messages,
        }
    }

    /// Lists retained network requests matching optional URL substring and resource type filters.
    pub fn list(&self, input: &NetworkListQuery) -> NetworkListResult {
        let state = self.inner.state.lock().unwrap();
        let url_filter = input.url_contains.as_deref().filter(|s| !s.is_empty());
        let matching: Vec<NetworkRequest> = state
            .request_order
            .iter()
            .filter_map(|id| state.requests.get(id))
            .map(|entry| &entry.info)
            .filter(|req| {
                url_filter.is_none_or(|needle| request_url(req).contains(needle))
                    && input
                        .resource_type
                        .is_none_or(|rt| rt == request_resource_type(req))
            })
            .cloned()
            .collect();
        let result = bounded(&matching, input.limit.unwrap_or(100));

        NetworkListResult {
            truncated: matching.len() > result.len(),
            requests: result,
            dropped: state.dropped_requests,
        }
    }

    /// Returns the summary [`NetworkRequest`] for a retained request `id`.
    pub fn info(&self, id: &str) -> Result<NetworkRequest> {
        let state = self.inner.state.lock().unwrap();
        let Some(request) = state.requests.get(id) else {
            bail!(
                "Request is no longer retained. Call browser.network.list({{tabID}}) and use a current request id. Do not reload or resend it just to inspect it."
            );
        };
        Ok(request.info.clone())
    }

    /// Inspects one retained request including redacted headers and optional bounded bodies.
    pub async fn get(&self, input: &NetworkGetQuery) -> Result<NetworkGetResult> {
        let snapshot = {
            let state = self.inner.state.lock().unwrap();
            let Some(request) = state.requests.get(&input.id) else {
                bail!(
                    "Request ID is no longer retained in this tab or belongs to another tab. Call browser.network.list({{tabID}}) and copy a current id into browser.network.get with the same tabID. Do not reload or resend a request just to inspect it."
                );
            };
            request.clone()
        };

        let max = input.max_body_chars.unwrap_or(20_000);
        let include_body = input.include_body.unwrap_or(false);

        let request_body = if !include_body {
            Body::NotRequested
        } else if let Some(ref post_data) = snapshot.request.post_data {
            Body::Text {
                text: slice_chars(post_data, max),
                truncated: snapshot.post_data_truncated || post_data.chars().count() > max,
            }
        } else if snapshot.request.has_post_data {
            Body::Unavailable {
                reason: UnavailableReason::NotCaptured,
            }
        } else {
            Body::Empty
        };

        let response_body = if !include_body {
            Body::NotRequested
        } else if matches!(snapshot.info, NetworkRequest::Pending { .. }) {
            Body::Pending
        } else if snapshot.redirected
            || snapshot.response.is_none()
            || request_resource_type(&snapshot.info) == ResourceType::Websocket
        {
            Body::Unavailable {
                reason: UnavailableReason::NotCaptured,
            }
        } else {
            let mime_type = snapshot
                .response
                .as_ref()
                .map(|r| r.mime_type.as_str())
                .unwrap_or("");
            if !TEXT_MIME_RE.is_match(mime_type) {
                Body::Unavailable {
                    reason: UnavailableReason::Binary,
                }
            } else {
                let body_res = self
                    .inner
                    .cdp
                    .send(
                        "Network.getResponseBody",
                        json!({ "requestId": snapshot.native_id }),
                        snapshot.session_id.as_deref(),
                    )
                    .await;
                match body_res {
                    Err(_) => Body::Unavailable {
                        reason: UnavailableReason::BackendUnavailable,
                    },
                    Ok(body_val) => {
                        let raw_body = body_val
                            .get("body")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let base64_encoded = body_val
                            .get("base64Encoded")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let value = if base64_encoded {
                            base64_to_bytes(raw_body)
                                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                                .unwrap_or_default()
                        } else {
                            raw_body.to_owned()
                        };
                        if value.is_empty() {
                            Body::Empty
                        } else {
                            Body::Text {
                                text: slice_chars(&value, max),
                                truncated: value.chars().count() > max,
                            }
                        }
                    }
                }
            }
        };

        let response_headers = snapshot
            .response
            .as_ref()
            .map(|r| header_entries(&r.headers))
            .unwrap_or_default();

        Ok(NetworkGetResult {
            request: snapshot.info,
            request_headers: header_entries(&snapshot.request.headers),
            response_headers,
            headers_truncated: snapshot.headers_truncated,
            request_body,
            response_body,
        })
    }

    /// Detaches all CDP listeners registered by this diagnostics instance.
    pub fn dispose(&self) {
        let unsubs = std::mem::take(&mut *self.inner.unsubscribers.lock().unwrap());
        for unsub in unsubs {
            unsub();
        }
    }

    #[cfg(test)]
    fn request_ids(&self) -> Vec<String> {
        let state = self.inner.state.lock().unwrap();
        state
            .request_order
            .iter()
            .filter_map(|id| state.requests.get(id))
            .map(|entry| request_id(&entry.info).to_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::browser::cdp::{
        BoxFuture, CdpDebugger, CdpMessageHandler, CdpWebContents, create_cdp,
    };
    use crate::gui_extensions::browser::errors::ErrorLike;
    use crate::util::base64::bytes_to_base64;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    struct TestDebugger {
        attached: AtomicBool,
        commands: Mutex<Vec<(String, Value, Option<String>)>>,
        body_responses: Mutex<HashMap<String, Value>>,
        handlers: Mutex<Vec<(u64, CdpMessageHandler)>>,
        next_id: AtomicU64,
    }

    impl TestDebugger {
        fn new() -> Self {
            Self {
                attached: AtomicBool::new(true),
                commands: Mutex::new(Vec::new()),
                body_responses: Mutex::new(HashMap::new()),
                handlers: Mutex::new(Vec::new()),
                next_id: AtomicU64::new(1),
            }
        }

        fn emit(&self, name: &str, params: Value, session_id: Option<&str>) {
            let list: Vec<CdpMessageHandler> = self
                .handlers
                .lock()
                .unwrap()
                .iter()
                .map(|(_, h)| Arc::clone(h))
                .collect();
            for h in list {
                h(name, &params, session_id);
            }
        }
    }

    impl CdpDebugger for TestDebugger {
        fn is_attached(&self) -> bool {
            self.attached.load(Ordering::SeqCst)
        }

        fn attach(&self, _protocol_version: &str) -> std::result::Result<(), ErrorLike> {
            self.attached.store(true, Ordering::SeqCst);
            Ok(())
        }

        fn send_command(
            &self,
            method: &str,
            params: Value,
            session_id: Option<&str>,
        ) -> BoxFuture<std::result::Result<Value, ErrorLike>> {
            self.commands.lock().unwrap().push((
                method.to_owned(),
                params.clone(),
                session_id.map(str::to_owned),
            ));
            let body = if method == "Network.getResponseBody" {
                let req_id = params
                    .get("requestId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                self.body_responses.lock().unwrap().get(req_id).cloned()
            } else {
                Some(json!({}))
            };
            Box::pin(async move {
                body.ok_or_else(|| ErrorLike::from("No resource with given identifier found"))
            })
        }

        fn on_message(&self, handler: CdpMessageHandler) -> CdpUnsubscribe {
            let id = self.next_id.fetch_add(1, Ordering::SeqCst);
            self.handlers.lock().unwrap().push((id, handler));
            Box::new(|| {})
        }
    }

    struct TestContents {
        debugger: TestDebugger,
    }

    impl CdpWebContents for TestContents {
        fn is_destroyed(&self) -> bool {
            false
        }

        fn debugger(&self) -> &dyn CdpDebugger {
            &self.debugger
        }
    }

    #[tokio::test]
    async fn enables_domains_and_captures_console_log_and_exception_entries() {
        let contents = Arc::new(TestContents {
            debugger: TestDebugger::new(),
        });
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);
        let diag = create_diagnostics(cdp);

        diag.enable(None).await.expect("enable succeeds");
        {
            let cmds = contents.debugger.commands.lock().unwrap();
            assert_eq!(cmds[0].0, "Runtime.enable");
            assert_eq!(cmds[1].0, "Log.enable");
            assert_eq!(cmds[2].0, "Network.enable");
            assert_eq!(cmds[2].1["maxPostDataSize"], json!(20_000));
        }

        contents.debugger.emit(
            "Runtime.consoleAPICalled",
            json!({
                "type": "debug",
                "timestamp": 100.0,
                "args": [{ "value": "dbg" }, { "value": 42 }],
                "stackTrace": { "callFrames": [{ "url": "https://app.test/a.js", "lineNumber": 9, "columnNumber": 3 }] }
            }),
            None,
        );
        contents.debugger.emit(
            "Log.entryAdded",
            json!({
                "entry": {
                    "level": "warning",
                    "text": "CSP blocked",
                    "timestamp": 200.0,
                    "url": "https://app.test/",
                    "lineNumber": 4
                }
            }),
            None,
        );
        contents.debugger.emit(
            "Runtime.exceptionThrown",
            json!({
                "timestamp": 300.0,
                "exceptionDetails": {
                    "text": "Uncaught",
                    "url": "https://app.test/b.js",
                    "lineNumber": 1,
                    "columnNumber": 2,
                    "exception": { "description": "TypeError: boom" }
                }
            }),
            None,
        );

        let all = diag.console(&ConsoleQuery {
            level: Some(ConsoleLevel::Debug),
            limit: None,
        });
        assert_eq!(all.messages.len(), 3);
        assert_eq!(all.messages[0].text, "dbg 42");
        assert_eq!(all.messages[0].source.as_ref().unwrap().line, 10);
        assert_eq!(all.messages[0].source.as_ref().unwrap().column, 4);
        assert_eq!(all.messages[1].level, ConsoleLevel::Warning);
        assert_eq!(all.messages[1].source.as_ref().unwrap().line, 5);
        assert_eq!(all.messages[2].text, "TypeError: boom");

        // Default level ("info") filters out debug entries.
        let info = diag.console(&ConsoleQuery::default());
        assert_eq!(info.messages.len(), 2);
    }

    #[tokio::test]
    async fn redacts_sensitive_headers_tracks_redirect_hops_and_decodes_bodies() {
        let contents = Arc::new(TestContents {
            debugger: TestDebugger::new(),
        });
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);
        let diag = create_diagnostics(cdp);

        // First hop
        contents.debugger.emit(
            "Network.requestWillBeSent",
            json!({
                "requestId": "req-1",
                "timestamp": 10.0,
                "wallTime": 1_700_000_000.0,
                "type": "Fetch",
                "request": {
                    "url": "https://api.example/start",
                    "method": "POST",
                    "headers": { "Authorization": "Bearer secret", "X-Custom": "1" },
                    "hasPostData": true,
                    "postData": "{\"hello\":\"world\"}"
                }
            }),
            None,
        );
        // ExtraInfo for first hop arrives after redirect starts.
        contents.debugger.emit(
            "Network.requestWillBeSent",
            json!({
                "requestId": "req-1",
                "timestamp": 10.2,
                "wallTime": 1_700_000_000.2,
                "type": "Fetch",
                "redirectHasExtraInfo": true,
                "redirectResponse": {
                    "status": 302,
                    "mimeType": "text/plain",
                    "headers": { "Location": "https://api.example/final" }
                },
                "request": {
                    "url": "https://api.example/final",
                    "method": "GET",
                    "headers": { "Cookie": "sid=abc" },
                    "hasPostData": false
                }
            }),
            None,
        );
        // Response ExtraInfo for first hop (redirect) then second hop.
        contents.debugger.emit(
            "Network.responseReceivedExtraInfo",
            json!({
                "requestId": "req-1",
                "statusCode": 302,
                "headers": { "Set-Cookie": "a=b" }
            }),
            None,
        );
        contents.debugger.emit(
            "Network.responseReceived",
            json!({
                "requestId": "req-1",
                "hasExtraInfo": true,
                "response": {
                    "status": 200,
                    "mimeType": "application/json; charset=utf-8",
                    "headers": { "Content-Type": "application/json" }
                }
            }),
            None,
        );
        contents.debugger.emit(
            "Network.responseReceivedExtraInfo",
            json!({
                "requestId": "req-1",
                "statusCode": 304,
                "headers": { "ETag": "\"v1\"" }
            }),
            None,
        );
        contents.debugger.emit(
            "Network.loadingFinished",
            json!({ "requestId": "req-1", "timestamp": 10.5 }),
            None,
        );

        contents.debugger.body_responses.lock().unwrap().insert(
            "req-1".to_owned(),
            json!({ "body": bytes_to_base64(b"{\"ok\":true}"), "base64Encoded": true }),
        );

        let ids = diag.request_ids();
        assert_eq!(ids.len(), 2);

        // First hop: redirected => responseBody unavailable(notCaptured), Authorization & Set-Cookie redacted.
        let first = diag
            .get(&NetworkGetQuery {
                id: ids[0].clone(),
                include_body: Some(true),
                max_body_chars: None,
            })
            .await
            .unwrap();
        assert!(
            first
                .request_headers
                .iter()
                .any(|h| h.name == "authorization" && h.value == "<redacted>")
        );
        assert!(
            first
                .response_headers
                .iter()
                .any(|h| h.name == "set-cookie" && h.value == "<redacted>")
        );
        assert_eq!(
            first.request_body,
            Body::Text {
                text: "{\"hello\":\"world\"}".to_owned(),
                truncated: false
            }
        );
        assert_eq!(
            first.response_body,
            Body::Unavailable {
                reason: UnavailableReason::NotCaptured
            }
        );

        // Second hop: decodes base64 JSON response body; Cookie redacted.
        let second = diag
            .get(&NetworkGetQuery {
                id: ids[1].clone(),
                include_body: Some(true),
                max_body_chars: Some(5),
            })
            .await
            .unwrap();
        assert!(
            second
                .request_headers
                .iter()
                .any(|h| h.name == "cookie" && h.value == "<redacted>")
        );
        assert_eq!(
            second.response_body,
            Body::Text {
                text: "{\"ok\"".to_owned(),
                truncated: true
            }
        );

        // WebSocket lifecycle: closes while pending -> failed.
        contents.debugger.emit(
            "Network.webSocketCreated",
            json!({ "requestId": "ws-1", "url": "wss://example.com/ws" }),
            None,
        );
        contents.debugger.emit(
            "Network.webSocketClosed",
            json!({ "requestId": "ws-1", "timestamp": 20.0 }),
            None,
        );
        let ws_list = diag.list(&NetworkListQuery {
            url_contains: None,
            resource_type: Some(ResourceType::Websocket),
            limit: None,
        });
        assert_eq!(ws_list.requests.len(), 1);
        assert!(matches!(
            ws_list.requests[0],
            NetworkRequest::Failed { ref failure, .. } if failure == "Closed before the handshake completed"
        ));

        // Clear resets state and unknown ID returns recovery guidance.
        diag.clear();
        assert!(diag.info(&ids[0]).is_err());
        assert!(
            diag.get(&NetworkGetQuery {
                id: ids[0].clone(),
                include_body: None,
                max_body_chars: None
            })
            .await
            .is_err()
        );
    }

    #[test]
    fn evicts_oldest_entries_beyond_500_cap_and_counts_drops() {
        let contents = Arc::new(TestContents {
            debugger: TestDebugger::new(),
        });
        let cdp = create_cdp(Arc::clone(&contents) as Arc<dyn CdpWebContents>);
        let diag = create_diagnostics(cdp);

        for i in 0..505 {
            contents.debugger.emit(
                "Log.entryAdded",
                json!({ "entry": { "level": "info", "text": format!("msg-{i}"), "timestamp": i as f64 } }),
                None,
            );
            contents.debugger.emit(
                "Network.requestWillBeSent",
                json!({
                    "requestId": format!("r-{i}"),
                    "timestamp": i as f64,
                    "wallTime": i as f64,
                    "type": "XHR",
                    "request": { "url": format!("https://example.com/{i}"), "method": "GET", "headers": {} }
                }),
                None,
            );
        }

        let console = diag.console(&ConsoleQuery {
            level: None,
            limit: Some(500),
        });
        assert_eq!(console.dropped, 5);
        assert_eq!(console.messages.len(), 500);
        assert_eq!(console.messages[0].text, "msg-5");

        let net = diag.list(&NetworkListQuery {
            url_contains: None,
            resource_type: None,
            limit: Some(500),
        });
        assert_eq!(net.dropped, 5);
        assert_eq!(net.requests.len(), 500);
        assert_eq!(request_url(&net.requests[0]), "https://example.com/5");
    }
}
