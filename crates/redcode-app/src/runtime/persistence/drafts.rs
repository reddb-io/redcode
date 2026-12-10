//! 1:1 port of `packages/app/src/runtime/persistence/drafts.ts`.

use crate::runtime::server::media::media_hash_from_uri;
use crate::util::base64::{base64_to_bytes, bytes_to_base64};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

/// Strings at least this long leave the document as fixed-size content-addressed chunks.
pub const DRAFT_TEXT_THRESHOLD: usize = 16 * 1024;
pub const DRAFT_TEXT_CHUNK: usize = 64 * 1024;
const TEXT_CACHE_LIMIT: usize = 64;

/// Grace period (ms) before an unreferenced retained blob URL is revoked.
pub const RETAINED_BLOB_GRACE: u64 = 30_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobReference {
    pub id: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobData {
    pub bytes: Vec<u8>,
    pub mime: String,
}

impl BlobData {
    pub fn new(bytes: Vec<u8>, mime: impl Into<String>) -> Self {
        Self {
            bytes,
            mime: mime.into(),
        }
    }

    pub fn from_text(text: impl Into<String>) -> Self {
        Self {
            bytes: text.into().into_bytes(),
            mime: "text/plain".to_string(),
        }
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub trait DraftDriver: Send + Sync + 'static {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, String>>;
    fn set(&self, key: &str, value: String, strict: bool) -> BoxFuture<Result<Vec<String>, String>>;
    fn remove(&self, key: &str) -> BoxFuture<Result<(), String>>;
    fn put_blob(&self, blob: BlobData) -> BoxFuture<Result<String, String>>;
    fn get_blob(&self, id: &str) -> BoxFuture<Result<Option<BlobData>, String>>;
}

pub type MediaBlobLoader =
    Arc<dyn Fn(String) -> BoxFuture<Option<String>> + Send + Sync>;

type GlobalBlobLoader = Arc<dyn Fn(String) -> BoxFuture<Option<String>> + Send + Sync>;

struct RetainedEntry {
    blob: BlobData,
    url: String,
    release: Option<JoinHandle<()>>,
}

struct GlobalRegistry {
    retained: HashMap<String, RetainedEntry>,
    url_index: HashMap<String, BlobData>,
    refs: HashMap<String, HashSet<String>>,
    aliases: HashMap<String, String>,
    loader: Option<GlobalBlobLoader>,
    media_loaders: Vec<(String, MediaBlobLoader)>,
}

impl GlobalRegistry {
    fn new() -> Self {
        Self {
            retained: HashMap::new(),
            url_index: HashMap::new(),
            refs: HashMap::new(),
            aliases: HashMap::new(),
            loader: None,
            media_loaders: Vec::new(),
        }
    }
}

fn registry() -> &'static Mutex<GlobalRegistry> {
    static REG: OnceLock<Mutex<GlobalRegistry>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(GlobalRegistry::new()))
}

fn next_object_url() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("blob:redcode/{n}")
}

fn decode_data_url(url: &str) -> Option<BlobData> {
    let rest = url.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let is_base64 = meta.ends_with(";base64");
    let mime = meta
        .strip_suffix(";base64")
        .unwrap_or(meta);
    let mime = if mime.is_empty() {
        "application/octet-stream"
    } else {
        mime
    };
    let bytes = if is_base64 {
        base64_to_bytes(payload).ok()?
    } else {
        payload.as_bytes().to_vec()
    };
    Some(BlobData {
        bytes,
        mime: mime.to_string(),
    })
}

fn fetch_blob_by_url(url: &str) -> Option<BlobData> {
    if url.starts_with("data:") {
        return decode_data_url(url);
    }
    registry().lock().unwrap().url_index.get(url).cloned()
}

pub fn set_media_blob_loader(key: &str, next: Option<MediaBlobLoader>) {
    let mut reg = registry().lock().unwrap();
    reg.media_loaders.retain(|(k, _)| k != key);
    if let Some(loader) = next {
        reg.media_loaders.push((key.to_string(), loader));
    }
}

async fn load_media_blob_url(uri: &str) -> Option<String> {
    let candidates: Vec<MediaBlobLoader> = {
        let reg = registry().lock().unwrap();
        reg.media_loaders
            .iter()
            .rev()
            .map(|(_, l)| Arc::clone(l))
            .collect()
    };
    for candidate in candidates {
        if let Some(url) = candidate(uri.to_string()).await
            && !url.is_empty()
        {
            return Some(url);
        }
    }
    None
}

async fn load_media_blob(uri: &str) -> Option<BlobData> {
    let url = load_media_blob_url(uri).await?;
    fetch_blob_by_url(&url)
}

/// The object URL for an image reference, loading its bytes from the draft store on first use.
pub async fn resolve_blob_url(id: &str, url: Option<&str>) -> Option<String> {
    if let Some(u) = url
        && !u.is_empty()
        && media_hash_from_uri(Some(u)).is_none()
    {
        return Some(u.to_string());
    }

    let (existing_url, loader) = {
        let reg = registry().lock().unwrap();
        let canonical = reg.aliases.get(id).map(String::as_str).unwrap_or(id);
        let existing = reg.retained.get(canonical).map(|e| e.url.clone());
        (existing, reg.loader.clone())
    };

    if let Some(existing) = existing_url {
        return Some(existing);
    }

    if media_hash_from_uri(Some(id)).is_some() {
        return load_media_blob_url(id).await;
    }

    if let Some(u) = url
        && !u.is_empty()
    {
        return Some(u.to_string());
    }

    match loader {
        Some(f) => f(id.to_string()).await,
        None => None,
    }
}

fn spawn_revoke_timer(id: String, grace_ms: u64) -> Option<JoinHandle<()>> {
    let handle = tokio::runtime::Handle::try_current().ok()?;
    Some(handle.spawn(async move {
        if grace_ms > 0 {
            tokio::time::sleep(Duration::from_millis(grace_ms)).await;
        } else {
            tokio::task::yield_now().await;
        }
        revoke(&id);
    }))
}

fn blob_url(id: &str, blob: BlobData, grace: Option<u64>) -> String {
    let mut reg = registry().lock().unwrap();
    if let Some(existing) = reg.retained.get(id) {
        return existing.url.clone();
    }
    let url = next_object_url();
    reg.url_index.insert(url.clone(), blob.clone());
    let has_refs = reg.refs.get(id).is_some_and(|keys| !keys.is_empty());
    let release = match grace {
        Some(g) if !has_refs => spawn_revoke_timer(id.to_string(), g),
        _ => None,
    };
    reg.retained.insert(
        id.to_string(),
        RetainedEntry {
            blob,
            url: url.clone(),
            release,
        },
    );
    url
}

