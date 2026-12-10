//! 1:1 port of `packages/app/src/workspaces/selection/domain.ts`.

use crate::util::path::get_filename;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PickerNodeType {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerTreeNode {
    pub name: String,
    #[serde(rename = "type")]
    pub r#type: PickerNodeType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerDirectoryEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub r#type: PickerNodeType,
    pub absolute: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PickerModeKind {
    Directory,
    File,
}

pub fn tree_entries(parent: &str, nodes: &[PickerTreeNode]) -> Vec<String> {
    let prefix = parent.trim_matches('/');
    nodes
        .iter()
        .map(|node| {
            let path = if prefix.is_empty() {
                node.name.clone()
            } else {
                format!("{prefix}/{}", node.name)
            };
            if node.r#type == PickerNodeType::Directory {
                format!("{path}/")
            } else {
                path
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerMode {
    pub include_files: bool,
    pub action: PickerModeKind,
    base: Option<String>,
}

impl PickerMode {
    pub fn entries(&self, parent: &str, nodes: &[PickerTreeNode]) -> Vec<String> {
        if self.action == PickerModeKind::File {
            tree_entries(parent, nodes)
        } else {
            let dirs: Vec<PickerTreeNode> = nodes
                .iter()
                .filter(|n| n.r#type == PickerNodeType::Directory)
                .cloned()
                .collect();
            tree_entries(parent, &dirs)
        }
    }

    pub fn navigation(&self, path: &str) -> Option<String> {
        if self.action == PickerModeKind::File {
            tree_path_within(self.base.as_deref(), path).then(|| path.to_string())
        } else {
            Some(path.to_string())
        }
    }

    pub fn result(&self, root: &str, selected: &str, valid: bool) -> Option<String> {
        if self.action == PickerModeKind::File {
            (!selected.is_empty()).then(|| selected.to_string())
        } else {
            if !valid {
                return None;
            }
            if !selected.is_empty() {
                Some(selected.to_string())
            } else if !root.is_empty() {
                Some(native_picker_path(root))
            } else {
                None
            }
        }
    }

    pub fn selection(&self, root: &str, path: &str) -> Option<String> {
        if self.action == PickerModeKind::File {
            if !tree_path_within(self.base.as_deref(), root) {
                return None;
            }
            selected_tree_path(root, path, PickerModeKind::File, self.base.as_deref())
        } else {
            selected_tree_path(root, path, PickerModeKind::Directory, None)
        }
    }
}

pub fn picker_mode(mode: PickerModeKind, base: Option<&str>) -> PickerMode {
    match mode {
        PickerModeKind::File => PickerMode {
            include_files: true,
            action: PickerModeKind::File,
            base: base.map(str::to_string),
        },
        PickerModeKind::Directory => PickerMode {
            include_files: false,
            action: PickerModeKind::Directory,
            base: None,
        },
    }
}

fn expand_leading_tilde(value: &str, home: &str) -> String {
    if value == "~" {
        home.to_string()
    } else if let Some(rest) = value.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        value.to_string()
    }
}

fn is_windows_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/'
}

fn is_exact_windows_drive_root(s: &str) -> bool {
    s.len() == 3 && is_windows_drive_prefix(s)
}

fn is_bare_windows_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

pub fn picker_file_search_query(root: &str, input: &str, home: &str) -> String {
    let replaced = input.replace('\\', "/");
    let expanded = expand_leading_tilde(&replaced, home);
    let value = expanded.trim_end_matches('/');

    let base_replaced = root.replace('\\', "/");
    let base = base_replaced.trim_end_matches('/');

    if value == base {
        return String::new();
    }
    if let Some(rest) = value.strip_prefix(base).and_then(|r| r.strip_prefix('/')) {
        return rest.to_string();
    }
    value.to_string()
}

pub fn picker_absolute_input(input: &str, home: &str, current: &str) -> String {
    let value = expand_leading_tilde(&normalize_picker_drive(input), &normalize_picker_drive(home));
    picker_absolute_path(&value, current)
}

pub fn picker_absolute_path(input: &str, current: &str) -> String {
    let value = normalize_picker_drive(input);
    let absolute = if !picker_root(&value).is_empty() {
        value
    } else {
        join_picker_path(Some(current), &value)
    };
    canonical_picker_path(&absolute)
}

pub fn tree_path_within(base: Option<&str>, path: &str) -> bool {
    picker_relative_path(base, path).is_some()
}

pub fn canonical_picker_path(path: &str) -> String {
    let value = normalize_picker_drive(path);
    let root = picker_root(&value);
    let rest = &value[root.len()..];
    let mut resolved: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            resolved.pop();
            continue;
        }
        resolved.push(part);
    }
    join_picker_path(Some(&root), &resolved.join("/"))
}

pub fn picker_relative_path(base: Option<&str>, path: &str) -> Option<String> {
    let base = base.filter(|b| !b.is_empty())?;
    let root_path = canonical_picker_path(base);
    let target_path = canonical_picker_path(path);
    let insensitive = is_windows_drive_prefix(&root_path) || root_path.starts_with("//");
    let root = if insensitive {
        root_path.to_lowercase()
    } else {
        root_path.clone()
    };
    let target = if insensitive {
        target_path.to_lowercase()
    } else {
        target_path.clone()
    };

    if target == root {
        return Some(String::new());
    }
    let prefix = if root.ends_with('/') {
        root
    } else {
        format!("{root}/")
    };
    if !target.starts_with(&prefix) {
        return None;
    }
    Some(target_path[prefix.len()..].to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerSuggestionsResult<T> {
    pub query: String,
    pub items: Vec<T>,
}

pub fn current_picker_suggestions<'a, T>(
    result: Option<&'a PickerSuggestionsResult<T>>,
    query: &str,
) -> &'a [T] {
    match result {
        Some(res) if res.query == query => &res.items,
        _ => &[],
    }
}

pub fn preload_tree_directories(parent: &str, nodes: &[PickerTreeNode]) -> Vec<String> {
    let dirs: Vec<PickerTreeNode> = nodes
        .iter()
        .filter(|n| n.r#type == PickerNodeType::Directory)
        .cloned()
        .collect();
    tree_entries(parent, &dirs)
}

pub fn advance_tree_preload(advanced: &mut HashSet<String>, path: &str) -> bool {
    advanced.insert(path.to_string())
}

pub fn active_tree_navigation(request: u64, current: u64) -> bool {
    request == current
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    User,
    Background,
}

type BoxTaskFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

struct PendingJob<T: Clone + Send + 'static> {
    key: String,
    priority: TaskPriority,
    task: Option<Box<dyn FnOnce() -> BoxTaskFuture<T> + Send>>,
    tx: broadcast::Sender<T>,
}

struct QueueState<T: Clone + Send + 'static> {
    concurrency: usize,
    active: usize,
    inflight: HashMap<String, broadcast::Sender<T>>,
    user: Vec<PendingJob<T>>,
    background: VecDeque<PendingJob<T>>,
}

pub struct PriorityTaskQueue<T: Clone + Send + 'static> {
    state: Arc<Mutex<QueueState<T>>>,
}

