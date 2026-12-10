//! 1:1 port of `packages/app/src/runtime/persistence/storage.ts`.

use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::scope::{ScopedKey, ServerScope};
use crate::util::encode::checksum;
use crate::workspaces::path_key::path_key;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};

pub const GLOBAL_STORAGE: &str = "opencode.global.dat";
pub const WINDOW_STORAGE: &str = "opencode.window";
pub const LOCAL_PREFIX: &str = "opencode.";

pub const CACHE_MAX_ENTRIES: usize = 500;
pub const CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;

pub const DRAFT_PERSISTED_KEYS: [&str; 4] = ["prompt", "comments", "file-view", "layout"];

pub fn draft_persisted_keys() -> &'static [&'static str] {
    &DRAFT_PERSISTED_KEYS
}

pub type PickPart = Arc<dyn Fn(&Value) -> Option<Value> + Send + Sync>;

#[derive(Clone)]
pub struct CopyFrom {
    pub key: String,
    pub storage: Option<String>,
    pub pick: Option<PickPart>,
}

impl std::fmt::Debug for CopyFrom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CopyFrom")
            .field("key", &self.key)
            .field("storage", &self.storage)
            .field("pick", &self.pick.as_ref().map(|_| "<fn>"))
            .finish()
    }
}

impl PartialEq for CopyFrom {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.storage == other.storage
            && self.pick.is_some() == other.pick.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersistScope {
    Window,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersistTarget {
    pub draft: bool,
    pub sync: bool,
    pub storage: Option<String>,
    pub scope: Option<PersistScope>,
    pub workspace_storage_aliases: Option<Vec<String>>,
    pub previous_key: Option<String>,
    pub copy_from: Option<Vec<CopyFrom>>,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageError {
    pub name: Option<String>,
    pub code: Option<u32>,
    pub message: Option<String>,
}

impl StorageError {
    pub fn quota(message: impl Into<String>) -> Self {
        Self {
            name: Some("QuotaExceededError".to_owned()),
            code: Some(22),
            message: Some(message.into()),
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Self {
            name: Some("StorageError".to_owned()),
            code: None,
            message: Some(message.into()),
        }
    }
}

pub fn is_quota_error(error: &StorageError) -> bool {
    if let Some(ref name) = error.name
        && (matches!(
            name.as_str(),
            "QuotaExceededError" | "NS_ERROR_DOM_QUOTA_REACHED" | "QUOTA_EXCEEDED_ERR"
        ) || name.to_ascii_lowercase().contains("quota"))
    {
        return true;
    }
    if matches!(error.code, Some(22 | 1014)) {
        return true;
    }
    error
        .message
        .as_deref()
        .is_some_and(|m| m.to_ascii_lowercase().contains("quota"))
}

/// Host synchronous key-value store (mirrors browser `Storage` / `localStorage`).
pub trait KvStorage: Send + Sync {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn key(&self, index: usize) -> Option<String>;
    fn get_item(&self, key: &str) -> Result<Option<String>, StorageError>;
    fn set_item(&self, key: &str, value: &str) -> Result<(), StorageError>;
    fn remove_item(&self, key: &str) -> Result<(), StorageError>;
}

/// In-memory `KvStorage` implementation suitable for tests and fallback runtimes.
#[derive(Default)]
pub struct MemoryKvStorage {
    entries: Mutex<HashMap<String, String>>,
    max_total_chars: Option<usize>,
}

impl MemoryKvStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_quota(max_total_chars: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_total_chars: Some(max_total_chars),
        }
    }

    pub fn get_raw(&self, key: &str) -> Option<String> {
        self.entries.lock().unwrap().get(key).cloned()
    }

    pub fn set_raw(&self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.lock().unwrap().insert(key.into(), value.into());
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }
}

impl KvStorage for MemoryKvStorage {
    fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    fn key(&self, index: usize) -> Option<String> {
        self.entries.lock().unwrap().keys().nth(index).cloned()
    }

    fn get_item(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self.entries.lock().unwrap().get(key).cloned())
    }

    fn set_item(&self, key: &str, value: &str) -> Result<(), StorageError> {
        let mut map = self.entries.lock().unwrap();
        if let Some(limit) = self.max_total_chars {
            let current: usize = map
                .iter()
                .filter(|(k, _)| k.as_str() != key)
                .map(|(_, v)| v.len())
                .sum();
            if current + value.len() > limit {
                return Err(StorageError::quota("Quota exceeded"));
            }
        }
        map.insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn remove_item(&self, key: &str) -> Result<(), StorageError> {
        self.entries.lock().unwrap().remove(key);
        Ok(())
    }
}

/// Simplified sync storage trait mirroring `@solid-primitives/storage` `SyncStorage`.
pub trait SyncStorage: Send + Sync {
    fn get_item(&self, key: &str) -> Option<String>;
    fn set_item(&self, key: &str, value: &str);
    fn remove_item(&self, key: &str);
}

#[derive(Default)]
struct CacheState {
    entries: VecDeque<(String, String, usize)>,
    total_bytes: usize,
    fallback: HashSet<String>,
}

impl CacheState {
    fn delete(&mut self, key: &str) {
        if let Some(pos) = self.entries.iter().position(|(k, _, _)| k == key)
            && let Some((_, _, bytes)) = self.entries.remove(pos)
        {
            self.total_bytes = self.total_bytes.saturating_sub(bytes);
        }
    }

    fn prune(&mut self) {
        while self.entries.len() > CACHE_MAX_ENTRIES || self.total_bytes > CACHE_MAX_BYTES {
            let Some((_, _, bytes)) = self.entries.pop_front() else {
                break;
            };
            self.total_bytes = self.total_bytes.saturating_sub(bytes);
        }
    }

    fn set(&mut self, key: &str, value: &str) {
        let bytes = value.encode_utf16().count() * 2;
        if bytes > CACHE_MAX_BYTES {
            self.delete(key);
            return;
        }
        self.delete(key);
        self.entries
            .push_back((key.to_owned(), value.to_owned(), bytes));
        self.total_bytes += bytes;
        self.prune();
    }

    fn get(&mut self, key: &str) -> Option<String> {
        let pos = self.entries.iter().position(|(k, _, _)| k == key)?;
        let entry = self.entries.remove(pos)?;
        let val = entry.1.clone();
        self.entries.push_back(entry);
        Some(val)
    }
}

static CACHE: LazyLock<Mutex<CacheState>> = LazyLock::new(|| Mutex::new(CacheState::default()));

fn evict_for_quota(storage: &dyn KvStorage, keep: &str, value: &str) -> Result<bool, StorageError> {
    let total = storage.len();
    let mut items: Vec<(String, usize)> = Vec::new();
    for index in 0..total {
        let Some(name) = storage.key(index) else {
            continue;
        };
        if !name.starts_with(LOCAL_PREFIX) || name == keep {
            continue;
        }
        let size = storage
            .get_item(&name)
            .ok()
            .flatten()
            .map_or(0, |v| v.len());
        items.push((name, size));
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.1));

    for (key, _) in items {
        let _ = storage.remove_item(&key);
        CACHE.lock().unwrap().delete(&key);
        match storage.set_item(keep, value) {
            Ok(()) => {
                CACHE.lock().unwrap().set(keep, value);
                return Ok(true);
            }
            Err(err) if is_quota_error(&err) => continue,
            Err(err) => return Err(err),
        }
    }

    Ok(false)
}

fn write_kv(storage: &dyn KvStorage, key: &str, value: &str) -> Result<bool, StorageError> {
    match storage.set_item(key, value) {
        Ok(()) => {
            CACHE.lock().unwrap().set(key, value);
            return Ok(true);
        }
        Err(err) if is_quota_error(&err) => {}
        Err(err) => return Err(err),
    }

    let _ = storage.remove_item(key);
    CACHE.lock().unwrap().delete(key);
    match storage.set_item(key, value) {
        Ok(()) => {
            CACHE.lock().unwrap().set(key, value);
            return Ok(true);
        }
        Err(err) if is_quota_error(&err) => {}
        Err(err) => return Err(err),
    }

    evict_for_quota(storage, key, value)
}

pub struct PrefixedLocalStorage {
    storage: Arc<dyn KvStorage>,
    prefix: Option<String>,
    scope: String,
}

impl PrefixedLocalStorage {
    pub fn with_prefix(storage: Arc<dyn KvStorage>, prefix: impl Into<String>) -> Self {
        let prefix = prefix.into();
        let scope = format!("prefix:{prefix}");
        Self {
            storage,
            prefix: Some(format!("{prefix}:")),
            scope,
        }
    }