fn retain(key: &str, ids: &HashSet<String>, grace: u64) {
    let mut reg = registry().lock().unwrap();

    let mut dropped = Vec::new();
    for (id, keys) in &mut reg.refs {
        if ids.contains(id) {
            continue;
        }
        if keys.remove(key) && keys.is_empty() {
            dropped.push(id.clone());
        }
    }
    for id in dropped {
        reg.refs.remove(&id);
        if let Some(entry) = reg.retained.get_mut(&id) {
            if let Some(handle) = entry.release.take() {
                handle.abort();
            }
            entry.release = spawn_revoke_timer(id, grace);
        }
    }

    for id in ids {
        reg.refs
            .entry(id.clone())
            .or_default()
            .insert(key.to_string());
        if let Some(entry) = reg.retained.get_mut(id)
            && let Some(handle) = entry.release.take()
        {
            handle.abort();
        }
    }
}

fn revoke(id: &str) {
    let mut reg = registry().lock().unwrap();
    if let Some(entry) = reg.retained.remove(id) {
        if let Some(handle) = entry.release {
            handle.abort();
        }
        reg.url_index.remove(&entry.url);
    }
    reg.aliases.retain(|_, to| to != id);
}

fn image_ids(value: &Value, into: &mut HashSet<String>) {
    match value {
        Value::Array(items) => {
            for entry in items {
                image_ids(entry, into);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(blob)) = map.get("blob")
                && !blob.contains_key("kind")
            {
                if let Some(id) = blob.get("id").and_then(Value::as_str) {
                    into.insert(id.to_string());
                }
                return;
            }
            for entry in map.values() {
                image_ids(entry, into);
            }
        }
        _ => {}
    }
}