impl<T: Clone + Send + 'static> Clone for PriorityTaskQueue<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl<T: Clone + Send + 'static> PriorityTaskQueue<T> {
    fn drain(&self) {
        loop {
            let next_job = {
                let mut state = self.state.lock().unwrap();
                if state.active >= state.concurrency {
                    None
                } else {
                    let job = state
                        .user
                        .pop()
                        .or_else(|| state.background.pop_front());
                    if job.is_some() {
                        state.active += 1;
                    }
                    job
                }
            };

            let Some(mut job) = next_job else {
                return;
            };
            let key = job.key.clone();
            let tx = job.tx.clone();
            let Some(task) = job.task.take() else {
                continue;
            };
            let queue = self.clone();

            tokio::spawn(async move {
                let value = task().await;
                {
                    let mut state = queue.state.lock().unwrap();
                    state.active = state.active.saturating_sub(1);
                    state.inflight.remove(&key);
                }
                queue.drain();
                let _ = tx.send(value);
            });
        }
    }

    pub fn promote(&self, key: &str) {
        let mut state = self.state.lock().unwrap();
        if let Some(pos) = state.background.iter().position(|j| j.key == key)
            && let Some(mut job) = state.background.remove(pos)
        {
            job.priority = TaskPriority::User;
            state.user.push(job);
        }
    }

    pub fn schedule<F, Fut>(
        &self,
        key: impl Into<String>,
        priority: TaskPriority,
        task: F,
    ) -> impl Future<Output = T> + Send + 'static
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = T> + Send + 'static,
    {
        let key = key.into();
        let mut rx = {
            let mut state = self.state.lock().unwrap();
            if let Some(tx) = state.inflight.get(&key).cloned() {
                if priority == TaskPriority::User
                    && let Some(pos) = state.background.iter().position(|j| j.key == key)
                    && let Some(mut job) = state.background.remove(pos)
                {
                    job.priority = TaskPriority::User;
                    state.user.push(job);
                }
                tx.subscribe()
            } else {
                let (tx, rx) = broadcast::channel(1);
                state.inflight.insert(key.clone(), tx.clone());
                let job = PendingJob {
                    key,
                    priority,
                    task: Some(Box::new(move || Box::pin(task()))),
                    tx,
                };
                match priority {
                    TaskPriority::User => state.user.push(job),
                    TaskPriority::Background => state.background.push_back(job),
                }
                rx
            }
        };

        self.drain();

        async move { rx.recv().await.expect("priority task queue sender dropped") }
    }
}

pub fn create_priority_task_queue<T: Clone + Send + 'static>(
    concurrency: usize,
) -> PriorityTaskQueue<T> {
    PriorityTaskQueue {
        state: Arc::new(Mutex::new(QueueState {
            concurrency: concurrency.max(1),
            active: 0,
            inflight: HashMap::new(),
            user: Vec::new(),
            background: VecDeque::new(),
        })),
    }
}

pub fn next_tree_scroll_top(
    current: f64,
    delta: f64,
    scroll_height: f64,
    client_height: f64,
) -> f64 {
    let max_scroll = (scroll_height - client_height).max(0.0);
    (current + delta).max(0.0).min(max_scroll)
}

pub fn next_suggestion_index(current: isize, delta: isize, count: usize) -> isize {
    if count == 0 {
        return -1;
    }
    let count_i = count as isize;
    (current + delta).rem_euclid(count_i)
}

pub fn absolute_tree_path(root: &str, path: &str) -> String {
    let base = trim_picker_path(root);
    let relative = path.replace('\\', "/");
    let relative = relative.trim_matches('/');

    if relative.is_empty() {
        return if base.is_empty() {
            "/".to_string()
        } else {
            base
        };
    }
    if base.is_empty() || base == "/" {
        return format!("/{relative}");
    }
    if base.ends_with('/') {
        return format!("{base}{relative}");
    }
    format!("{base}/{relative}")
}

pub fn selected_tree_path(
    root: &str,
    path: &str,
    mode: PickerModeKind,
    base: Option<&str>,
) -> Option<String> {
    let is_directory = path.ends_with('/');
    if mode == PickerModeKind::File {
        if is_directory {
            return None;
        }
        let Some(base) = base.filter(|b| !b.is_empty()) else {
            return Some(path.to_string());
        };
        let absolute = absolute_tree_path(root, path);
        return picker_relative_path(Some(base), &absolute);
    }

    is_directory.then(|| native_picker_path(&absolute_tree_path(root, path)))
}

pub fn native_picker_path(path: &str) -> String {
    let value = trim_picker_path(path);
    if is_windows_drive_prefix(&value) || value.starts_with("//") {
        return value.replace('/', "\\");
    }
    value
}

pub fn clean_picker_input(value: &str) -> String {
    let first = value.split('\n').next().unwrap_or("");
    let first = first.strip_suffix('\r').unwrap_or(first);
    first
        .chars()
        .filter(|&c| !((c as u32) <= 0x1F || (c as u32) == 0x7F))
        .collect::<String>()
        .trim()
        .to_string()
}

fn collapse_slashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_slash = false;
    for ch in s.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    out
}

pub fn normalize_picker_path(input: &str) -> String {
    let value = input.replace('\\', "/");
    if value.starts_with("//") && !value.starts_with("///") {
        return format!("//{}", collapse_slashes(&value[2..]));
    }
    collapse_slashes(&value)
}

pub fn normalize_picker_drive(input: &str) -> String {
    let value = normalize_picker_path(input);
    if is_bare_windows_drive(&value) {
        return format!("{value}/");
    }
    value
}

pub fn trim_picker_path(input: &str) -> String {
    let value = normalize_picker_drive(input);
    if value == "/" || value == "//" || is_exact_windows_drive_root(&value) {
        return value;
    }
    value.trim_end_matches('/').to_string()
}

pub fn join_picker_path(base: Option<&str>, relative: &str) -> String {
    let root = trim_picker_path(base.unwrap_or(""));
    let trimmed_rel = trim_picker_path(relative);
    let path = trimmed_rel.trim_start_matches('/');

    if root.is_empty() {
        return path.to_string();
    }
    if path.is_empty() {
        return root;
    }
    if root.ends_with('/') {
        return format!("{root}{path}");
    }
    format!("{root}/{path}")
}