    pub fn direct(storage: Arc<dyn KvStorage>) -> Self {
        Self {
            storage,
            prefix: None,
            scope: "direct".to_owned(),
        }
    }

    fn full_key(&self, key: &str) -> String {
        match &self.prefix {
            Some(base) => format!("{base}{key}"),
            None => key.to_owned(),
        }
    }
}

impl SyncStorage for PrefixedLocalStorage {
    fn get_item(&self, key: &str) -> Option<String> {
        let name = self.full_key(key);
        let (cached, disabled) = {
            let mut cache = CACHE.lock().unwrap();
            let c = cache.get(&name);
            let d = cache.fallback.contains(&self.scope);
            (c, d)
        };
        if disabled {
            return cached;
        }
        match self.storage.get_item(&name) {
            Ok(Some(stored)) => {
                CACHE.lock().unwrap().set(&name, &stored);
                Some(stored)
            }
            Ok(None) => cached,
            Err(_) => {
                CACHE.lock().unwrap().fallback.insert(self.scope.clone());
                cached
            }
        }
    }

    fn set_item(&self, key: &str, value: &str) {
        let name = self.full_key(key);
        if CACHE.lock().unwrap().fallback.contains(&self.scope) {
            return;
        }
        match write_kv(self.storage.as_ref(), &name, value) {
            Ok(true) => {}
            Ok(false) | Err(_) => {
                CACHE.lock().unwrap().fallback.insert(self.scope.clone());
            }
        }
    }