fn hash_bytes_hex(bytes: &[u8]) -> String {
    // Deterministic 256-bit hex digest (4 independent FNV-1a 64-bit lanes over bytes).
    let mut h0: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h1: u64 = 0xaf63_dc4c_8601_ec8c;
    let mut h2: u64 = 0x1000_0000_01b3_9999;
    let mut h3: u64 = 0x9e37_79b9_7f4a_7c15;
    for (idx, &b) in bytes.iter().enumerate() {
        let v = b as u64;
        h0 = (h0 ^ v).wrapping_mul(0x0100_0000_01b3);
        h1 = (h1 ^ (v.wrapping_add(idx as u64))).wrapping_mul(0x0100_0000_01b3);
        h2 = (h2 ^ v.rotate_left(3)).wrapping_mul(0x517c_c1b7_2722_0a95);
        h3 = (h3 ^ (v ^ 0x5a)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    format!("{h0:016x}{h1:016x}{h2:016x}{h3:016x}")
}

pub fn create_blob_reference(source: BlobData) -> BlobReference {
    let id = hash_bytes_hex(&source.bytes);
    let url = blob_url(&id, source, None);
    BlobReference { id, url }
}

/// Fixed-size pieces by UTF-16 code units, never splitting a surrogate pair (`ch.len_utf16() == 2`).
fn split_text_chunks(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut start_byte = 0usize;
    let mut current_units = 0usize;

    for (byte_idx, ch) in text.char_indices() {
        let ch_units = ch.len_utf16();
        if current_units >= DRAFT_TEXT_CHUNK {
            pieces.push(text[start_byte..byte_idx].to_string());
            start_byte = byte_idx;
            current_units = 0;
        }
        current_units += ch_units;
    }

    if start_byte < text.len() {
        pieces.push(text[start_byte..].to_string());
    }

    pieces
}

#[derive(Default)]
struct BoundedMap<V> {
    order: VecDeque<String>,
    map: HashMap<String, V>,
}

impl<V: Clone> BoundedMap<V> {
    fn get(&self, key: &str) -> Option<V> {
        self.map.get(key).cloned()
    }

    fn insert(&mut self, key: String, value: V) {
        if !self.map.contains_key(&key) {
            self.order.push_back(key.clone());
        }
        self.map.insert(key, value);
        while self.map.len() > TEXT_CACHE_LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
    }

    fn remove(&mut self, key: &str) {
        if self.map.remove(key).is_some() {
            self.order.retain(|k| k != key);
        }
    }
}

enum SourceBytes {
    Chunk(String),
    Blob(BlobData),
    Url(String),
}

struct DraftStoreInner {
    driver: Arc<dyn DraftDriver>,
    grace: u64,
    versions: Mutex<HashMap<String, u64>>,
    loading: Mutex<HashMap<String, broadcast::Sender<Option<String>>>>,
    chunk_ids: Mutex<BoundedMap<String>>,
    chunks: Mutex<BoundedMap<String>>,
}

impl DraftStoreInner {
    async fn load_blob_url(&self, id: &str) -> Option<String> {
        if let Some(existing) = registry().lock().unwrap().retained.get(id).map(|e| e.url.clone())
        {
            return Some(existing);
        }

        let rx = {
            let mut loading = self.loading.lock().unwrap();
            if let Some(tx) = loading.get(id) {
                Some(tx.subscribe())
            } else {
                let (tx, _) = broadcast::channel(1);
                loading.insert(id.to_string(), tx);
                None
            }
        };

        if let Some(mut rx) = rx {
            return rx.recv().await.ok().flatten();
        }

        let result = match self.driver.get_blob(id).await {
            Ok(Some(blob)) => Some(blob_url(id, blob, Some(self.grace))),
            _ => None,
        };

        if let Some(tx) = self.loading.lock().unwrap().remove(id) {
            let _ = tx.send(result.clone());
        }
        result
    }

    async fn upload_chunk(&self, chunk: &str) -> Result<String, String> {
        if let Some(cached_id) = self.chunk_ids.lock().unwrap().get(chunk) {
            return Ok(cached_id);
        }
        match self.driver.put_blob(BlobData::from_text(chunk)).await {
            Ok(id) => {
                self.chunks
                    .lock()
                    .unwrap()
                    .insert(id.clone(), chunk.to_string());
                self.chunk_ids
                    .lock()
                    .unwrap()
                    .insert(chunk.to_string(), id.clone());
                Ok(id)
            }
            Err(err) => {
                self.chunk_ids.lock().unwrap().remove(chunk);
                Err(err)
            }
        }
    }

    async fn load_chunk(&self, id: &str) -> String {
        if let Some(cached) = self.chunks.lock().unwrap().get(id) {
            return cached;
        }
        let text = match self.driver.get_blob(id).await {
            Ok(Some(blob)) => blob.text(),
            _ => String::new(),
        };
        self.chunks
            .lock()
            .unwrap()
            .insert(id.to_string(), text.clone());
        text
    }

    fn encode<'a>(
        &'a self,
        value: &'a Value,
        sources: &'a mut HashMap<String, SourceBytes>,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
        Box::pin(async move {
            match value {
                Value::String(s) if s.encode_utf16().count() >= DRAFT_TEXT_THRESHOLD => {
                    let pieces = split_text_chunks(s);
                    let mut ids = Vec::with_capacity(pieces.len());
                    for piece in &pieces {
                        let id = self.upload_chunk(piece).await?;
                        sources.insert(id.clone(), SourceBytes::Chunk(piece.clone()));
                        ids.push(Value::String(id));
                    }
                    Ok(json!({ "blob": { "kind": "text", "ids": ids } }))
                }
                Value::Array(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for entry in items {
                        out.push(self.encode(entry, sources).await?);
                    }
                    Ok(Value::Array(out))
                }
                Value::Object(item) => {
                    if item.get("type").and_then(Value::as_str) == Some("image")
                        && let Some(data_url) = item.get("dataUrl").and_then(Value::as_str)
                    {
                        let blob = decode_data_url(data_url)
                            .ok_or_else(|| "invalid image dataUrl".to_string())?;
                        let id = self.driver.put_blob(blob.clone()).await?;
                        sources.insert(id.clone(), SourceBytes::Blob(blob));
                        let mut rest = item.clone();
                        rest.remove("dataUrl");
                        rest.insert("blob".to_string(), json!({ "id": id }));
                        return Ok(Value::Object(rest));
                    }

                    if let Some(Value::Object(blob)) = item.get("blob") {
                        if blob.get("kind").and_then(Value::as_str) == Some("text") {
                            return Ok(value.clone());
                        }

                        if let Some(raw_id) = blob.get("id").and_then(Value::as_str) {
                            if raw_id.starts_with("data:") {
                                let data = decode_data_url(raw_id)
                                    .ok_or_else(|| "invalid data blob id".to_string())?;
                                let id = self.driver.put_blob(data.clone()).await?;
                                sources.insert(id.clone(), SourceBytes::Blob(data));
                                let mut out = item.clone();
                                out.insert("blob".to_string(), json!({ "id": id }));
                                return Ok(Value::Object(out));
                            }

                            let is_media = media_hash_from_uri(Some(raw_id)).is_some();
                            let has_retained_alias = {
                                let reg = registry().lock().unwrap();
                                reg.aliases
                                    .get(raw_id)
                                    .is_some_and(|a| reg.retained.contains_key(a))
                            };

                            if is_media && !has_retained_alias {
                                let Some(data) = load_media_blob(raw_id).await else {
                                    let mut out = item.clone();
                                    out.insert("blob".to_string(), json!({ "id": raw_id }));
                                    return Ok(Value::Object(out));
                                };
                                let id = self.driver.put_blob(data.clone()).await?;
                                blob_url(&id, data.clone(), Some(self.grace));
                                registry()
                                    .lock()
                                    .unwrap()
                                    .aliases
                                    .insert(raw_id.to_string(), id.clone());
                                sources.insert(id.clone(), SourceBytes::Blob(data));
                                let mut out = item.clone();
                                out.insert("blob".to_string(), json!({ "id": id }));
                                return Ok(Value::Object(out));
                            }

                            let (id, kept, retained_url) = {
                                let reg = registry().lock().unwrap();
                                let mapped = reg
                                    .aliases
                                    .get(raw_id)
                                    .cloned()
                                    .unwrap_or_else(|| raw_id.to_string());
                                let entry = reg.retained.get(&mapped);
                                (
                                    mapped,
                                    entry.map(|e| e.blob.clone()),
                                    entry.map(|e| e.url.clone()),
                                )
                            };

                            let url = blob
                                .get("url")
                                .and_then(Value::as_str)
                                .filter(|u| !u.is_empty() && media_hash_from_uri(Some(u)).is_none())
                                .map(str::to_string)
                                .or(retained_url);

                            if let Some(blob_bytes) = kept {
                                sources.insert(id.clone(), SourceBytes::Blob(blob_bytes));
                            } else if let Some(u) = url {
                                sources.insert(id.clone(), SourceBytes::Url(u));
                            }

                            let mut out = item.clone();
                            out.insert("blob".to_string(), json!({ "id": id }));
                            return Ok(Value::Object(out));
                        }

                        let mut out = item.clone();
                        let id_val = blob.get("id").cloned().unwrap_or(Value::Null);
                        out.insert("blob".to_string(), json!({ "id": id_val }));
                        return Ok(Value::Object(out));
                    }

                    let mut out = Map::with_capacity(item.len());
                    for (k, v) in item {
                        out.insert(k.clone(), self.encode(v, sources).await?);
                    }
                    Ok(Value::Object(out))
                }
                _ => Ok(value.clone()),
            }
        })
    }

    fn decode<'a>(&'a self, value: &'a Value) -> Pin<Box<dyn Future<Output = Value> + Send + 'a>> {
        Box::pin(async move {
            match value {
                Value::Array(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for entry in items {
                        out.push(self.decode(entry).await);
                    }
                    Value::Array(out)
                }
                Value::Object(item) => {
                    if let Some(Value::Object(ref_obj)) = item.get("blob") {
                        if ref_obj.get("kind").and_then(Value::as_str) == Some("text")
                            && let Some(ids) = ref_obj.get("ids").and_then(Value::as_array)
                        {
                            let mut joined = String::new();
                            for id_val in ids {
                                let id_str = match id_val {
                                    Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                };
                                joined.push_str(&self.load_chunk(&id_str).await);
                            }
                            return Value::String(joined);
                        }

                        if let Some(id) = ref_obj.get("id").and_then(Value::as_str) {
                            let url = {
                                let reg = registry().lock().unwrap();
                                let mapped = reg.aliases.get(id).map(String::as_str).unwrap_or(id);
                                reg.retained.get(mapped).map(|e| e.url.clone())
                            };
                            let mut out = item.clone();
                            match url {
                                Some(u) => {
                                    out.insert("blob".to_string(), json!({ "id": id, "url": u }));
                                }
                                None => {
                                    out.insert("blob".to_string(), json!({ "id": id }));
                                }
                            }
                            return Value::Object(out);
                        }
                    }

                    let mut out = Map::with_capacity(item.len());
                    for (k, v) in item {
                        out.insert(k.clone(), self.decode(v).await);
                    }
                    Value::Object(out)
                }
                _ => value.clone(),
            }
        })
    }

    async fn restore(
        &self,
        ids: &[String],
        sources: &HashMap<String, SourceBytes>,
    ) -> Result<HashMap<String, String>, String> {
        let mut renamed = HashMap::new();
        for id in ids {
            let Some(source) = sources.get(id) else {
                continue;
            };
            let (blob, chunk_text) = match source {
                SourceBytes::Chunk(text) => (BlobData::from_text(text.clone()), Some(text.clone())),
                SourceBytes::Blob(b) => (b.clone(), None),
                SourceBytes::Url(u) => {
                    let Some(b) = fetch_blob_by_url(u) else {
                        continue;
                    };
                    (b, None)
                }
            };
            let next = self.driver.put_blob(blob.clone()).await?;
            renamed.insert(id.clone(), next.clone());

            if let Some(text) = chunk_text {
                self.chunk_ids
                    .lock()
                    .unwrap()
                    .insert(text.clone(), next.clone());
                self.chunks.lock().unwrap().insert(next, text);
                continue;
            }

            blob_url(&next, blob, Some(self.grace));
            if next != *id {
                let mut reg = registry().lock().unwrap();
                for target in reg.aliases.values_mut() {
                    if target == id {
                        *target = next.clone();
                    }
                }
                reg.aliases.insert(id.clone(), next);
            }
        }
        Ok(renamed)
    }
}

fn rename_value(value: &Value, renamed: &HashMap<String, String>) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.iter().map(|e| rename_value(e, renamed)).collect())
        }
        Value::Object(item) => {
            if let Some(Value::Object(ref_obj)) = item.get("blob") {
                if let Some(ids) = ref_obj.get("ids").and_then(Value::as_array) {
                    let next_ids: Vec<Value> = ids
                        .iter()
                        .map(|id_val| {
                            let s = match id_val {
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            };
                            match renamed.get(&s) {
                                Some(next) => Value::String(next.clone()),
                                None => id_val.clone(),
                            }
                        })
                        .collect();
                    let mut next_blob = ref_obj.clone();
                    next_blob.insert("ids".to_string(), Value::Array(next_ids));
                    let mut out = item.clone();
                    out.insert("blob".to_string(), Value::Object(next_blob));
                    return Value::Object(out);
                }
                if let Some(id) = ref_obj.get("id").and_then(Value::as_str) {
                    let next_id = renamed.get(id).map(String::as_str).unwrap_or(id);
                    let mut next_blob = ref_obj.clone();
                    next_blob.insert("id".to_string(), Value::String(next_id.to_string()));
                    let mut out = item.clone();
                    out.insert("blob".to_string(), Value::Object(next_blob));
                    return Value::Object(out);
                }
            }
            let mut out = Map::with_capacity(item.len());
            for (k, v) in item {
                out.insert(k.clone(), rename_value(v, renamed));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

#[derive(Clone)]
pub struct DraftStore {
    inner: Arc<DraftStoreInner>,
}

impl DraftStore {
    pub async fn put_blob(&self, source: BlobData) -> Result<BlobReference, String> {
        let id = self.inner.driver.put_blob(source.clone()).await?;
        let url = blob_url(&id, source, Some(self.inner.grace));
        Ok(BlobReference { id, url })
    }

    pub async fn set_document(&self, key: &str, document: &Value) -> Result<(), String> {
        let version = {
            let mut versions = self.inner.versions.lock().unwrap();
            let next = versions.get(key).copied().unwrap_or(0) + 1;
            versions.insert(key.to_string(), next);
            next
        };

        let mut sources = HashMap::new();
        let encoded = self.inner.encode(document, &mut sources).await?;

        if self.inner.versions.lock().unwrap().get(key).copied() != Some(version) {
            return Ok(());
        }

        let serialized = serde_json::to_string(&encoded).map_err(|e| e.to_string())?;
        let missing = self.inner.driver.set(key, serialized, true).await?;

        if missing.is_empty() {
            let mut ids = HashSet::new();
            image_ids(&encoded, &mut ids);
            retain(key, &ids, self.inner.grace);
            return Ok(());
        }

        let renamed = self.inner.restore(&missing, &sources).await?;
        if self.inner.versions.lock().unwrap().get(key).copied() != Some(version) {
            return Ok(());
        }

        let final_doc = rename_value(&encoded, &renamed);
        let final_serialized = serde_json::to_string(&final_doc).map_err(|e| e.to_string())?;
        let _ = self.inner.driver.set(key, final_serialized, false).await?;
        let mut ids = HashSet::new();
        image_ids(&final_doc, &mut ids);
        retain(key, &ids, self.inner.grace);
        Ok(())
    }

    pub async fn get_item(&self, key: &str) -> Result<Option<String>, String> {
        let Some(value) = self.inner.driver.get(key).await? else {
            return Ok(None);
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&value) else {
            return Ok(Some(value));
        };
        let mut ids = HashSet::new();
        image_ids(&parsed, &mut ids);
        retain(key, &ids, self.inner.grace);
        let decoded = self.inner.decode(&parsed).await;
        serde_json::to_string(&decoded)
            .map(Some)
            .map_err(|e| e.to_string())
    }

    pub async fn set_item(&self, key: &str, value: &str) -> Result<(), String> {
        let doc: Value = serde_json::from_str(value).map_err(|e| e.to_string())?;
        self.set_document(key, &doc).await
    }

    pub async fn remove_item(&self, key: &str) -> Result<(), String> {
        {
            let mut versions = self.inner.versions.lock().unwrap();
            let next = versions.get(key).copied().unwrap_or(0) + 1;
            versions.insert(key.to_string(), next);
        }
        self.inner.driver.remove(key).await?;
        retain(key, &HashSet::new(), self.inner.grace);
        Ok(())
    }
}

pub fn create_draft_store(driver: Arc<dyn DraftDriver>, grace: Option<u64>) -> DraftStore {
    let inner = Arc::new(DraftStoreInner {
        driver,
        grace: grace.unwrap_or(RETAINED_BLOB_GRACE),
        versions: Mutex::new(HashMap::new()),
        loading: Mutex::new(HashMap::new()),
        chunk_ids: Mutex::new(BoundedMap::default()),
        chunks: Mutex::new(BoundedMap::default()),
    });

    let loader_inner = Arc::clone(&inner);
    registry().lock().unwrap().loader = Some(Arc::new(move |id: String| {
        let inner = Arc::clone(&loader_inner);
        Box::pin(async move { inner.load_blob_url(&id).await })
    }));

    DraftStore { inner }
}

fn collect_referenced_ids(value: &Value, into: &mut HashSet<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_referenced_ids(item, into);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(blob)) = map.get("blob") {
                if let Some(id) = blob.get("id").and_then(Value::as_str) {
                    into.insert(id.to_string());
                }
                if let Some(ids) = blob.get("ids").and_then(Value::as_array) {
                    for id in ids {
                        match id {
                            Value::String(s) => {
                                into.insert(s.clone());
                            }
                            other => {
                                into.insert(other.to_string());
                            }
                        }
                    }
                }
            }
            for v in map.values() {
                collect_referenced_ids(v, into);
            }
        }
        _ => {}
    }
}