pub fn picker_root(input: &str) -> String {
    let value = normalize_picker_drive(input);
    if let Some(rest) = value.strip_prefix("//") {
        let mut parts = rest.split('/');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        if !server.is_empty() && !share.is_empty() {
            return format!("//{server}/{share}");
        }
        return "//".to_string();
    }
    if value.starts_with('/') {
        return "/".to_string();
    }
    if is_windows_drive_prefix(&value) {
        return value[..3].to_string();
    }
    String::new()
}

pub fn picker_parent(input: &str) -> String {
    let value = trim_picker_path(input);
    let root = picker_root(&value);
    if value == root {
        return value;
    }
    if value == "/" || value == "//" || is_exact_windows_drive_root(&value) {
        return value;
    }
    let Some(index) = value.rfind('/') else {
        return value;
    };
    if index < root.len() {
        return root;
    }
    if index == 0 {
        return "/".to_string();
    }
    if index == 2 && is_windows_drive_prefix(&value) {
        return value[..3].to_string();
    }
    value[..index].to_string()
}

fn picker_tilde(absolute: &str, home: &str) -> String {
    let path = trim_picker_path(absolute);
    if home.is_empty() {
        return String::new();
    }
    let root = trim_picker_path(home);
    if is_windows_drive_prefix(&root) {
        return String::new();
    }
    if path == root {
        return "~".to_string();
    }
    if let Some(rest) = path.strip_prefix(&root)
        && rest.starts_with('/')
    {
        return format!("~{rest}");
    }
    String::new()
}