    fn remove_item(&self, key: &str) {
        let name = self.full_key(key);
        let disabled = {
            let mut cache = CACHE.lock().unwrap();
            cache.delete(&name);
            cache.fallback.contains(&self.scope)
        };
        if disabled {
            return;
        }
        if self.storage.remove_item(&name).is_err() {
            CACHE.lock().unwrap().fallback.insert(self.scope.clone());
        }
    }
}

pub fn pick_raw(raw: Option<&str>, pick: Option<&PickPart>) -> Option<String> {
    let raw = raw?;
    let Some(pick) = pick else {
        return Some(raw.to_owned());
    };
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let picked = pick(&parsed)?;
    serde_json::to_string(&picked).ok()
}

pub fn read_current<F>(
    storage: &dyn SyncStorage,
    key: &str,
    normalize: F,
) -> Option<Option<String>>
where
    F: Fn(&str) -> Option<String>,
{
    let raw = storage.get_item(key)?;
    match normalize(&raw) {
        None => {
            storage.remove_item(key);
            Some(None)
        }
        Some(next) => {
            if raw != next {
                storage.set_item(key, &next);
            }
            Some(Some(next))
        }
    }
}

pub struct RelocationSource {
    pub storage: Arc<dyn SyncStorage>,
    pub key: Option<String>,
    pub pick: Option<PickPart>,
}

pub fn relocate_stored_value<F>(
    current: &dyn SyncStorage,
    sources: &[RelocationSource],
    key: &str,
    normalize: F,
) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    for source in sources {
        let source_key = source.key.as_deref().unwrap_or(key);
        let stored = source.storage.get_item(source_key);
        let Some(raw) = pick_raw(stored.as_deref(), source.pick.as_ref()) else {
            continue;
        };

        let Some(next) = normalize(&raw) else {
            if source.pick.is_none() {
                source.storage.remove_item(source_key);
            }
            continue;
        };

        current.set_item(key, &next);
        if current.get_item(key).as_deref() != Some(next.as_str()) {
            return None;
        }
        if source.pick.is_none() {
            source.storage.remove_item(source_key);
        }
        return Some(next);
    }