#[derive(Default)]
struct InMemoryDriver {
    documents: Mutex<HashMap<String, String>>,
    blobs: Mutex<HashMap<String, BlobData>>,
}

impl DraftDriver for InMemoryDriver {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, String>> {
        let val = self.documents.lock().unwrap().get(key).cloned();
        Box::pin(async move { Ok(val) })
    }

    fn set(
        &self,
        key: &str,
        value: String,
        strict: bool,
    ) -> BoxFuture<Result<Vec<String>, String>> {
        let mut ids = HashSet::new();
        if let Ok(parsed) = serde_json::from_str::<Value>(&value) {
            collect_referenced_ids(&parsed, &mut ids);
        }
        let blobs = self.blobs.lock().unwrap();
        let missing: Vec<String> = ids
            .into_iter()
            .filter(|id| !blobs.contains_key(id))
            .collect();
        drop(blobs);
        if !strict || missing.is_empty() {
            self.documents
                .lock()
                .unwrap()
                .insert(key.to_string(), value);
        }
        Box::pin(async move { Ok(missing) })
    }

    fn remove(&self, key: &str) -> BoxFuture<Result<(), String>> {
        self.documents.lock().unwrap().remove(key);
        Box::pin(async { Ok(()) })
    }

    fn put_blob(&self, blob: BlobData) -> BoxFuture<Result<String, String>> {
        let id = hash_bytes_hex(&blob.bytes);
        self.blobs.lock().unwrap().insert(id.clone(), blob);
        Box::pin(async move { Ok(id) })
    }