pub fn display_picker_path(path: &str, _input: &str, home: &str) -> String {
    let value = trim_picker_path(path);
    if is_windows_drive_prefix(&trim_picker_path(home)) || is_windows_drive_prefix(&value) {
        return value.replace('/', "\\");
    }
    let tilde = picker_tilde(&value, home);
    if tilde.is_empty() { value } else { tilde }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PickerLocation {
    pub directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerApiEntry {
    pub path: String,
    #[serde(rename = "type")]
    pub r#type: PickerNodeType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerApiResponse {
    pub location: PickerLocation,
    pub data: Vec<PickerApiEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerFindInput {
    pub location: PickerLocation,
    pub query: String,
    pub r#type: PickerNodeType,
    pub limit: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerListInput {
    pub location: PickerLocation,
    pub path: String,
}

pub trait PickerFileApi: Send + Sync {
    fn find(
        &self,
        input: PickerFindInput,
    ) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>>;

    fn list(
        &self,
        input: PickerListInput,
    ) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>>;
}

pub async fn list_picker_directory<A: PickerFileApi + ?Sized>(
    api: &A,
    location: PickerLocation,
    directory: &str,
) -> Result<Vec<PickerDirectoryEntry>, String> {
    let result = api
        .list(PickerListInput {
            location,
            path: directory.to_string(),
        })
        .await?;

    Ok(result
        .data
        .into_iter()
        .map(|entry| {
            let absolute = picker_absolute_path(&entry.path, &result.location.directory);
            let name = get_filename(Some(&absolute));
            PickerDirectoryEntry {
                name,
                r#type: entry.r#type,
                absolute,
            }
        })
        .collect())
}

fn fuzzy_score(query: &str, target: &str) -> Option<i64> {
    let q: Vec<char> = query.to_lowercase().chars().collect();
    let t: Vec<char> = target.to_lowercase().chars().collect();
    if q.is_empty() {
        return Some(0);
    }
    let mut qi = 0usize;
    let mut score = 0i64;
    let mut last_match: Option<usize> = None;
    for (ti, &ch) in t.iter().enumerate() {
        if ch == q[qi] {
            if let Some(prev) = last_match {
                if ti == prev + 1 {
                    score += 10;
                } else {
                    score -= (ti - prev) as i64;
                }
            } else if ti == 0 {
                score += 15;
            }
            last_match = Some(ti);
            qi += 1;
            if qi == q.len() {
                score -= (t.len() - q.len()) as i64;
                return Some(score);
            }
        }
    }
    None
}

fn fuzzy_match_directories(
    items: &[PickerDirectoryEntry],
    query: &str,
    limit: usize,
) -> Vec<String> {
    if query.is_empty() {
        return items.iter().take(limit).map(|i| i.absolute.clone()).collect();
    }
    let mut scored: Vec<(i64, usize, &str)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            fuzzy_score(query, &item.name).map(|s| (s, idx, item.absolute.as_str()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, abs)| abs.to_string())
        .collect()
}

pub struct DirectorySearchArgs<A: PickerFileApi> {
    pub api: Arc<A>,
    pub location: Box<dyn Fn() -> Option<PickerLocation> + Send + Sync>,
    pub base: Box<dyn Fn() -> Option<String> + Send + Sync>,
    pub home: Box<dyn Fn() -> String + Send + Sync>,
}

struct ScopedSearchInput {
    directory: String,
    path: String,
}

pub struct DirectorySearch<A: PickerFileApi> {
    args: DirectorySearchArgs<A>,
    cache: Mutex<HashMap<(PickerLocation, String), Vec<PickerDirectoryEntry>>>,
    current: Mutex<u64>,
}

impl<A: PickerFileApi> DirectorySearch<A> {
    fn scoped(&self, value: &str) -> Option<ScopedSearchInput> {
        let raw = normalize_picker_drive(value);
        let root = picker_root(&raw);
        if !root.is_empty() {
            return Some(ScopedSearchInput {
                directory: trim_picker_path(&root),
                path: raw[root.len()..].to_string(),
            });
        }
        let base = (self.args.base)().filter(|b| !b.is_empty())?;
        if raw.is_empty() {
            return Some(ScopedSearchInput {
                directory: trim_picker_path(&base),
                path: String::new(),
            });
        }
        let home = (self.args.home)();
        let home_or_base = if home.is_empty() {
            base.as_str()
        } else {
            home.as_str()
        };
        if raw == "~" {
            return Some(ScopedSearchInput {
                directory: trim_picker_path(home_or_base),
                path: String::new(),
            });
        }
        if let Some(rest) = raw.strip_prefix("~/") {
            return Some(ScopedSearchInput {
                directory: trim_picker_path(home_or_base),
                path: rest.to_string(),
            });
        }
        Some(ScopedSearchInput {
            directory: trim_picker_path(&base),
            path: raw,
        })
    }

    async fn directories(&self, directory: &str) -> Vec<PickerDirectoryEntry> {
        let Some(location) = (self.args.location)() else {
            return Vec::new();
        };
        let key = (location.clone(), trim_picker_path(directory));
        if let Some(existing) = self.cache.lock().unwrap().get(&key).cloned() {
            return existing;
        }
        let dirs: Vec<PickerDirectoryEntry> =
            match list_picker_directory(self.args.api.as_ref(), location, directory).await {
                Ok(nodes) => nodes
                    .into_iter()
                    .filter(|n| n.r#type == PickerNodeType::Directory)
                    .collect(),
                Err(_) => Vec::new(),
            };
        self.cache.lock().unwrap().insert(key, dirs.clone());
        dirs
    }

    async fn match_dir(&self, directory: &str, query: &str, limit: usize) -> Vec<String> {
        let items = self.directories(directory).await;
        fuzzy_match_directories(&items, query, limit)
    }

    fn is_active(&self, token: u64) -> bool {
        *self.current.lock().unwrap() == token
    }

    pub async fn search(&self, filter: &str) -> Vec<String> {
        let token = {
            let mut cur = self.current.lock().unwrap();
            *cur += 1;
            *cur
        };

        let value = clean_picker_input(filter);
        let Some(input) = self.scoped(&value) else {
            return Vec::new();
        };
        let Some(location) = (self.args.location)() else {
            return Vec::new();
        };

        let raw = normalize_picker_drive(&value);
        let path_input = raw.starts_with('~') || !picker_root(&raw).is_empty() || raw.contains('/');
        let query = normalize_picker_drive(&input.path);

        if !path_input {
            let relative = picker_relative_path(Some(&location.directory), &input.directory);
            let results = if let Some(rel) = relative {
                match self
                    .args
                    .api
                    .find(PickerFindInput {
                        location: location.clone(),
                        query: join_picker_path(Some(&rel), &query),
                        r#type: PickerNodeType::Directory,
                        limit: 50,
                    })
                    .await
                {
                    Ok(res) => res
                        .data
                        .into_iter()
                        .map(|entry| picker_absolute_path(&entry.path, &res.location.directory))
                        .filter(|path| tree_path_within(Some(&input.directory), path))
                        .collect::<Vec<_>>(),
                    Err(_) => Vec::new(),
                }
            } else {
                Vec::new()
            };

            if !self.is_active(token) {
                return Vec::new();
            }
            if !results.is_empty() {
                return results.into_iter().take(50).collect();
            }

            let fallback = if !query.is_empty() {
                self.match_dir(&input.directory, &query, 50).await
            } else {
                self.directories(&input.directory)
                    .await
                    .into_iter()
                    .map(|i| i.absolute)
                    .collect()
            };

            if !self.is_active(token) {
                return Vec::new();
            }
            return fallback;
        }

        let trimmed_q = query.trim_start_matches('/');
        let segments: Vec<&str> = trimmed_q.split('/').collect();
        let (head, tail) = if segments.is_empty() {
            (&[][..], "")
        } else {
            (&segments[..segments.len() - 1], *segments.last().unwrap())
        };

        let mut paths = vec![input.directory.clone()];
        for &part in head {
            if part.is_empty() || part == "." {
                continue;
            }
            if !self.is_active(token) {
                return Vec::new();
            }
            if part == ".." {
                paths = paths.into_iter().map(|p| picker_parent(&p)).collect();
                continue;
            }
            let mut next_paths = Vec::new();
            let mut seen = HashSet::new();
            for path in &paths {
                for m in self.match_dir(path, part, 4).await {
                    if seen.insert(m.clone()) {
                        next_paths.push(m);
                    }
                }
            }
            next_paths.truncate(12);
            paths = next_paths;
            if !self.is_active(token) || paths.is_empty() {
                return Vec::new();
            }
        }

        let mut matches = Vec::new();
        let mut seen = HashSet::new();
        for path in &paths {
            for m in self.match_dir(path, tail, 50).await {
                if seen.insert(m.clone()) {
                    matches.push(m);
                }
            }
        }

        if !self.is_active(token) {
            return Vec::new();
        }
        let base = if raw.starts_with('~') {
            trim_picker_path(&input.directory)
        } else {
            String::new()
        };

        let dedup_capped = |iter: Vec<String>| -> Vec<String> {
            let mut out = Vec::new();
            let mut s = HashSet::new();
            for item in iter {
                if !item.is_empty() && s.insert(item.clone()) {
                    out.push(item);
                    if out.len() >= 50 {
                        break;
                    }
                }
            }
            out
        };

        if raw.ends_with('/') || tail.is_empty() {
            let mut combined = vec![base];
            combined.extend(matches);
            return dedup_capped(combined);
        }

        let target = matches
            .iter()
            .find(|path| get_filename(Some(path)).eq_ignore_ascii_case(tail))
            .cloned();
        let Some(target) = target else {
            return matches.into_iter().take(50).collect();
        };

        let children = self.match_dir(&target, "", 30).await;
        if !self.is_active(token) {
            return Vec::new();
        }
        let mut combined = vec![base];
        combined.extend(matches);
        combined.extend(children);
        dedup_capped(combined)
    }
}

pub fn create_directory_search<A: PickerFileApi>(
    args: DirectorySearchArgs<A>,
) -> DirectorySearch<A> {
    DirectorySearch {
        args,
        cache: Mutex::new(HashMap::new()),
        current: Mutex::new(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;

    fn node(name: &str, r#type: PickerNodeType) -> PickerTreeNode {
        PickerTreeNode {
            name: name.to_string(),
            r#type,
        }
    }

    type FindHandler = Box<
        dyn Fn(PickerFindInput) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>>
            + Send
            + Sync,
    >;
    type ListHandler = Box<
        dyn Fn(PickerListInput) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>>
            + Send
            + Sync,
    >;

    struct MockFileApi {
        find_fn: FindHandler,
        list_fn: ListHandler,
    }

    impl PickerFileApi for MockFileApi {
        fn find(
            &self,
            input: PickerFindInput,
        ) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>> {
            (self.find_fn)(input)
        }

        fn list(
            &self,
            input: PickerListInput,
        ) -> Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>> {
            (self.list_fn)(input)
        }
    }

    #[test]
    fn maps_server_directory_entries_into_pierre_paths() {
        assert_eq!(
            tree_entries(
                "src/",
                &[
                    node("components", PickerNodeType::Directory),
                    node("index.ts", PickerNodeType::File),
                ]
            ),
            vec!["src/components/", "src/index.ts"]
        );
    }

    #[test]
    fn maps_pierre_paths_under_root_back_to_absolute_paths() {
        let cases = [
            ("C:/Users/luke", "src/components/", "C:/Users/luke/src/components"),
            ("C:/", "", "C:/"),
            ("C:/", "README.md", "C:/README.md"),
            ("/home/luke", "README.md", "/home/luke/README.md"),
        ];
        for (root, path, expected) in cases {
            assert_eq!(absolute_tree_path(root, path), expected);
        }
    }

    #[test]
    fn centralizes_file_and_directory_selection_policy() {
        let nodes = [
            node("components", PickerNodeType::Directory),
            node("index.ts", PickerNodeType::File),
        ];

        assert_eq!(
            picker_mode(PickerModeKind::File, Some("/repo")).entries("src/", &nodes),
            vec!["src/components/", "src/index.ts"]
        );
        assert_eq!(
            picker_mode(PickerModeKind::Directory, None).entries("src/", &nodes),
            vec!["src/components/"]
        );

        let file = picker_mode(PickerModeKind::File, Some("/repo"));
        assert!(file.include_files);
        assert_eq!(
            file.selection("/repo/src", "index.ts").as_deref(),
            Some("src/index.ts")
        );
        assert_eq!(file.selection("/repo", "src/"), None);
        assert_eq!(
            file.result("/repo", "src/index.ts", true).as_deref(),
            Some("src/index.ts")
        );
        assert_eq!(file.selection("/tmp", "example.txt"), None);
        assert_eq!(file.navigation("/repo/src").as_deref(), Some("/repo/src"));
        assert_eq!(file.navigation("/tmp"), None);

        let directory = picker_mode(PickerModeKind::Directory, None);
        assert!(!directory.include_files);
        assert_eq!(
            directory.selection("/repo", "src/").as_deref(),
            Some("/repo/src")
        );
        assert_eq!(
            directory.selection("C:/Users/luke", "repos/").as_deref(),
            Some(r"C:\Users\luke\repos")
        );
        assert_eq!(
            directory.selection("//Server/Share", "repo/").as_deref(),
            Some(r"\\Server\Share\repo")
        );
        assert_eq!(directory.navigation("/tmp").as_deref(), Some("/tmp"));
        assert_eq!(directory.result("/repo", "", true).as_deref(), Some("/repo"));
        assert_eq!(
            directory.result("C:/Users/luke", "", true).as_deref(),
            Some(r"C:\Users\luke")
        );
        assert_eq!(
            directory.result("//Server/Share/repo", "", true).as_deref(),
            Some(r"\\Server\Share\repo")
        );
        assert_eq!(directory.result("/repo", "", false), None);

        assert_eq!(
            selected_tree_path("/home/luke/repo", "src/", PickerModeKind::Directory, None)
                .as_deref(),
            Some("/home/luke/repo/src")
        );
        assert_eq!(
            selected_tree_path("/home/luke/repo", "src/index.ts", PickerModeKind::File, None)
                .as_deref(),
            Some("src/index.ts")
        );
        assert_eq!(
            selected_tree_path(
                "/home/luke/repo/src",
                "index.ts",
                PickerModeKind::File,
                Some("/home/luke/repo")
            )
            .as_deref(),
            Some("src/index.ts")
        );
        assert_eq!(
            selected_tree_path("/home/luke/repo", "src/", PickerModeKind::File, None),
            None
        );
    }

    #[test]
    fn preserves_posix_case_while_matching_windows_drives_case_insensitively() {
        assert!(!tree_path_within(Some("/repo"), "/Repo"));
        assert!(tree_path_within(Some("C:/Repo"), "c:/repo/src"));
        assert!(tree_path_within(
            Some("//Server/Share/Repo"),
            "//server/share/repo/src"
        ));
        assert_eq!(
            picker_mode(PickerModeKind::File, Some("//Server/Share/Repo"))
                .selection("//server/share/repo/src", "file.ts")
                .as_deref(),
            Some("src/file.ts")
        );
        assert!(!tree_path_within(Some("/repo"), "/repo/../tmp"));
        assert!(tree_path_within(Some("/"), "/src"));
        assert_eq!(
            picker_mode(PickerModeKind::File, Some("C:/Repo"))
                .selection("c:/repo/src", "file.ts")
                .as_deref(),
            Some("src/file.ts")
        );
        assert_eq!(
            picker_mode(PickerModeKind::File, Some("C:/"))
                .selection("C:/", "file.ts")
                .as_deref(),
            Some("file.ts")
        );
    }

    #[test]
    fn uses_the_selected_server_path_format_for_display_roots_parents_and_queries() {
        assert_eq!(
            display_picker_path("C:/Users/luke/repos", "C:/Users/luke/repos", "C:/Users/luke"),
            r"C:\Users\luke\repos"
        );
        assert_eq!(
            display_picker_path(
                "C:/Users/luke/repos",
                r"C:\Users\luke\repos",
                "C:/Users/luke"
            ),
            r"C:\Users\luke\repos"
        );
        assert_eq!(
            display_picker_path("/home/luke/repos", "repos", "/home/luke"),
            "~/repos"
        );
        assert_eq!(
            display_picker_path("/home/luke/repos", "~/repos", "/home/luke"),
            "~/repos"
        );
        assert_eq!(picker_root("//Server/Share/repo/src"), "//Server/Share");
        assert_eq!(picker_root(r"\\Server\Share\repo\src"), "//Server/Share");
        assert_eq!(picker_parent("//Server/Share"), "//Server/Share");
        assert_eq!(picker_parent("//Server/Share/repo"), "//Server/Share");
        assert_eq!(
            picker_absolute_input("src", "/home/luke", "/home/luke/repo"),
            "/home/luke/repo/src"
        );
        assert_eq!(
            picker_absolute_input("../other", "/home/luke", "/home/luke/repo"),
            "/home/luke/other"
        );
        assert_eq!(
            picker_absolute_input("~/.config", "/home/luke", "/home/luke/repo"),
            "/home/luke/.config"
        );
        assert_eq!(
            picker_absolute_input("src", "C:/Users/luke", "C:/Users/luke/repo"),
            "C:/Users/luke/repo/src"
        );
        assert_eq!(
            picker_file_search_query("/home/luke/repos", "/home/luke/repos/src/in", "/home/luke"),
            "src/in"
        );
        assert_eq!(
            picker_file_search_query("/home/luke", "~/repos/op", "/home/luke"),
            "repos/op"
        );
    }

    #[test]
    fn exposes_autocomplete_results_only_for_their_source_query() {
        let result = PickerSuggestionsResult {
            query: "/repo/src".to_string(),
            items: vec!["/repo/src/index.ts".to_string()],
        };
        assert_eq!(
            current_picker_suggestions(Some(&result), "/repo/src"),
            result.items.as_slice()
        );
        assert!(current_picker_suggestions(Some(&result), "/repo/test").is_empty());
    }

    #[tokio::test]
    async fn resolves_directory_autocomplete_from_the_browser_root_without_changing_location() {
        let calls = Arc::new(Mutex::new(Vec::<PickerFindInput>::new()));
        let calls_f = Arc::clone(&calls);
        let location = PickerLocation {
            directory: "/repo".to_string(),
            workspace: Some("workspace_1".to_string()),
        };
        let loc_f = location.clone();
        let loc_l = location.clone();
        let api = Arc::new(MockFileApi {
            find_fn: Box::new(move |input| {
                calls_f.lock().unwrap().push(input);
                let loc = loc_f.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![PickerApiEntry {
                            path: "src/components/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
            list_fn: Box::new(move |_| {
                let loc = loc_l.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![],
                    })
                })
            }),
        });

        let base = Arc::new(Mutex::new("/repo".to_string()));
        let base_c = Arc::clone(&base);
        let loc_arg = location.clone();
        let search = create_directory_search(DirectorySearchArgs {
            api,
            home: Box::new(|| "/home/luke".to_string()),
            base: Box::new(move || Some(base_c.lock().unwrap().clone())),
            location: Box::new(move || Some(loc_arg.clone())),
        });

        assert_eq!(search.search("components").await, vec!["/repo/src/components"]);
        *base.lock().unwrap() = "/repo/src".to_string();
        assert_eq!(search.search("components").await, vec!["/repo/src/components"]);

        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                PickerFindInput {
                    location: location.clone(),
                    query: "components".to_string(),
                    r#type: PickerNodeType::Directory,
                    limit: 50,
                },
                PickerFindInput {
                    location,
                    query: "src/components".to_string(),
                    r#type: PickerNodeType::Directory,
                    limit: 50,
                },
            ]
        );
    }

    #[tokio::test]
    async fn lists_absolute_parents_and_preloads_siblings_through_a_stable_workspace() {
        let calls = Arc::new(Mutex::new(Vec::<PickerListInput>::new()));
        let calls_l = Arc::clone(&calls);
        let location = PickerLocation {
            directory: "/repo/current".to_string(),
            workspace: Some("workspace_1".to_string()),
        };
        let loc_l = location.clone();
        let api = MockFileApi {
            find_fn: Box::new(|_| Box::pin(async { Err("unused".to_string()) })),
            list_fn: Box::new(move |input| {
                calls_l.lock().unwrap().push(input.clone());
                let loc = loc_l.clone();
                Box::pin(async move {
                    let data = if input.path == "/repo" {
                        vec![
                            PickerApiEntry {
                                path: "./".to_string(),
                                r#type: PickerNodeType::Directory,
                            },
                            PickerApiEntry {
                                path: "../sibling/".to_string(),
                                r#type: PickerNodeType::Directory,
                            },
                        ]
                    } else {
                        vec![PickerApiEntry {
                            path: "../sibling/src/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }]
                    };
                    Ok(PickerApiResponse {
                        location: loc,
                        data,
                    })
                })
            }),
        };

        assert_eq!(
            list_picker_directory(&api, location.clone(), "/repo")
                .await
                .unwrap(),
            vec![
                PickerDirectoryEntry {
                    name: "current".to_string(),
                    absolute: "/repo/current".to_string(),
                    r#type: PickerNodeType::Directory,
                },
                PickerDirectoryEntry {
                    name: "sibling".to_string(),
                    absolute: "/repo/sibling".to_string(),
                    r#type: PickerNodeType::Directory,
                },
            ]
        );
        assert_eq!(
            list_picker_directory(&api, location.clone(), "/repo/sibling")
                .await
                .unwrap(),
            vec![PickerDirectoryEntry {
                name: "src".to_string(),
                absolute: "/repo/sibling/src".to_string(),
                r#type: PickerNodeType::Directory,
            }]
        );
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                PickerListInput {
                    location: location.clone(),
                    path: "/repo".to_string(),
                },
                PickerListInput {
                    location,
                    path: "/repo/sibling".to_string(),
                },
            ]
        );
    }

    #[tokio::test]
    async fn uses_listings_for_typed_searches_outside_the_current_location() {
        let calls = Arc::new(Mutex::new(Vec::<PickerListInput>::new()));
        let calls_l = Arc::clone(&calls);
        let location = PickerLocation {
            directory: "/repo/current".to_string(),
            workspace: Some("workspace_1".to_string()),
        };
        let loc_l = location.clone();
        let api = Arc::new(MockFileApi {
            find_fn: Box::new(|_| {
                Box::pin(async { Err("outside searches must not change location".to_string()) })
            }),
            list_fn: Box::new(move |input| {
                calls_l.lock().unwrap().push(input);
                let loc = loc_l.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![PickerApiEntry {
                            path: "../sibling/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
        });

        let loc_arg = location.clone();
        let search = create_directory_search(DirectorySearchArgs {
            api,
            home: Box::new(|| "/home/luke".to_string()),
            base: Box::new(|| Some("/repo".to_string())),
            location: Box::new(move || Some(loc_arg.clone())),
        });

        assert_eq!(search.search("sib").await, vec!["/repo/sibling"]);
        assert_eq!(
            *calls.lock().unwrap(),
            vec![PickerListInput {
                location,
                path: "/repo".to_string(),
            }]
        );
    }

    #[tokio::test]
    async fn keeps_literal_tilde_directory_names_in_server_listing_and_search_results() {
        let location = PickerLocation {
            directory: "/repo".to_string(),
            workspace: None,
        };
        let loc_l = location.clone();
        let loc_f = location.clone();
        let api = Arc::new(MockFileApi {
            list_fn: Box::new(move |_| {
                let loc = loc_l.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![PickerApiEntry {
                            path: "~/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
            find_fn: Box::new(move |_| {
                let loc = loc_f.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![PickerApiEntry {
                            path: "~/nested/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
        });

        assert_eq!(
            list_picker_directory(api.as_ref(), location.clone(), "/repo")
                .await
                .unwrap(),
            vec![PickerDirectoryEntry {
                name: "~".to_string(),
                absolute: "/repo/~".to_string(),
                r#type: PickerNodeType::Directory,
            }]
        );

        let loc_arg = location.clone();
        let search = create_directory_search(DirectorySearchArgs {
            api,
            home: Box::new(|| "/home/user".to_string()),
            base: Box::new(|| Some("/repo".to_string())),
            location: Box::new(move || Some(loc_arg.clone())),
        });

        assert_eq!(search.search("nested").await, vec!["/repo/~/nested"]);
    }

    #[tokio::test]
    async fn discards_stale_typed_results_without_changing_the_request_location() {
        let location = PickerLocation {
            directory: "/repo".to_string(),
            workspace: None,
        };
        let gate = Arc::new(Notify::new());
        let gate_f = Arc::clone(&gate);
        let calls = Arc::new(Mutex::new(Vec::<PickerFindInput>::new()));
        let calls_f = Arc::clone(&calls);
        let loc_f = location.clone();

        let api = Arc::new(MockFileApi {
            find_fn: Box::new(move |input| {
                calls_f.lock().unwrap().push(input.clone());
                let loc = loc_f.clone();
                let gate = Arc::clone(&gate_f);
                Box::pin(async move {
                    if input.query == "old" {
                        gate.notified().await;
                        return Ok(PickerApiResponse {
                            location: loc,
                            data: vec![PickerApiEntry {
                                path: "old/".to_string(),
                                r#type: PickerNodeType::Directory,
                            }],
                        });
                    }
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![PickerApiEntry {
                            path: "new/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
            list_fn: Box::new(|_| Box::pin(async { Err("unused".to_string()) })),
        });

        let loc_arg = location.clone();
        let search = Arc::new(create_directory_search(DirectorySearchArgs {
            api,
            home: Box::new(|| "/home/luke".to_string()),
            base: Box::new(|| Some("/repo".to_string())),
            location: Box::new(move || Some(loc_arg.clone())),
        }));

        let s1 = Arc::clone(&search);
        let stale = tokio::spawn(async move { s1.search("old").await });
        while calls.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        assert_eq!(search.search("new").await, vec!["/repo/new"]);
        gate.notify_waiters();
        assert!(stale.await.unwrap().is_empty());
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                PickerFindInput {
                    location: location.clone(),
                    query: "old".to_string(),
                    r#type: PickerNodeType::Directory,
                    limit: 50,
                },
                PickerFindInput {
                    location,
                    query: "new".to_string(),
                    r#type: PickerNodeType::Directory,
                    limit: 50,
                },
            ]
        );
    }

    #[tokio::test]
    async fn maps_server_native_drive_and_share_paths_without_rebasing_the_location() {
        let calls = Arc::new(Mutex::new(Vec::<PickerListInput>::new()));
        let calls_l = Arc::clone(&calls);
        let api = MockFileApi {
            find_fn: Box::new(|_| Box::pin(async { Err("unused".to_string()) })),
            list_fn: Box::new(move |input| {
                calls_l.lock().unwrap().push(input.clone());
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: input.location,
                        data: vec![PickerApiEntry {
                            path: "../sibling/".to_string(),
                            r#type: PickerNodeType::Directory,
                        }],
                    })
                })
            }),
        };

        let drive = PickerLocation {
            directory: r"C:\Repo\Current".to_string(),
            workspace: Some("workspace_1".to_string()),
        };
        assert_eq!(
            list_picker_directory(&api, drive.clone(), "c:/repo")
                .await
                .unwrap(),
            vec![PickerDirectoryEntry {
                name: "sibling".to_string(),
                r#type: PickerNodeType::Directory,
                absolute: "C:/Repo/sibling".to_string(),
            }]
        );

        let share = PickerLocation {
            directory: r"\\Server\Share\Current".to_string(),
            workspace: Some("workspace_2".to_string()),
        };
        assert_eq!(
            list_picker_directory(&api, share.clone(), "//server/share")
                .await
                .unwrap(),
            vec![PickerDirectoryEntry {
                name: "sibling".to_string(),
                r#type: PickerNodeType::Directory,
                absolute: "//Server/Share/sibling".to_string(),
            }]
        );
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                PickerListInput {
                    location: drive,
                    path: "c:/repo".to_string(),
                },
                PickerListInput {
                    location: share,
                    path: "//server/share".to_string(),
                },
            ]
        );
    }

    #[tokio::test]
    async fn directory_search_fallbacks_cover_empty_and_typed_queries() {
        let home = PickerLocation {
            directory: "/home/luke".to_string(),
            workspace: None,
        };
        let projects: Vec<PickerApiEntry> = (0..60)
            .map(|i| PickerApiEntry {
                path: format!("project-{i}/"),
                r#type: PickerNodeType::Directory,
            })
            .collect();

        // Case 1: keeps indexed results for servers that support empty search
        {
            let listed = Arc::new(Mutex::new(Vec::<String>::new()));
            let listed_l = Arc::clone(&listed);
            let loc = home.clone();
            let api = Arc::new(MockFileApi {
                find_fn: Box::new(move |_| {
                    let loc = loc.clone();
                    Box::pin(async move {
                        Ok(PickerApiResponse {
                            location: loc,
                            data: vec![PickerApiEntry {
                                path: "projects/".to_string(),
                                r#type: PickerNodeType::Directory,
                            }],
                        })
                    })
                }),
                list_fn: Box::new(move |input| {
                    listed_l.lock().unwrap().push(input.location.directory);
                    Box::pin(async { Err("should not list".to_string()) })
                }),
            });
            let loc_arg = home.clone();
            let search = create_directory_search(DirectorySearchArgs {
                api,
                home: Box::new(|| "/home/luke".to_string()),
                base: Box::new(|| Some("/home/luke".to_string())),
                location: Box::new(move || Some(loc_arg.clone())),
            });
            assert_eq!(search.search("").await, vec!["/home/luke/projects"]);
            assert!(listed.lock().unwrap().is_empty());
        }

        // Case 2: lists the default directory when empty search is unsupported
        {
            let listed = Arc::new(Mutex::new(Vec::<String>::new()));
            let listed_l = Arc::clone(&listed);
            let loc_f = home.clone();
            let loc_l = home.clone();
            let mut list_data = projects.clone();
            list_data.push(PickerApiEntry {
                path: "README.md".to_string(),
                r#type: PickerNodeType::File,
            });
            let api = Arc::new(MockFileApi {
                find_fn: Box::new(move |_| {
                    let loc = loc_f.clone();
                    Box::pin(async move {
                        Ok(PickerApiResponse {
                            location: loc,
                            data: vec![],
                        })
                    })
                }),
                list_fn: Box::new(move |input| {
                    listed_l.lock().unwrap().push(input.location.directory);
                    let loc = loc_l.clone();
                    let data = list_data.clone();
                    Box::pin(async move {
                        Ok(PickerApiResponse {
                            location: loc,
                            data,
                        })
                    })
                }),
            });
            let loc_arg = home.clone();
            let search = create_directory_search(DirectorySearchArgs {
                api,
                home: Box::new(|| "/home/luke".to_string()),
                base: Box::new(|| Some("/home/luke".to_string())),
                location: Box::new(move || Some(loc_arg.clone())),
            });
            let expected: Vec<String> = (0..60).map(|i| format!("/home/luke/project-{i}")).collect();
            assert_eq!(search.search("").await, expected);
            assert_eq!(*listed.lock().unwrap(), vec!["/home/luke"]);
        }

        // Case 3: matches the default directory listing when typed search is unsupported
        {
            let listed = Arc::new(Mutex::new(Vec::<String>::new()));
            let listed_l = Arc::clone(&listed);
            let loc_f = home.clone();
            let loc_l = home.clone();
            let api = Arc::new(MockFileApi {
                find_fn: Box::new(move |_| {
                    let loc = loc_f.clone();
                    Box::pin(async move {
                        Ok(PickerApiResponse {
                            location: loc,
                            data: vec![],
                        })
                    })
                }),
                list_fn: Box::new(move |input| {
                    listed_l.lock().unwrap().push(input.location.directory);
                    let loc = loc_l.clone();
                    Box::pin(async move {
                        Ok(PickerApiResponse {
                            location: loc,
                            data: vec![
                                PickerApiEntry {
                                    path: "Documents/".to_string(),
                                    r#type: PickerNodeType::Directory,
                                },
                                PickerApiEntry {
                                    path: "Downloads/".to_string(),
                                    r#type: PickerNodeType::Directory,
                                },
                            ],
                        })
                    })
                }),
            });
            let loc_arg = home.clone();
            let search = create_directory_search(DirectorySearchArgs {
                api,
                home: Box::new(|| "/home/luke".to_string()),
                base: Box::new(|| Some("/home/luke".to_string())),
                location: Box::new(move || Some(loc_arg.clone())),
            });
            assert_eq!(search.search("documents").await, vec!["/home/luke/Documents"]);
            assert_eq!(*listed.lock().unwrap(), vec!["/home/luke"]);
        }
    }

    #[tokio::test]
    async fn searches_from_an_absolute_root_without_a_default_base() {
        let location = PickerLocation {
            directory: "/".to_string(),
            workspace: None,
        };
        let directories = Arc::new(Mutex::new(Vec::<String>::new()));
        let dirs_l = Arc::clone(&directories);
        let loc_l = location.clone();

        let api = Arc::new(MockFileApi {
            find_fn: Box::new(|_| Box::pin(async { Err("unused".to_string()) })),
            list_fn: Box::new(move |input| {
                dirs_l.lock().unwrap().push(input.location.directory);
                let loc = loc_l.clone();
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: loc,
                        data: vec![
                            PickerApiEntry {
                                path: "Users/".to_string(),
                                r#type: PickerNodeType::Directory,
                            },
                            PickerApiEntry {
                                path: "tmp/".to_string(),
                                r#type: PickerNodeType::Directory,
                            },
                        ],
                    })
                })
            }),
        });

        let loc_arg = location.clone();
        let search = create_directory_search(DirectorySearchArgs {
            api,
            home: Box::new(String::new),
            base: Box::new(|| None),
            location: Box::new(move || Some(loc_arg.clone())),
        });

        assert_eq!(search.search("/").await, vec!["/Users", "/tmp"]);
        assert_eq!(*directories.lock().unwrap(), vec!["/"]);
    }

    #[test]
    fn identifies_the_next_directory_level_to_preload_once_for_every_expanded_directory() {
        assert_eq!(
            preload_tree_directories(
                "src/",
                &[
                    node("components", PickerNodeType::Directory),
                    node("index.ts", PickerNodeType::File),
                    node("utils", PickerNodeType::Directory),
                ]
            ),
            vec!["src/components/", "src/utils/"]
        );

        let mut advanced = HashSet::new();
        assert!(advance_tree_preload(&mut advanced, ""));
        assert!(!advance_tree_preload(&mut advanced, ""));
        assert!(advance_tree_preload(&mut advanced, "repos/"));
    }

    #[tokio::test]
    async fn limits_background_tasks_and_prioritizes_newly_requested_work() {
        let queue = create_priority_task_queue::<()>(2);
        let first_gate = Arc::new(Notify::new());
        let second_gate = Arc::new(Notify::new());
        let opened_gate = Arc::new(Notify::new());
        let started = Arc::new(Mutex::new(Vec::<String>::new()));
        let active = Arc::new(Mutex::new(0usize));
        let maximum = Arc::new(Mutex::new(0usize));

        let make_task = |name: &'static str, gate: Option<Arc<Notify>>| {
            let started = Arc::clone(&started);
            let active = Arc::clone(&active);
            let maximum = Arc::clone(&maximum);
            move || async move {
                started.lock().unwrap().push(name.to_string());
                {
                    let mut a = active.lock().unwrap();
                    *a += 1;
                    let mut m = maximum.lock().unwrap();
                    if *a > *m {
                        *m = *a;
                    }
                }
                if let Some(g) = gate {
                    g.notified().await;
                }
                *active.lock().unwrap() -= 1;
            }
        };

        let r1 = queue.schedule(
            "first",
            TaskPriority::Background,
            make_task("first", Some(Arc::clone(&first_gate))),
        );
        let r2 = queue.schedule(
            "second",
            TaskPriority::Background,
            make_task("second", Some(Arc::clone(&second_gate))),
        );
        let r3 = queue.schedule(
            "preload",
            TaskPriority::Background,
            make_task("preload", None),
        );
        let r4 = queue.schedule(
            "opened",
            TaskPriority::User,
            make_task("opened", Some(Arc::clone(&opened_gate))),
        );

        while started.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }
        assert_eq!(*started.lock().unwrap(), vec!["first", "second"]);

        first_gate.notify_waiters();
        r1.await;
        while started.lock().unwrap().len() < 3 {
            tokio::task::yield_now().await;
        }
        assert_eq!(*started.lock().unwrap(), vec!["first", "second", "opened"]);

        opened_gate.notify_waiters();
        second_gate.notify_waiters();
        let (_, _, _) = tokio::join!(r2, r3, r4);
        assert_eq!(
            *started.lock().unwrap(),
            vec!["first", "second", "opened", "preload"]
        );
        assert_eq!(*maximum.lock().unwrap(), 2);
    }

    #[test]
    fn active_tree_navigation_and_scroll_and_suggestion_wrapping() {
        assert!(active_tree_navigation(3, 3));
        assert!(!active_tree_navigation(2, 3));

        assert_eq!(next_tree_scroll_top(100.0, 40.0, 500.0, 200.0), 140.0);
        assert_eq!(next_tree_scroll_top(10.0, -40.0, 500.0, 200.0), 0.0);
        assert_eq!(next_tree_scroll_top(290.0, 40.0, 500.0, 200.0), 300.0);

        assert_eq!(next_suggestion_index(-1, 1, 4), 0);
        assert_eq!(next_suggestion_index(3, 1, 4), 0);
        assert_eq!(next_suggestion_index(0, -1, 4), 3);
        assert_eq!(next_suggestion_index(0, 1, 0), -1);
    }
}