    None
}

fn sanitize_storage_fragment(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn utf16_prefix(s: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut units = 0usize;
    for ch in s.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        out.push(ch);
        units += len;
    }
    out
}

pub fn workspace_storage(dir: &str) -> String {
    let prefix = utf16_prefix(dir, 12);
    let head = sanitize_storage_fragment(if prefix.is_empty() {
        "workspace"
    } else {
        &prefix
    });
    let sum = checksum(dir).unwrap_or_else(|| "0".to_owned());
    format!("opencode.workspace.{head}.{sum}.dat")
}

pub fn draft_storage(draft_id: &str) -> String {
    let prefix = utf16_prefix(draft_id, 12);
    let head = sanitize_storage_fragment(if prefix.is_empty() {
        "draft"
    } else {
        &prefix
    });
    let sum = checksum(draft_id).unwrap_or_else(|| "0".to_owned());
    format!("opencode.draft.{head}.{sum}.dat")
}

pub fn window_storage(window_id: &str) -> String {
    let safe = sanitize_storage_fragment(if window_id.is_empty() {
        "browser"
    } else {
        window_id
    });
    format!("{WINDOW_STORAGE}.{safe}.dat")
}

pub fn workspace_storage_aliases(dir: &str) -> Option<Vec<String>> {
    let key = path_key(dir);
    let storage = workspace_storage(&key);
    let mut result = Vec::new();
    let mut seen = HashSet::new();

    let raw = workspace_storage(dir);
    if raw != storage && seen.insert(raw.clone()) {
        result.push(raw);
    }

    let bytes = key.as_bytes();
    let is_drive = bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'/';
    if is_drive {
        let backslash = workspace_storage(&key.replace('/', "\\"));
        if backslash != storage && seen.insert(backslash.clone()) {
            result.push(backslash);
        }
    }

    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

fn server_workspace_target(scope: &ServerScope, dir: &str, key: String) -> PersistTarget {
    if scope.as_str() != ServerScope::LOCAL {
        let scoped = ScopedKey::from(scope, &[path_key(dir).as_str()])
            .map(|k| k.as_str().to_owned())
            .unwrap_or_else(|_| format!("{}\0{}", scope.as_str(), path_key(dir)));
        return PersistTarget {
            storage: Some(workspace_storage(&scoped)),
            key,
            ..Default::default()
        };
    }

    PersistTarget {
        storage: Some(workspace_storage(&path_key(dir))),
        workspace_storage_aliases: workspace_storage_aliases(dir),
        key,
        ..Default::default()
    }
}

/// Namespace of target builders matching `Persist` in `storage.ts`.
pub struct Persist;

impl Persist {
    pub fn global(key: impl Into<String>) -> PersistTarget {
        PersistTarget {
            storage: Some(GLOBAL_STORAGE.to_owned()),
            key: key.into(),
            ..Default::default()
        }
    }

    pub fn window(key: impl Into<String>) -> PersistTarget {
        PersistTarget {
            scope: Some(PersistScope::Window),
            key: key.into(),
            ..Default::default()
        }
    }

    pub fn draft(draft_id: &str, key: &str) -> PersistTarget {
        PersistTarget {
            storage: Some(draft_storage(draft_id)),
            key: format!("draft:{key}"),
            ..Default::default()
        }
    }

    pub fn server_global(scope: &ServerScope, key: &str) -> PersistTarget {
        if scope.as_str() == ServerScope::LOCAL {
            return Self::global(key);
        }
        let scoped = ScopedKey::from(scope, &[key])
            .map(|k| k.as_str().to_owned())
            .unwrap_or_else(|_| format!("{}\0{key}", scope.as_str()));
        PersistTarget {
            storage: Some(GLOBAL_STORAGE.to_owned()),
            key: scoped,
            ..Default::default()
        }
    }

    pub fn workspace(dir: &str, key: &str) -> PersistTarget {
        server_workspace_target(&ServerScope::local(), dir, format!("workspace:{key}"))
    }

    pub fn server_workspace(scope: &ServerScope, dir: &str, key: &str) -> PersistTarget {
        server_workspace_target(scope, dir, format!("workspace:{key}"))
    }

    pub fn session(dir: &str, session: &str, key: &str) -> PersistTarget {
        server_workspace_target(
            &ServerScope::local(),
            dir,
            format!("session:{session}:{key}"),
        )
    }

    pub fn server_session(
        scope: &ServerScope,
        dir: &str,
        session: &str,
        key: &str,
    ) -> PersistTarget {
        server_workspace_target(scope, dir, format!("session:{session}:{key}"))
    }

    pub fn scoped(dir: &str, session: Option<&str>, key: &str) -> PersistTarget {
        match session.filter(|s| !s.is_empty()) {
            Some(s) => Self::session(dir, s, key),
            None => Self::workspace(dir, key),
        }
    }

    pub fn server_scoped(
        scope: &ServerScope,
        dir: &str,
        session: Option<&str>,
        key: &str,
    ) -> PersistTarget {
        match session.filter(|s| !s.is_empty()) {
            Some(s) => Self::server_session(scope, dir, s, key),
            None => Self::server_workspace(scope, dir, key),
        }
    }

    pub fn prompt(mut target: PersistTarget) -> PersistTarget {
        target.draft = true;
        target
    }
}

pub fn resolve_target(
    mut target: PersistTarget,
    platform_kind: PlatformKind,
    window_id: Option<&str>,
) -> Result<PersistTarget> {
    if target.scope != Some(PersistScope::Window) {
        return Ok(target);
    }
    let resolved_window_id = match platform_kind {
        PlatformKind::Desktop => window_id.filter(|s| !s.is_empty()),
        PlatformKind::Web => Some("browser"),
    };
    let Some(wid) = resolved_window_id else {
        bail!("Desktop window ID is required for window-scoped storage");
    };
    target.storage = Some(window_storage(wid));
    Ok(target)
}

pub type DraftRemoveFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type NormalizeFn = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct PersistencePlatformHost {
    pub kind: PlatformKind,
    pub window_id: Option<String>,
    pub local_storage: Arc<dyn KvStorage>,
    pub draft_remove: Option<DraftRemoveFn>,
}

/// Deletes a stored value, including workspace aliases and whole-value `copyFrom` sources.
pub fn remove_persisted(target: &PersistTarget, host: &PersistencePlatformHost) {
    if target.draft
        && let Some(ref remove_draft) = host.draft_remove
    {
        let storage_name = target.storage.as_deref().unwrap_or("default");
        remove_draft(&format!("{storage_name}:{}", target.key));
    }

    let open = |name: Option<&str>| -> PrefixedLocalStorage {
        match name {
            Some(n) => PrefixedLocalStorage::with_prefix(Arc::clone(&host.local_storage), n),
            None => PrefixedLocalStorage::direct(Arc::clone(&host.local_storage)),
        }
    };

    let copies = target.copy_from.as_deref().unwrap_or(&[]);
    if copies.iter().any(|c| c.pick.is_some()) {
        open(target.storage.as_deref()).set_item(&target.key, "null");
    } else {
        open(target.storage.as_deref()).remove_item(&target.key);
    }

    if let Some(ref aliases) = target.workspace_storage_aliases {
        for name in aliases {
            open(Some(name.as_str())).remove_item(&target.key);
        }
    }

    for copy in copies {
        if copy.pick.is_some() {
            continue;
        }
        open(copy.storage.as_deref().or(target.storage.as_deref())).remove_item(&copy.key);
        if target.storage.is_some() {
            open(None).remove_item(&copy.key);
        }
    }
}

/// Persisted synchronous storage view implementing read-with-normalization and source relocation.
pub struct PersistedSyncStorage {
    current: PrefixedLocalStorage,
    sources: Vec<RelocationSource>,
    normalize: NormalizeFn,
}

impl SyncStorage for PersistedSyncStorage {
    fn get_item(&self, key: &str) -> Option<String> {
        if let Some(value) = read_current(&self.current, key, |raw| (self.normalize)(raw)) {
            return value;
        }
        relocate_stored_value(&self.current, &self.sources, key, |raw| {
            (self.normalize)(raw)
        })
    }

    fn set_item(&self, key: &str, value: &str) {
        self.current.set_item(key, value);
    }

    fn remove_item(&self, key: &str) {
        self.current.remove_item(key);
    }
}

/// Builds a persisted synchronous storage adapter matching `persisted(...)` in `storage.ts`.
pub fn persisted<F>(
    target: PersistTarget,
    host: &PersistencePlatformHost,
    normalize: F,
) -> Result<(PersistTarget, PersistedSyncStorage)>
where
    F: Fn(&str) -> Option<String> + Send + Sync + 'static,
{
    let config = resolve_target(target, host.kind, host.window_id.as_deref())?;
    let current = match config.storage.as_deref() {
        Some(name) => PrefixedLocalStorage::with_prefix(Arc::clone(&host.local_storage), name),
        None => PrefixedLocalStorage::direct(Arc::clone(&host.local_storage)),
    };

    let mut sources: Vec<RelocationSource> = Vec::new();
    if let Some(ref aliases) = config.workspace_storage_aliases {
        for alias in aliases {
            sources.push(RelocationSource {
                storage: Arc::new(PrefixedLocalStorage::with_prefix(
                    Arc::clone(&host.local_storage),
                    alias.clone(),
                )),
                key: None,
                pick: None,
            });
        }
    }
    if let Some(ref prev_key) = config.previous_key {
        sources.push(RelocationSource {
            storage: Arc::new(PrefixedLocalStorage::direct(Arc::clone(
                &host.local_storage,
            ))),
            key: Some(prev_key.clone()),
            pick: None,
        });
    }
    if let Some(ref copies) = config.copy_from {
        for copy in copies {
            let primary: Arc<dyn SyncStorage> = match copy.storage.as_deref() {
                Some(name) => Arc::new(PrefixedLocalStorage::with_prefix(
                    Arc::clone(&host.local_storage),
                    name,
                )),
                None => match config.storage.as_deref() {
                    Some(name) => Arc::new(PrefixedLocalStorage::with_prefix(
                        Arc::clone(&host.local_storage),
                        name,
                    )),
                    None => Arc::new(PrefixedLocalStorage::direct(Arc::clone(
                        &host.local_storage,
                    ))),
                },
            };
            sources.push(RelocationSource {
                storage: primary,
                key: Some(copy.key.clone()),
                pick: copy.pick.clone(),
            });
            if config.storage.is_some() {
                sources.push(RelocationSource {
                    storage: Arc::new(PrefixedLocalStorage::direct(Arc::clone(
                        &host.local_storage,
                    ))),
                    key: Some(copy.key.clone()),
                    pick: copy.pick.clone(),
                });
            }
        }
    }

    let storage = PersistedSyncStorage {
        current,
        sources,
        normalize: Arc::new(normalize),
    };
    Ok((config, storage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset_cache() {
        let mut cache = CACHE.lock().unwrap();
        cache.entries.clear();
        cache.total_bytes = 0;
        cache.fallback.clear();
    }

    #[test]
    fn workspace_storage_names_are_safe_file_names_and_normalize_windows_paths() {
        let raw = Persist::workspace(r"C:\Users\foo", "vcs");
        let normalized = Persist::workspace("C:/Users/foo", "vcs");
        let pattern = Regex::new(r"^opencode\.workspace\.[a-zA-Z0-9._-]+\.dat$").unwrap();

        let raw_storage = raw.storage.as_deref().unwrap();
        assert!(pattern.is_match(raw_storage));
        assert_eq!(raw.storage, normalized.storage);

        let aliases = raw.workspace_storage_aliases.as_ref().unwrap();
        assert_eq!(aliases.len(), 1);
        assert!(pattern.is_match(&aliases[0]));
        assert_ne!(aliases[0], raw_storage);
        assert_eq!(normalized.workspace_storage_aliases, raw.workspace_storage_aliases);
        assert_eq!(
            Persist::workspace("/home/luke/repo", "vcs").workspace_storage_aliases,
            None
        );
    }

    #[test]
    fn removes_workspace_storage_aliases_and_draft_storage_when_removing_persisted_targets() {
        let _guard = TEST_LOCK.lock().unwrap();
        reset_cache();

        let local = Arc::new(MemoryKvStorage::new());
        let host = PersistencePlatformHost {
            kind: PlatformKind::Web,
            window_id: None,
            local_storage: Arc::clone(&local) as Arc<dyn KvStorage>,
            draft_remove: None,
        };

        let workspace = Persist::workspace(r"C:\Users\foo", "terminal");
        let draft = Persist::draft("draft-a", "prompt");

        let keys = vec![
            format!("{}:{}", workspace.storage.as_deref().unwrap(), workspace.key),
            format!(
                "{}:{}",
                workspace.workspace_storage_aliases.as_ref().unwrap()[0],
                workspace.key
            ),
            format!("{}:{}", draft.storage.as_deref().unwrap(), draft.key),
        ];

        for key in &keys {
            local.set_raw(key.clone(), r#"{"value":1}"#);
        }

        remove_persisted(&workspace, &host);
        remove_persisted(&draft, &host);

        let remaining: Vec<Option<String>> = keys.iter().map(|k| local.get_raw(k)).collect();
        assert_eq!(remaining, vec![None, None, None]);
    }

    #[test]
    fn draft_target_isolates_storage_per_draft_and_namespaces_keys() {
        let a = Persist::draft("draft-a", "prompt");
        let b = Persist::draft("draft-b", "prompt");

        assert_eq!(a.key, "draft:prompt");
        assert_ne!(a.storage, b.storage);
        assert_ne!(
            a.storage,
            Persist::workspace("/home/luke/repo", "prompt").storage
        );
    }

    #[test]
    fn server_workspace_target_preserves_local_storage_and_isolates_remote_storage() {
        let local = Persist::server_workspace(&ServerScope::local(), "/home/luke/repo", "prompt");
        let windows = Persist::server_workspace(
            &ServerScope::make("https://windows.example"),
            "/home/luke/repo",
            "prompt",
        );
        let debian = Persist::server_workspace(
            &ServerScope::make("https://debian.example"),
            "/home/luke/repo",
            "prompt",
        );

        assert_eq!(local, Persist::workspace("/home/luke/repo", "prompt"));
        assert_ne!(windows.storage, local.storage);
        assert_ne!(debian.storage, local.storage);
        assert_ne!(debian.storage, windows.storage);
        assert_eq!(windows.workspace_storage_aliases, None);
        assert_eq!(debian.workspace_storage_aliases, None);
    }

    #[test]
    fn server_global_target_preserves_local_key_and_isolates_remote_keys() {
        assert_eq!(
            Persist::server_global(&ServerScope::local(), "notification"),
            Persist::global("notification")
        );
        assert_eq!(
            Persist::server_global(
                &ServerScope::make("https://debian.example"),
                "notification"
            ),
            PersistTarget {
                storage: Some("opencode.global.dat".to_owned()),
                key: "https://debian.example\0notification".to_owned(),
                ..Default::default()
            }
        );
    }

    #[test]
    fn server_global_target_cannot_collide_when_scope_and_key_contain_colons() {
        assert_ne!(
            Persist::server_global(&ServerScope::make("a:b"), "c"),
            Persist::server_global(&ServerScope::make("a"), "b:c")
        );
    }
}