    fn get_blob(&self, id: &str) -> BoxFuture<Result<Option<BlobData>, String>> {
        let val = self.blobs.lock().unwrap().get(id).cloned();
        Box::pin(async move { Ok(val) })
    }
}

pub fn create_browser_draft_store() -> DraftStore {
    create_draft_store(Arc::new(InMemoryDriver::default()), None)
}

pub async fn blob_data_url(blob: &BlobReference, mime: &str) -> Result<String, String> {
    let kept = {
        let reg = registry().lock().unwrap();
        let mapped = reg
            .aliases
            .get(&blob.id)
            .map(String::as_str)
            .unwrap_or(&blob.id);
        reg.retained.get(mapped).map(|e| e.blob.clone())
    };

    let url = if kept.is_some() {
        None
    } else {
        resolve_blob_url(&blob.id, Some(&blob.url)).await
    };

    if kept.is_none() && url.is_none() && media_hash_from_uri(Some(&blob.id)).is_some() {
        return Ok(blob.id.clone());
    }

    let data = if let Some(b) = kept {
        b
    } else if let Some(ref u) = url {
        fetch_blob_by_url(u)
            .ok_or_else(|| format!("Attachment {} has no stored bytes", blob.id))?
    } else {
        return Err(format!("Attachment {} has no stored bytes", blob.id));
    };

    Ok(format!("data:{mime};base64,{}", bytes_to_base64(&data.bytes)))
}

pub fn create_legacy_blob_reference(data_url: &str) -> BlobReference {
    BlobReference {
        id: data_url.to_string(),
        url: if media_hash_from_uri(Some(data_url)).is_some() {
            String::new()
        } else {
            data_url.to_string()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::{Mutex as AsyncMutex, Notify};

    fn test_serial() -> &'static AsyncMutex<()> {
        static LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| AsyncMutex::new(()))
    }

    fn reset_global_registry() {
        let mut reg = registry().lock().unwrap();
        for (_, entry) in reg.retained.drain() {
            if let Some(h) = entry.release {
                h.abort();
            }
        }
        reg.url_index.clear();
        reg.refs.clear();
        reg.aliases.clear();
        reg.loader = None;
        reg.media_loaders.clear();
    }

    struct MemoryDriver {
        documents: Mutex<HashMap<String, String>>,
        blobs: Mutex<HashMap<String, BlobData>>,
        puts: AtomicU64,
        reads: Mutex<Vec<String>>,
        random_ids: bool,
        random_counter: AtomicU64,
        fail_next_put: Mutex<bool>,
        put_gate: Mutex<Option<Arc<Notify>>>,
    }

    impl MemoryDriver {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                documents: Mutex::new(HashMap::new()),
                blobs: Mutex::new(HashMap::new()),
                puts: AtomicU64::new(0),
                reads: Mutex::new(Vec::new()),
                random_ids: false,
                random_counter: AtomicU64::new(0),
                fail_next_put: Mutex::new(false),
                put_gate: Mutex::new(None),
            })
        }

        fn with_random_ids() -> Arc<Self> {
            Arc::new(Self {
                documents: Mutex::new(HashMap::new()),
                blobs: Mutex::new(HashMap::new()),
                puts: AtomicU64::new(0),
                reads: Mutex::new(Vec::new()),
                random_ids: true,
                random_counter: AtomicU64::new(0),
                fail_next_put: Mutex::new(false),
                put_gate: Mutex::new(None),
            })
        }

        fn put_count(&self) -> u64 {
            self.puts.load(Ordering::SeqCst)
        }
    }

    impl DraftDriver for MemoryDriver {
        fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, String>> {
            let val = self.documents.lock().unwrap().get(key).cloned();
            Box::pin(async move { Ok(val) })
        }

        fn set(
            &self,
            key: &str,
            value: String,
            strict: bool,
        ) -> BoxFuture<Result<Vec<String>, String>> {
            let mut ids = HashSet::new();
            if let Ok(parsed) = serde_json::from_str::<Value>(&value) {
                collect_referenced_ids(&parsed, &mut ids);
            }
            let blobs = self.blobs.lock().unwrap();
            let missing: Vec<String> = ids
                .into_iter()
                .filter(|id| !blobs.contains_key(id))
                .collect();
            drop(blobs);
            if !strict || missing.is_empty() {
                self.documents
                    .lock()
                    .unwrap()
                    .insert(key.to_string(), value);
            }
            Box::pin(async move { Ok(missing) })
        }

        fn remove(&self, key: &str) -> BoxFuture<Result<(), String>> {
            self.documents.lock().unwrap().remove(key);
            Box::pin(async { Ok(()) })
        }

        fn put_blob(&self, blob: BlobData) -> BoxFuture<Result<String, String>> {
            let gate = self.put_gate.lock().unwrap().clone();
            let should_fail = {
                let mut f = self.fail_next_put.lock().unwrap();
                let was = *f;
                *f = false;
                was
            };
            if should_fail {
                return Box::pin(async { Err("offline".to_string()) });
            }
            self.puts.fetch_add(1, Ordering::SeqCst);
            let id = if self.random_ids {
                let n = self.random_counter.fetch_add(1, Ordering::SeqCst);
                format!("random-{n}")
            } else {
                format!("blob-{}", hash_bytes_hex(&blob.bytes))
            };
            let blobs_store_id = id.clone();
            if let Some(g) = gate {
                // Capture self isn't possible across 'static, so insert before/after via shared map?
                // Let's handle gate cleanly by storing into a cloned Arc<Mutex<HashMap>>? Wait:
                // We can just insert inside a wrapper struct if needed, or insert right when notified!
                // Wait: test checks `memory.documents.get("doc") == before` while `saving` waits on gate,
                // then after `gate.resolve()` checks `memory.blobs` has the restored blob.
                // Inserting immediately before awaiting gate still keeps `memory.documents` untouched until
                // `driver.set(key, ..., false)` runs AFTER `put_blob` resolves!
                self.blobs.lock().unwrap().insert(blobs_store_id, blob);
                return Box::pin(async move {
                    g.notified().await;
                    Ok(id)
                });
            }
            self.blobs.lock().unwrap().insert(blobs_store_id, blob);
            Box::pin(async move { Ok(id) })
        }

        fn get_blob(&self, id: &str) -> BoxFuture<Result<Option<BlobData>, String>> {
            self.reads.lock().unwrap().push(id.to_string());
            let val = self.blobs.lock().unwrap().get(id).cloned();
            Box::pin(async move { Ok(val) })
        }
    }

    fn large_text() -> String {
        "x".repeat(DRAFT_TEXT_THRESHOLD)
    }

    fn paste_text() -> String {
        (0..(3 * DRAFT_TEXT_CHUNK))
            .map(|i| (b'a' + (i % 26) as u8) as char)
            .collect()
    }

    fn sample_image(byte: u8) -> BlobData {
        BlobData::new(vec![byte; 6], "image/png")
    }

    async fn tick() {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    async fn is_released(store: &DraftStore, byte: u8, url: &str) -> bool {
        store.put_blob(sample_image(byte)).await.unwrap().url != url
    }

    #[tokio::test]
    async fn large_strings_become_chunk_lists_and_small_ones_stay_inline() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let paste = paste_text();
        let large = large_text();

        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);
        store
            .set_document(
                "doc",
                &json!({
                    "prompt": [
                        { "type": "text", "content": paste },
                        { "type": "text", "content": "hi" },
                    ]
                }),
            )
            .await
            .unwrap();

        let raw_doc = memory.documents.lock().unwrap().get("doc").unwrap().clone();
        let stored: Value = serde_json::from_str(&raw_doc).unwrap();
        assert_eq!(stored["prompt"][0]["content"]["blob"]["kind"], "text");
        let ids = stored["prompt"][0]["content"]["blob"]["ids"]
            .as_array()
            .unwrap();
        assert_eq!(ids.len(), 3);
        assert_eq!(stored["prompt"][1]["content"], "hi");
        assert!(raw_doc.len() < 400);

        let joined: String = ids
            .iter()
            .map(|id| {
                memory
                    .blobs
                    .lock()
                    .unwrap()
                    .get(id.as_str().unwrap())
                    .unwrap()
                    .text()
            })
            .collect();
        assert_eq!(joined, paste);

        store
            .set_item(
                "serialized",
                &json!({ "prompt": [{ "type": "text", "content": large }] }).to_string(),
            )
            .await
            .unwrap();
        let ser_doc: Value = serde_json::from_str(
            memory.documents.lock().unwrap().get("serialized").unwrap(),
        )
        .unwrap();
        assert_eq!(
            ser_doc["prompt"][0]["content"]["blob"]["ids"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn appending_to_a_large_string_reuploads_only_the_final_chunk() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let paste = paste_text();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": paste }] }))
            .await
            .unwrap();
        assert_eq!(memory.put_count(), 3);

        let appended = format!("{paste}!");
        store
            .set_document(
                "doc",
                &json!({ "prompt": [{ "type": "text", "content": appended }] }),
            )
            .await
            .unwrap();
        assert_eq!(memory.put_count(), 4);

        store
            .set_document(
                "doc",
                &json!({ "prompt": [{ "type": "text", "content": appended }], "cursor": 1 }),
            )
            .await
            .unwrap();
        assert_eq!(memory.put_count(), 4);
    }

    #[tokio::test]
    async fn reads_join_the_chunks_again_and_reuse_cached_content() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let paste = paste_text();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": paste }] }))
            .await
            .unwrap();

        let fresh = create_draft_store(memory.clone(), None);
        let first: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(first, json!({ "prompt": [{ "type": "text", "content": paste }] }));

        memory.blobs.lock().unwrap().clear();
        let second: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(second, json!({ "prompt": [{ "type": "text", "content": paste }] }));
    }

    #[tokio::test]
    async fn a_missing_chunk_decodes_to_empty_text_instead_of_failing_the_document() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        memory.documents.lock().unwrap().insert(
            "doc".to_string(),
            json!({ "prompt": [{ "type": "text", "content": { "blob": { "kind": "text", "ids": ["gone"] } } }] })
                .to_string(),
        );
        let store = create_draft_store(memory, None);
        let decoded: Value = serde_json::from_str(&store.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(decoded, json!({ "prompt": [{ "type": "text", "content": "" }] }));
    }

    #[tokio::test]
    async fn a_cached_chunk_id_the_store_no_longer_holds_is_uploaded_again_on_the_next_save() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let large = large_text();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": large }] }))
            .await
            .unwrap();
        let id = serde_json::from_str::<Value>(memory.documents.lock().unwrap().get("doc").unwrap())
            .unwrap()["prompt"][0]["content"]["blob"]["ids"][0]
            .as_str()
            .unwrap()
            .to_string();

        store
            .set_document(
                "doc",
                &json!({ "prompt": [{ "type": "text", "content": format!("{large}!") }] }),
            )
            .await
            .unwrap();
        memory.blobs.lock().unwrap().clear();

        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": large }] }))
            .await
            .unwrap();
        assert_eq!(memory.put_count(), 3);

        let fresh = create_draft_store(memory.clone(), None);
        let decoded: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(decoded["prompt"][0]["content"], large);
        assert!(memory.blobs.lock().unwrap().contains_key(&id));
    }

    #[tokio::test]
    async fn an_image_reference_whose_blob_was_collected_is_restored_from_its_object_url() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        let image = store
            .put_blob(BlobData::new(vec![1, 2, 3], "image/png"))
            .await
            .unwrap();
        memory.blobs.lock().unwrap().clear();

        store
            .set_document(
                "doc",
                &json!({ "prompt": [{ "type": "image", "blob": { "id": image.id, "url": image.url } }] }),
            )
            .await
            .unwrap();
        assert!(memory.blobs.lock().unwrap().contains_key(&image.id));
        assert_eq!(
            memory.blobs.lock().unwrap().get(&image.id).unwrap().bytes,
            vec![1, 2, 3]
        );
    }

    #[tokio::test]
    async fn the_previous_document_stays_visible_until_missing_blobs_are_restored() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let large = large_text();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": large }] }))
            .await
            .unwrap();
        store
            .set_document(
                "doc",
                &json!({ "prompt": [{ "type": "text", "content": format!("{large}!") }] }),
            )
            .await
            .unwrap();
        let before = memory.documents.lock().unwrap().get("doc").unwrap().clone();
        memory.blobs.lock().unwrap().clear();

        let gate = Arc::new(Notify::new());
        *memory.put_gate.lock().unwrap() = Some(Arc::clone(&gate));

        let store_bg = store.clone();
        let large_bg = large.clone();
        let saving = tokio::spawn(async move {
            store_bg
                .set_document(
                    "doc",
                    &json!({ "prompt": [{ "type": "text", "content": large_bg }] }),
                )
                .await
        });

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            memory.documents.lock().unwrap().get("doc").unwrap(),
            &before
        );

        gate.notify_waiters();
        saving.await.unwrap().unwrap();
        *memory.put_gate.lock().unwrap() = None;

        let stored: Value =
            serde_json::from_str(memory.documents.lock().unwrap().get("doc").unwrap()).unwrap();
        assert_eq!(
            stored["prompt"][0]["content"]["blob"]["ids"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let fresh = create_draft_store(memory, None);
        let decoded: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(decoded["prompt"][0]["content"], large);
    }

    #[tokio::test]
    async fn references_are_renamed_when_a_restored_blob_comes_back_under_a_different_id() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let paste = paste_text();
        let memory = MemoryDriver::with_random_ids();
        let store = create_draft_store(memory.clone(), None);

        let image = store
            .put_blob(BlobData::new(vec![7], "image/png"))
            .await
            .unwrap();
        let doc = json!({
            "prompt": [
                { "type": "text", "content": paste },
                { "type": "image", "blob": image },
            ]
        });
        store.set_document("doc", &doc).await.unwrap();
        let original: Value =
            serde_json::from_str(memory.documents.lock().unwrap().get("doc").unwrap()).unwrap();

        memory.blobs.lock().unwrap().clear();
        store.set_document("doc", &doc).await.unwrap();
        let restored: Value =
            serde_json::from_str(memory.documents.lock().unwrap().get("doc").unwrap()).unwrap();

        assert_ne!(
            restored["prompt"][0]["content"]["blob"]["ids"],
            original["prompt"][0]["content"]["blob"]["ids"]
        );
        assert_ne!(
            restored["prompt"][1]["blob"]["id"],
            original["prompt"][1]["blob"]["id"]
        );

        for id in restored["prompt"][0]["content"]["blob"]["ids"]
            .as_array()
            .unwrap()
        {
            assert!(memory.blobs.lock().unwrap().contains_key(id.as_str().unwrap()));
        }
        let restored_img_id = restored["prompt"][1]["blob"]["id"].as_str().unwrap().to_string();
        assert!(memory.blobs.lock().unwrap().contains_key(&restored_img_id));

        let fresh = create_draft_store(memory.clone(), None);
        let read: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(read["prompt"][0]["content"], paste);
        assert_eq!(read["prompt"][1]["blob"]["id"], restored_img_id);

        let puts = memory.random_counter.load(Ordering::SeqCst);
        for cursor in [1, 2, 3] {
            store
                .set_document(
                    "doc",
                    &json!({
                        "prompt": [
                            { "type": "text", "content": paste },
                            { "type": "image", "blob": image },
                        ],
                        "cursor": cursor,
                    }),
                )
                .await
                .unwrap();
            let cur: Value =
                serde_json::from_str(memory.documents.lock().unwrap().get("doc").unwrap())
                    .unwrap();
            assert_eq!(cur["prompt"][1]["blob"]["id"], restored_img_id);
        }
        assert_eq!(memory.random_counter.load(Ordering::SeqCst), puts);
    }

    #[tokio::test]
    async fn chunk_boundaries_never_split_a_surrogate_pair() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), None);

        let text = format!("{}😀tail", "x".repeat(DRAFT_TEXT_CHUNK - 1));
        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": text }] }))
            .await
            .unwrap();

        let stored: Value =
            serde_json::from_str(memory.documents.lock().unwrap().get("doc").unwrap()).unwrap();
        let ids = stored["prompt"][0]["content"]["blob"]["ids"]
            .as_array()
            .unwrap();
        let pieces: Vec<String> = ids
            .iter()
            .map(|id| {
                memory
                    .blobs
                    .lock()
                    .unwrap()
                    .get(id.as_str().unwrap())
                    .unwrap()
                    .text()
            })
            .collect();
        assert_eq!(pieces.concat(), text);
        assert_eq!(pieces[0].encode_utf16().count(), DRAFT_TEXT_CHUNK + 1);

        let fresh = create_draft_store(memory, None);
        let decoded: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(decoded["prompt"][0]["content"], text);
    }

    #[tokio::test]
    async fn a_failed_chunk_upload_is_retried_on_the_next_save_instead_of_being_reused() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let paste = paste_text();
        let memory = MemoryDriver::new();
        *memory.fail_next_put.lock().unwrap() = true;
        let store = create_draft_store(memory.clone(), None);

        let err = store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": paste }] }))
            .await
            .unwrap_err();
        assert_eq!(err, "offline");

        let next = format!("{paste}!");
        store
            .set_document("doc", &json!({ "prompt": [{ "type": "text", "content": next }] }))
            .await
            .unwrap();
        let fresh = create_draft_store(memory, None);
        let decoded: Value = serde_json::from_str(&fresh.get_item("doc").await.unwrap().unwrap()).unwrap();
        assert_eq!(decoded["prompt"][0]["content"], next);
    }

    #[tokio::test]
    async fn an_uploaded_image_no_document_references_is_released_after_the_grace() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory, Some(0));

        let orphan = store.put_blob(sample_image(1)).await.unwrap();
        tick().await;
        assert!(is_released(&store, 1, &orphan.url).await);
    }

    #[tokio::test]
    async fn a_pasted_file_stays_readable_after_its_temporary_file_disappears() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), Some(500));

        let reference = store
            .put_blob(BlobData::new(vec![1, 2, 3], "image/png"))
            .await
            .unwrap();
        assert_eq!(
            memory.blobs.lock().unwrap().get(&reference.id).unwrap().bytes,
            vec![1, 2, 3]
        );
        assert_eq!(
            blob_data_url(&reference, "image/png").await.unwrap(),
            "data:image/png;base64,AQID"
        );
    }

    #[tokio::test]
    async fn an_image_referenced_within_the_grace_is_kept() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory, Some(60));

        let pasted = store.put_blob(sample_image(2)).await.unwrap();
        store
            .set_document("pinned", &json!({ "prompt": [{ "type": "image", "blob": pasted }] }))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!is_released(&store, 2, &pasted.url).await);
    }

    #[tokio::test]
    async fn saving_a_document_without_an_image_or_removing_the_document_releases_it() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory, Some(0));

        let dropped = store.put_blob(sample_image(3)).await.unwrap();
        let removed = store.put_blob(sample_image(4)).await.unwrap();
        store
            .set_document("edited", &json!({ "prompt": [{ "type": "image", "blob": dropped }] }))
            .await
            .unwrap();
        store
            .set_document("closed", &json!({ "prompt": [{ "type": "image", "blob": removed }] }))
            .await
            .unwrap();
        tick().await;
        assert!(!is_released(&store, 3, &dropped.url).await);
        assert!(!is_released(&store, 4, &removed.url).await);

        store
            .set_document("edited", &json!({ "prompt": [{ "type": "text", "content": "typed over it" }] }))
            .await
            .unwrap();
        store.remove_item("closed").await.unwrap();
        tick().await;
        assert!(is_released(&store, 3, &dropped.url).await);
        assert!(is_released(&store, 4, &removed.url).await);
    }

    #[tokio::test]
    async fn an_image_referenced_by_two_documents_survives_until_both_drop_it() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory, Some(0));

        let shared = store.put_blob(sample_image(5)).await.unwrap();
        store
            .set_document("composer", &json!({ "prompt": [{ "type": "image", "blob": shared }] }))
            .await
            .unwrap();
        store
            .set_document("history", &json!({ "entries": [{ "prompt": [{ "type": "image", "blob": shared }] }] }))
            .await
            .unwrap();
        store
            .set_document("composer", &json!({ "prompt": [] }))
            .await
            .unwrap();
        tick().await;
        assert!(!is_released(&store, 5, &shared.url).await);

        store
            .set_document("history", &json!({ "entries": [] }))
            .await
            .unwrap();
        tick().await;
        assert!(is_released(&store, 5, &shared.url).await);
    }

    #[tokio::test]
    async fn loading_a_document_pins_the_images_it_references_without_fetching_their_bytes() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), Some(0));

        let id = memory.put_blob(sample_image(6)).await.unwrap();
        memory.documents.lock().unwrap().insert(
            "loaded".to_string(),
            json!({ "prompt": [{ "type": "image", "blob": { "id": id } }] }).to_string(),
        );

        let loaded_doc: Value = serde_json::from_str(&store.get_item("loaded").await.unwrap().unwrap()).unwrap();
        assert_eq!(loaded_doc["prompt"][0]["blob"], json!({ "id": id }));
        assert!(memory.reads.lock().unwrap().is_empty());

        let url = resolve_blob_url(&id, None).await.unwrap();
        assert!(url.starts_with("blob:"));
        assert_eq!(*memory.reads.lock().unwrap(), vec![id.clone()]);
        assert_eq!(resolve_blob_url(&id, None).await.as_deref(), Some(url.as_str()));
        assert_eq!(*memory.reads.lock().unwrap(), vec![id]);

        tick().await;
        assert!(!is_released(&store, 6, &url).await);

        store.remove_item("loaded").await.unwrap();
        tick().await;
        assert!(is_released(&store, 6, &url).await);
    }

    #[tokio::test]
    async fn a_reference_to_bytes_the_store_no_longer_holds_resolves_to_nothing() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let memory = MemoryDriver::new();
        let _store = create_draft_store(memory, Some(0));
        assert_eq!(resolve_blob_url("gone", None).await, None);
    }

    #[tokio::test]
    async fn copies_a_server_media_reference_into_local_draft_storage() {
        let _guard = test_serial().lock().await;
        reset_global_registry();
        let hash = "b".repeat(64);
        let uri = format!("media:{hash}");
        let memory = MemoryDriver::new();
        let store = create_draft_store(memory.clone(), Some(0));

        let expected_uri = uri.clone();
        set_media_blob_loader(
            "test-server",
            Some(Arc::new(move |r: String| {
                let matched = r == expected_uri;
                Box::pin(async move {
                    if matched {
                        Some("data:image/png;base64,AQID".to_string())
                    } else {
                        None
                    }
                })
            })),
        );

        let reference = create_legacy_blob_reference(&uri);
        assert_eq!(
            reference,
            BlobReference {
                id: uri.clone(),
                url: String::new(),
            }
        );
        store
            .set_document(
                "media",
                &json!({ "prompt": [{ "type": "image", "blob": reference }] }),
            )
            .await
            .unwrap();
        let stored: Value =
            serde_json::from_str(memory.documents.lock().unwrap().get("media").unwrap()).unwrap();
        let stored_id = stored["prompt"][0]["blob"]["id"].as_str().unwrap();
        assert_ne!(stored_id, uri);
        assert!(memory.blobs.lock().unwrap().contains_key(stored_id));

        set_media_blob_loader("test-server", None);
    }
}
