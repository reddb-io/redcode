//! 1:1 port of `packages/app/src/workspaces/selection/dialog.tsx`.
//!
//! Headless directory/file picker dialog controller, snapshot source, suggestion search,
//! keyboard handling, virtual tree state, and confirmation logic (Rule 6: no JSX/DOM/CSS).

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::registry::ServerConnectionAny;
use crate::runtime::server::types::Path as ServerPath;
use crate::schema::location::Ref as LocationRef;
use crate::workspaces::selection::domain::{
    DirectorySearch, DirectorySearchArgs, PickerFileApi, PickerFindInput, PickerLocation,
    PickerMode, PickerModeKind, PickerNodeType, PickerSuggestionsResult, PickerTreeNode,
    PriorityTaskQueue, TaskPriority, absolute_tree_path, active_tree_navigation,
    advance_tree_preload, clean_picker_input, create_directory_search, create_priority_task_queue,
    current_picker_suggestions, display_picker_path, list_picker_directory, next_suggestion_index,
    next_tree_scroll_top, picker_absolute_input, picker_absolute_path, picker_file_search_query,
    picker_mode, picker_parent, picker_relative_path, picker_root, preload_tree_directories,
};
use crate::workspaces::selection::picker::{DirectoryPickerCallback, DirectoryPickerSelection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub type LocationFuture = Pin<Box<dyn Future<Output = Result<PickerLocation, String>> + Send>>;
pub type SnapshotListener = Arc<dyn Fn() + Send + Sync>;
pub type ModalCloseCallback = Arc<dyn Fn() + Send + Sync>;

type ListingResult = Option<Vec<PickerTreeNode>>;

const DEFAULT_TITLE_EN: &str = "Open project";
const DEFAULT_SELECT_FILE_EN: &str = "Select file";
const DEFAULT_SELECT_FOLDER_EN: &str = "Select folder";

/// Props for [`create_directory_picker_services`] and [`DirectoryPickerDialog`],
/// matching `DirectoryPickerDialogProps` in `dialog.tsx`.
#[derive(Clone)]
pub struct DirectoryPickerDialogProps {
    pub title: Option<String>,
    pub multiple: Option<bool>,
    pub on_select: DirectoryPickerCallback,
    pub server: ServerConnectionAny,
    pub location: Option<LocationRef>,
    pub mode: Option<PickerModeKind>,
    pub start: Option<String>,
}

/// SDK surface required by the directory picker dialog (`sdk.api.file` + `sdk.api.location.get`).
pub trait DirectoryPickerApi: PickerFileApi {
    fn get_location(&self) -> LocationFuture;
}

/// Modal open/close handle required by [`create_directory_picker_services`] (`useNativeDialog`).
pub trait DirectoryPickerModal: Send + Sync {
    fn open(&self) -> bool;
    fn close(&self);
}

/// Default in-memory [`DirectoryPickerModal`] implementation for headless/GPUI dialog hosts.
#[derive(Clone)]
pub struct NativeDialogHandle {
    open: Arc<AtomicBool>,
    on_close: Option<ModalCloseCallback>,
}

impl Default for NativeDialogHandle {
    fn default() -> Self {
        Self::new(None)
    }
}

impl NativeDialogHandle {
    pub fn new(on_close: Option<ModalCloseCallback>) -> Self {
        Self {
            open: Arc::new(AtomicBool::new(true)),
            on_close,
        }
    }
}

impl DirectoryPickerModal for NativeDialogHandle {
    fn open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    fn close(&self) {
        if self.open.swap(false, Ordering::SeqCst)
            && let Some(on_close) = &self.on_close
        {
            on_close();
        }
    }
}

/// Runtime dependencies injected into [`create_directory_picker_services`].
pub struct DirectoryPickerDependencies<
    A: DirectoryPickerApi + 'static,
    M: DirectoryPickerModal = NativeDialogHandle,
> {
    pub api: Arc<A>,
    pub path: ServerPath,
    pub modal: Arc<M>,
    pub language: LanguageContext,
}

/// Reactive dialog store state matching the SolidJS store in `dialog.tsx`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPickerState {
    pub root: String,
    pub input: String,
    pub selected: String,
    pub suggestions_open: bool,
    pub active_suggestion: isize,
    pub loading: bool,
    pub error: bool,
    pub root_valid: bool,
    pub mounted: bool,
}

impl Default for DirectoryPickerState {
    fn default() -> Self {
        Self {
            root: String::new(),
            input: String::new(),
            selected: String::new(),
            suggestions_open: false,
            active_suggestion: -1,
            loading: false,
            error: false,
            root_valid: false,
            mounted: false,
        }
    }
}

/// Raw suggestion item before snapshot display formatting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerSuggestion {
    pub absolute: String,
    #[serde(rename = "type")]
    pub r#type: PickerNodeType,
}

/// Display-ready suggestion item exposed on [`DirectoryPickerSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerSuggestionItem {
    pub absolute: String,
    #[serde(rename = "type")]
    pub r#type: PickerNodeType,
    pub label: String,
}

/// Headless scroll geometry for the virtualized file tree viewport (`scrollTree`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TreeScrollViewport {
    pub scroll_top: f64,
    pub scroll_height: f64,
    pub client_height: f64,
}

/// Keyboard input event handled by [`DirectoryPickerServices::handle_input_key`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerKeyEvent {
    pub key: String,
    pub shift_key: bool,
}

impl PickerKeyEvent {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            shift_key: false,
        }
    }

    pub fn with_shift(key: impl Into<String>, shift_key: bool) -> Self {
        Self {
            key: key.into(),
            shift_key,
        }
    }
}

/// Result of handling an input keyboard event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerKeyOutcome {
    Ignored,
    Handled {
        prevent_default: bool,
        navigate_to: Option<String>,
    },
}

/// External store snapshot matching `services.snapshot` in `dialog.tsx`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPickerSnapshot {
    pub open: bool,
    pub title: String,
    pub action: String,
    pub state: DirectoryPickerState,
    pub result: Option<String>,
    pub suggestions: Vec<PickerSuggestionItem>,
}

#[derive(Clone)]
struct ListingSlot {
    rx: watch::Receiver<Option<ListingResult>>,
}

impl ListingSlot {
    async fn wait(&self) -> ListingResult {
        let mut rx = self.rx.clone();
        loop {
            if let Some(value) = rx.borrow().clone() {
                return value;
            }
            if rx.changed().await.is_err() {
                return None;
            }
        }
    }
}

struct ServicesInner {
    state: DirectoryPickerState,
    server_path: ServerPath,
    prop_location: Option<LocationRef>,
    prop_start: Option<String>,
    fallback_path: Option<PickerLocation>,
    fallback_loaded: bool,
    policy: PickerMode,
    suggestions: Option<PickerSuggestionsResult<PickerSuggestion>>,
    suggestions_generation: u64,
    listings: HashMap<String, ListingSlot>,
    advanced: HashSet<String>,
    navigation: u64,
    tree_paths: Vec<String>,
    tree_path_set: HashSet<String>,
    tree_viewport: Option<TreeScrollViewport>,
}

impl ServicesInner {
    fn home(&self) -> String {
        self.server_path.home.clone()
    }

    fn location(&self) -> Option<PickerLocation> {
        if let Some(loc) = &self.prop_location {
            return Some(PickerLocation {
                directory: loc.directory.as_str().to_owned(),
                workspace: None,
            });
        }
        self.fallback_path.as_ref().map(|loc| PickerLocation {
            directory: loc.directory.clone(),
            workspace: None,
        })
    }

    fn start(&self) -> Option<String> {
        non_empty(self.prop_start.as_deref())
            .or_else(|| non_empty(Some(self.server_path.home.as_str())))
            .or_else(|| non_empty(self.prop_location.as_ref().map(|l| l.directory.as_str())))
            .or_else(|| non_empty(Some(self.server_path.directory.as_str())))
            .or_else(|| non_empty(self.fallback_path.as_ref().map(|l| l.directory.as_str())))
            .map(str::to_owned)
    }

    fn current_suggestions(&self) -> &[PickerSuggestion] {
        current_picker_suggestions(self.suggestions.as_ref(), &self.state.input)
    }

    fn active_suggestion_value(&self) -> Option<PickerSuggestion> {
        let items = self.current_suggestions();
        let active = usize::try_from(self.state.active_suggestion)
            .ok()
            .and_then(|idx| items.get(idx));
        active.or_else(|| items.first()).cloned()
    }

    fn add_tree_paths(&mut self, paths: Vec<String>) {
        if !self.state.mounted {
            return;
        }
        for path in paths {
            if self.tree_path_set.insert(path.clone()) {
                self.tree_paths.push(path);
            }
        }
    }

    fn reset_tree_paths(&mut self) {
        self.tree_paths.clear();
        self.tree_path_set.clear();
    }
}

struct ServicesShared<A: DirectoryPickerApi + 'static, M: DirectoryPickerModal> {
    title: Option<String>,
    multiple: bool,
    server: ServerConnectionAny,
    on_select: DirectoryPickerCallback,
    api: Arc<A>,
    modal: Arc<M>,
    language: LanguageContext,
    search: DirectorySearch<A>,
    loads: PriorityTaskQueue<ListingResult>,
    inner: Arc<Mutex<ServicesInner>>,
    listeners: Mutex<Vec<(u64, SnapshotListener)>>,
    next_listener_id: Mutex<u64>,
}

/// Headless controller returned by [`create_directory_picker_services`].
pub struct DirectoryPickerServices<
    A: DirectoryPickerApi + 'static,
    M: DirectoryPickerModal = NativeDialogHandle,
> {
    shared: Arc<ServicesShared<A, M>>,
}

impl<A: DirectoryPickerApi + 'static, M: DirectoryPickerModal> Clone
    for DirectoryPickerServices<A, M>
{
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|s| !s.is_empty())
}

fn translate_or(language: &LanguageContext, key: &str, fallback: &str) -> String {
    let translated = language.t(key, None);
    if translated == key {
        fallback.to_owned()
    } else {
        translated
    }
}

fn dedup_suggestions(items: Vec<PickerSuggestion>, limit: usize) -> Vec<PickerSuggestion> {
    // Matches `Array.from(new Map(results.map((r) => [r.absolute, r])).values()).slice(0, 8)`:
    // retains the first insertion index while updating the value on duplicate keys.
    let mut deduped: Vec<PickerSuggestion> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for item in items {
        if let Some(&idx) = positions.get(&item.absolute) {
            deduped[idx] = item;
        } else {
            positions.insert(item.absolute.clone(), deduped.len());
            deduped.push(item);
        }
    }
    deduped.truncate(limit);
    deduped
}

impl<A: DirectoryPickerApi + 'static, M: DirectoryPickerModal + 'static>
    DirectoryPickerServices<A, M>
{
    fn notify(&self) {
        let listeners: Vec<SnapshotListener> = self
            .shared
            .listeners
            .lock()
            .unwrap()
            .iter()
            .map(|(_, cb)| Arc::clone(cb))
            .collect();
        for listener in listeners {
            listener();
        }
    }

    pub fn server(&self) -> &ServerConnectionAny {
        &self.shared.server
    }

    pub fn language(&self) -> &LanguageContext {
        &self.shared.language
    }

    /// Subscribes to snapshot changes; returns a listener ID that can be passed to [`Self::unsubscribe`].
    pub fn subscribe(&self, listener: SnapshotListener) -> u64 {
        let mut next = self.shared.next_listener_id.lock().unwrap();
        *next += 1;
        let id = *next;
        self.shared.listeners.lock().unwrap().push((id, listener));
        id
    }

    pub fn unsubscribe(&self, id: u64) {
        self.shared
            .listeners
            .lock()
            .unwrap()
            .retain(|(existing, _)| *existing != id);
    }

    /// Computes the current UI snapshot matching `services.snapshot.getSnapshot()`.
    pub fn snapshot(&self) -> DirectoryPickerSnapshot {
        let inner = self.shared.inner.lock().unwrap();
        let home = inner.home();
        let title = self.shared.title.clone().unwrap_or_else(|| {
            translate_or(
                &self.shared.language,
                "command.project.open",
                DEFAULT_TITLE_EN,
            )
        });
        let action = match inner.policy.action {
            PickerModeKind::File => translate_or(
                &self.shared.language,
                "dialog.directory.action.selectFile",
                DEFAULT_SELECT_FILE_EN,
            ),
            PickerModeKind::Directory => translate_or(
                &self.shared.language,
                "dialog.directory.action.selectFolder",
                DEFAULT_SELECT_FOLDER_EN,
            ),
        };
        let result = inner.policy.result(
            &inner.state.root,
            &inner.state.selected,
            inner.state.root_valid,
        );
        let suggestions = inner
            .current_suggestions()
            .iter()
            .map(|suggestion| {
                let mut label = display_picker_path(&suggestion.absolute, &inner.state.input, &home);
                if suggestion.r#type == PickerNodeType::Directory {
                    label.push('/');
                }
                PickerSuggestionItem {
                    absolute: suggestion.absolute.clone(),
                    r#type: suggestion.r#type,
                    label,
                }
            })
            .collect();

        DirectoryPickerSnapshot {
            open: self.shared.modal.open(),
            title,
            action,
            state: inner.state.clone(),
            result,
            suggestions,
        }
    }

    pub fn state(&self) -> DirectoryPickerState {
        self.shared.inner.lock().unwrap().state.clone()
    }

    pub fn tree_paths(&self) -> Vec<String> {
        self.shared.inner.lock().unwrap().tree_paths.clone()
    }

    pub fn tree_scroll_top(&self) -> Option<f64> {
        let inner = self.shared.inner.lock().unwrap();
        if !inner.state.mounted {
            return None;
        }
        inner.tree_viewport.map(|vp| vp.scroll_top)
    }

    pub fn set_tree_viewport(&self, viewport: Option<TreeScrollViewport>) {
        self.shared.inner.lock().unwrap().tree_viewport = viewport;
    }

    pub fn set_server_path(&self, path: ServerPath) {
        self.shared.inner.lock().unwrap().server_path = path;
        self.notify();
    }

    /// Resolves the fallback location via `sdk.api.location.get()` when `props.location` is omitted.
    pub async fn load_fallback_location(&self) -> Option<PickerLocation> {
        {
            let inner = self.shared.inner.lock().unwrap();
            if inner.prop_location.is_some() || inner.fallback_loaded {
                return inner.location();
            }
        }

        let fetched = self.shared.api.get_location().await.ok();
        let resolved = {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.fallback_loaded = true;
            inner.fallback_path = fetched;
            inner.location()
        };
        self.notify();
        resolved
    }

    /// Reactive initial navigation effect (`createEffect` in `dialog.tsx`).
    /// Navigates to `start()` once `mounted`, `start()`, and `location()` are ready and `root` is empty.
    pub async fn sync_initial_navigation(&self) -> bool {
        let target = {
            let inner = self.shared.inner.lock().unwrap();
            if !inner.state.mounted || !inner.state.root.is_empty() || inner.location().is_none() {
                None
            } else {
                inner.start()
            }
        };
        let Some(path) = target else {
            return false;
        };
        self.navigate(&path).await
    }

    /// Loads fallback location (if needed) and executes the initial navigation effect if mounted.
    pub async fn initialize(&self) -> bool {
        let _ = self.load_fallback_location().await;
        self.sync_initial_navigation().await
    }

    /// Mounts the headless virtual tree (`mountTree`) and marks `state.mounted = true`.
    pub fn mount_tree(&self) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.reset_tree_paths();
            inner.state.mounted = true;
        }
        self.notify();
    }

    /// Mounts the headless virtual tree and performs initial fallback lookup + navigation.
    pub async fn mount_and_initialize(&self) -> bool {
        self.mount_tree();
        self.initialize().await
    }

    /// Unmounts and cleans up the virtual tree (`mountTree` cleanup / `onCleanup`).
    pub fn unmount_tree(&self) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.reset_tree_paths();
            inner.tree_viewport = None;
            inner.state.mounted = false;
        }
        self.notify();
    }

    /// Alias matching `onCleanup(() => tree?.cleanUp())`.
    pub fn cleanup(&self) {
        self.unmount_tree();
    }

    /// Updates input value synchronously (`services.input(value)`).
    pub fn input(&self, value: &str) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.state.input = clean_picker_input(value);
            inner.state.selected.clear();
            inner.state.suggestions_open = true;
            inner.state.active_suggestion = -1;
        }
        self.notify();
    }

    /// Fetches and stores suggestions for the current `state.input` (`suggestions` resource).
    pub async fn refresh_suggestions(&self) -> Vec<PickerSuggestion> {
        let (value, root, home, include_files, location, token) = {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.suggestions_generation += 1;
            (
                inner.state.input.clone(),
                inner.state.root.clone(),
                inner.home(),
                inner.policy.include_files,
                inner.location(),
                inner.suggestions_generation,
            )
        };

        let result = self
            .compute_suggestions(&value, &root, &home, include_files, location)
            .await;

        let items = result.items.clone();
        let updated = {
            let mut inner = self.shared.inner.lock().unwrap();
            if inner.suggestions_generation == token {
                inner.suggestions = Some(result);
                true
            } else {
                false
            }
        };
        if updated {
            self.notify();
        }
        items
    }

    /// Convenience helper combining [`Self::input`] and [`Self::refresh_suggestions`].
    pub async fn input_and_search(&self, value: &str) -> Vec<PickerSuggestion> {
        self.input(value);
        self.refresh_suggestions().await
    }

    async fn compute_suggestions(
        &self,
        value: &str,
        root: &str,
        home: &str,
        include_files: bool,
        location: Option<PickerLocation>,
    ) -> PickerSuggestionsResult<PickerSuggestion> {
        let cleaned = clean_picker_input(value);
        let typed = cleaned.trim_end_matches('/');
        let current_display = display_picker_path(root, value, home);
        let current = current_display.trim_end_matches('/');

        if cleaned.is_empty() || (!root.is_empty() && typed == current) {
            return PickerSuggestionsResult {
                query: value.to_owned(),
                items: Vec::new(),
            };
        }

        let directories: Vec<PickerSuggestion> = self
            .shared
            .search
            .search(value)
            .await
            .into_iter()
            .map(|absolute| PickerSuggestion {
                absolute,
                r#type: PickerNodeType::Directory,
            })
            .collect();

        if !include_files {
            return PickerSuggestionsResult {
                query: value.to_owned(),
                items: directories.into_iter().take(5).collect(),
            };
        }

        let Some(loc) = location else {
            return PickerSuggestionsResult {
                query: value.to_owned(),
                items: directories.into_iter().take(5).collect(),
            };
        };
        let base = loc.directory.clone();
        if base.is_empty() {
            return PickerSuggestionsResult {
                query: value.to_owned(),
                items: directories.into_iter().take(5).collect(),
            };
        }

        let current_base = if root.is_empty() { base.as_str() } else { root };
        let Some(query) = picker_relative_path(
            Some(&base),
            &picker_absolute_input(&cleaned, home, current_base),
        ) else {
            return PickerSuggestionsResult {
                query: value.to_owned(),
                items: directories.into_iter().take(5).collect(),
            };
        };

        let files = self
            .shared
            .api
            .find(PickerFindInput {
                location: loc,
                query,
                r#type: PickerNodeType::File,
                limit: 20,
            })
            .await
            .map(|res| res.data)
            .unwrap_or_default();

        let mut results = directories;
        for entry in files {
            results.push(PickerSuggestion {
                absolute: picker_absolute_path(&entry.path, &base),
                r#type: PickerNodeType::File,
            });
        }

        PickerSuggestionsResult {
            query: value.to_owned(),
            items: dedup_suggestions(results, 8),
        }
    }

    pub fn active(&self, index: isize) {
        self.shared.inner.lock().unwrap().state.active_suggestion = index;
        self.notify();
    }

    pub fn hide_suggestions(&self) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.state.suggestions_open = false;
            inner.state.active_suggestion = -1;
        }
        self.notify();
    }

    /// Loads a tree directory node with priority queue scheduling, deduplication, and 1-level preload.
    pub async fn load(&self, path: &str, generation: u64, eager: bool) -> bool {
        let (ok, to_preload) = self.load_level(path, generation, eager).await;
        if !ok {
            return false;
        }
        for directory in to_preload {
            let services = self.clone();
            tokio::spawn(async move {
                let _ = services.load_level(&directory, generation, true).await;
            });
        }
        true
    }

    async fn load_level(&self, path: &str, generation: u64, eager: bool) -> (bool, Vec<String>) {
        let key = path.trim_end_matches('/').to_owned();
        let (absolute, existing_slot) = {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.state.error = false;
            let absolute = absolute_tree_path(&inner.state.root, &key);
            let existing = inner.listings.get(&key).cloned();
            (absolute, existing)
        };
        self.notify();

        let task_key = format!("{generation}:{key}");
        let slot = if let Some(existing) = existing_slot {
            if !eager {
                self.shared.loads.promote(&task_key);
            }
            existing
        } else {
            let (tx, rx) = watch::channel(None);
            let new_slot = ListingSlot { rx };
            {
                let mut inner = self.shared.inner.lock().unwrap();
                inner.listings.insert(key.clone(), new_slot.clone());
            }

            let inner_for_task = Arc::clone(&self.shared.inner);
            let api_for_task = Arc::clone(&self.shared.api);
            let priority = if eager {
                TaskPriority::Background
            } else {
                TaskPriority::User
            };
            let fut = self.shared.loads.schedule(task_key, priority, move || async move {
                let current_location = {
                    let inner = inner_for_task.lock().unwrap();
                    if !active_tree_navigation(generation, inner.navigation) {
                        return None;
                    }
                    inner.location()
                }?;

                list_picker_directory(api_for_task.as_ref(), current_location, &absolute)
                    .await
                    .ok()
                    .map(|entries| {
                        entries
                            .into_iter()
                            .map(|entry| PickerTreeNode {
                                name: entry.name,
                                r#type: entry.r#type,
                            })
                            .collect::<Vec<_>>()
                    })
            });

            tokio::spawn(async move {
                let result = fut.await;
                let _ = tx.send(Some(result));
            });

            new_slot
        };

        let nodes = slot.wait().await;

        let to_preload = {
            let mut inner = self.shared.inner.lock().unwrap();
            if !active_tree_navigation(generation, inner.navigation) {
                return (false, Vec::new());
            }

            let Some(nodes) = nodes else {
                inner.listings.remove(&key);
                if key.is_empty() {
                    inner.state.error = true;
                }
                drop(inner);
                self.notify();
                return (false, Vec::new());
            };

            let entries = inner.policy.entries(&key, &nodes);
            inner.add_tree_paths(entries);

            if !eager && advance_tree_preload(&mut inner.advanced, &key) {
                preload_tree_directories(&key, &nodes)
            } else {
                Vec::new()
            }
        };
        self.notify();

        (true, to_preload)
    }

    /// Navigates the picker to `path`, resetting tree state and loading its root listing.
    pub async fn navigate(&self, path: &str) -> bool {
        let token = {
            let mut inner = self.shared.inner.lock().unwrap();
            let home = inner.home();
            let base = if !inner.state.root.is_empty() {
                inner.state.root.clone()
            } else {
                inner.start().unwrap_or_else(|| home.clone())
            };
            let cleaned = clean_picker_input(path);
            let absolute = picker_absolute_input(&cleaned, &home, &base);
            let Some(value) = inner.policy.navigation(&absolute).filter(|v| !v.is_empty()) else {
                return false;
            };

            inner.navigation += 1;
            let token = inner.navigation;
            inner.state.loading = true;
            inner.state.root_valid = false;
            inner.state.selected.clear();
            inner.state.suggestions_open = false;
            inner.state.active_suggestion = -1;
            inner.state.root = value.clone();
            inner.state.input = display_picker_path(&value, &value, &home);
            inner.listings.clear();
            inner.advanced.clear();
            inner.reset_tree_paths();
            token
        };
        self.notify();

        let valid = self.load("", token, false).await;

        {
            let mut inner = self.shared.inner.lock().unwrap();
            if !active_tree_navigation(token, inner.navigation) {
                return false;
            }
            inner.state.root_valid = valid;
            inner.state.loading = false;
        }
        self.notify();
        valid
    }

    pub async fn home(&self) -> bool {
        let home = self.shared.inner.lock().unwrap().home();
        self.navigate(&home).await
    }

    pub async fn root(&self) -> bool {
        let target = {
            let inner = self.shared.inner.lock().unwrap();
            let root = picker_root(&inner.state.root);
            if root.is_empty() {
                inner.state.root.clone()
            } else {
                root
            }
        };
        self.navigate(&target).await
    }

    pub async fn parent(&self) -> bool {
        let target = {
            let inner = self.shared.inner.lock().unwrap();
            picker_parent(&inner.state.root)
        };
        self.navigate(&target).await
    }

    /// Tab-completes the active (or first) suggestion (`complete()` in `dialog.tsx`).
    pub fn complete(&self) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            let Some(matched) = inner.active_suggestion_value() else {
                return;
            };
            let home = inner.home();
            let value = display_picker_path(&matched.absolute, &inner.state.input, &home);
            inner.state.input =
                if matched.r#type == PickerNodeType::Directory && !value.ends_with('/') {
                    format!("{value}/")
                } else {
                    value
                };

            if matched.r#type == PickerNodeType::File {
                let query = picker_file_search_query(&inner.state.root, &matched.absolute, &home);
                inner.state.selected = inner
                    .policy
                    .selection(&inner.state.root, &query)
                    .unwrap_or_default();
                inner.state.suggestions_open = false;
                inner.state.active_suggestion = -1;
            }
        }
        self.notify();
    }

    /// Applies a suggestion synchronously if it is a file, or returns `Some(absolute)` if it
    /// is a directory requiring navigation.
    pub fn choose_suggestion_sync(&self, suggestion: &PickerSuggestion) -> Option<String> {
        if suggestion.r#type == PickerNodeType::Directory {
            return Some(suggestion.absolute.clone());
        }

        {
            let mut inner = self.shared.inner.lock().unwrap();
            let home = inner.home();
            inner.state.input = display_picker_path(&suggestion.absolute, &inner.state.input, &home);
            let query = picker_file_search_query(&inner.state.root, &suggestion.absolute, &home);
            inner.state.selected = inner
                .policy
                .selection(&inner.state.root, &query)
                .unwrap_or_default();
            inner.state.suggestions_open = false;
            inner.state.active_suggestion = -1;
        }
        self.notify();
        None
    }

    /// Chooses a suggestion: navigates to directories or selects files (`chooseSuggestion`).
    pub async fn choose_suggestion(&self, suggestion: &PickerSuggestion) -> bool {
        if let Some(target) = self.choose_suggestion_sync(suggestion) {
            return self.navigate(&target).await;
        }
        true
    }

    fn move_suggestion(&self, delta: isize) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.state.suggestions_open = true;
            let count = inner.current_suggestions().len();
            inner.state.active_suggestion =
                next_suggestion_index(inner.state.active_suggestion, delta, count);
        }
        self.notify();
    }

    fn apply_input_key(&self, event: &PickerKeyEvent) -> PickerKeyOutcome {
        match event.key.as_str() {
            "ArrowDown" => {
                self.move_suggestion(1);
                PickerKeyOutcome::Handled {
                    prevent_default: true,
                    navigate_to: None,
                }
            }
            "ArrowUp" => {
                self.move_suggestion(-1);
                PickerKeyOutcome::Handled {
                    prevent_default: true,
                    navigate_to: None,
                }
            }
            "Tab" => {
                if event.shift_key {
                    return PickerKeyOutcome::Ignored;
                }
                self.complete();
                PickerKeyOutcome::Handled {
                    prevent_default: true,
                    navigate_to: None,
                }
            }
            "Enter" => {
                let (suggestion, input) = {
                    let inner = self.shared.inner.lock().unwrap();
                    (inner.active_suggestion_value(), inner.state.input.clone())
                };
                let navigate_to = match suggestion {
                    Some(item) => self.choose_suggestion_sync(&item),
                    None => Some(input),
                };
                PickerKeyOutcome::Handled {
                    prevent_default: true,
                    navigate_to,
                }
            }
            _ => PickerKeyOutcome::Ignored,
        }
    }

    /// Synchronous key handler matching `handleInputKey(event)`; spawns navigation if a Tokio runtime is active.
    pub fn handle_input_key(&self, event: &PickerKeyEvent) -> PickerKeyOutcome {
        let outcome = self.apply_input_key(event);
        if let PickerKeyOutcome::Handled {
            navigate_to: Some(target),
            ..
        } = &outcome
            && tokio::runtime::Handle::try_current().is_ok()
        {
            let services = self.clone();
            let path = target.clone();
            tokio::spawn(async move {
                let _ = services.navigate(&path).await;
            });
        }
        outcome
    }

    /// Awaitable key handler that completes any triggered navigation before returning.
    pub async fn handle_input_key_async(&self, event: &PickerKeyEvent) -> PickerKeyOutcome {
        let outcome = self.apply_input_key(event);
        if let PickerKeyOutcome::Handled {
            navigate_to: Some(target),
            ..
        } = &outcome
        {
            let _ = self.navigate(target).await;
        }
        outcome
    }

    /// Handles virtual tree folder expansion (`onExpansionChange`).
    pub async fn on_expansion_change(&self, path: &str, expanded: bool) -> bool {
        if !expanded {
            return false;
        }
        let generation = self.shared.inner.lock().unwrap().navigation;
        self.load(path, generation, false).await
    }

    /// Handles virtual tree selection change (`onSelectionChange`).
    pub fn on_selection_change(&self, paths: &[String]) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            let selected = paths
                .last()
                .and_then(|path| inner.policy.selection(&inner.state.root, path))
                .unwrap_or_default();
            inner.state.selected = selected;
        }
        self.notify();
    }

    /// Scrolls the virtualized tree viewport by `delta_y` (`scrollTree(deltaY)`).
    pub fn scroll_tree(&self, delta_y: f64) -> bool {
        let moved = {
            let mut inner = self.shared.inner.lock().unwrap();
            if !inner.state.mounted {
                return false;
            }
            let Some(viewport) = inner.tree_viewport.as_mut() else {
                return false;
            };
            let next = next_tree_scroll_top(
                viewport.scroll_top,
                delta_y,
                viewport.scroll_height,
                viewport.client_height,
            );
            if next == viewport.scroll_top {
                false
            } else {
                viewport.scroll_top = next;
                true
            }
        };
        if moved {
            self.notify();
        }
        moved
    }

    /// Confirms the current selection, invokes `props.on_select`, and closes the modal (`resolve()`).
    pub fn resolve(&self) -> Option<DirectoryPickerSelection> {
        let path = {
            let inner = self.shared.inner.lock().unwrap();
            inner.policy.result(
                &inner.state.root,
                &inner.state.selected,
                inner.state.root_valid,
            )
        }?;

        let selection = if self.shared.multiple {
            DirectoryPickerSelection::Multiple(vec![path])
        } else {
            DirectoryPickerSelection::Single(path)
        };
        (self.shared.on_select)(Some(selection.clone()));
        self.shared.modal.close();
        self.notify();
        Some(selection)
    }

    /// Closes the modal (`close()`).
    pub fn close(&self) {
        self.shared.modal.close();
        self.notify();
    }
}

/// Builds headless directory picker dialog services matching `createDirectoryPickerServices`.
pub fn create_directory_picker_services<
    A: DirectoryPickerApi + 'static,
    M: DirectoryPickerModal,
>(
    props: DirectoryPickerDialogProps,
    deps: DirectoryPickerDependencies<A, M>,
) -> DirectoryPickerServices<A, M> {
    let policy = picker_mode(
        props.mode.unwrap_or(PickerModeKind::Directory),
        props.start.as_deref(),
    );

    let inner = Arc::new(Mutex::new(ServicesInner {
        state: DirectoryPickerState::default(),
        server_path: deps.path,
        prop_location: props.location,
        prop_start: props.start,
        fallback_path: None,
        fallback_loaded: false,
        policy,
        suggestions: None,
        suggestions_generation: 0,
        listings: HashMap::new(),
        advanced: HashSet::new(),
        navigation: 0,
        tree_paths: Vec::new(),
        tree_path_set: HashSet::new(),
        tree_viewport: None,
    }));

    let inner_for_location = Arc::clone(&inner);
    let inner_for_base = Arc::clone(&inner);
    let inner_for_home = Arc::clone(&inner);
    let search = create_directory_search(DirectorySearchArgs {
        api: Arc::clone(&deps.api),
        location: Box::new(move || inner_for_location.lock().unwrap().location()),
        base: Box::new(move || {
            let guard = inner_for_base.lock().unwrap();
            if !guard.state.root.is_empty() {
                Some(guard.state.root.clone())
            } else {
                guard.start()
            }
        }),
        home: Box::new(move || inner_for_home.lock().unwrap().home()),
    });

    let loads = create_priority_task_queue(3);

    DirectoryPickerServices {
        shared: Arc::new(ServicesShared {
            title: props.title,
            multiple: props.multiple.unwrap_or(false),
            server: props.server,
            on_select: props.on_select,
            api: deps.api,
            modal: deps.modal,
            language: deps.language,
            search,
            loads,
            inner,
            listeners: Mutex::new(Vec::new()),
            next_listener_id: Mutex::new(0),
        }),
    }
}

/// Headless container for `DirectoryPickerDialog` in `dialog.tsx`.
/// GPUI renders the dialog shell and controls via `reddb-io-design-system-gpui` using [`Self::services`].
pub struct DirectoryPickerDialog<
    A: DirectoryPickerApi + 'static,
    M: DirectoryPickerModal = NativeDialogHandle,
> {
    services: DirectoryPickerServices<A, M>,
}

impl<A: DirectoryPickerApi + 'static, M: DirectoryPickerModal> Clone
    for DirectoryPickerDialog<A, M>
{
    fn clone(&self) -> Self {
        Self {
            services: self.services.clone(),
        }
    }
}

impl<A: DirectoryPickerApi + 'static, M: DirectoryPickerModal + 'static>
    DirectoryPickerDialog<A, M>
{
    pub fn new(
        props: DirectoryPickerDialogProps,
        deps: DirectoryPickerDependencies<A, M>,
    ) -> Self {
        Self {
            services: create_directory_picker_services(props, deps),
        }
    }

    pub fn services(&self) -> &DirectoryPickerServices<A, M> {
        &self.services
    }

    pub fn snapshot(&self) -> DirectoryPickerSnapshot {
        self.services.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::ServerHttpBase;
    use crate::runtime::server::registry::ServerSidecar;
    use crate::schema::schema::AbsolutePath;
    use crate::workspaces::selection::domain::{PickerApiEntry, PickerApiResponse, PickerListInput};
    use tokio::sync::Notify;

    type ApiFuture = Pin<Box<dyn Future<Output = Result<PickerApiResponse, String>> + Send>>;
    type FindFn = Box<dyn Fn(PickerFindInput) -> ApiFuture + Send + Sync>;
    type ListFn = Box<dyn Fn(PickerListInput) -> ApiFuture + Send + Sync>;
    type LocationFn = Box<dyn Fn() -> LocationFuture + Send + Sync>;

    struct MockPickerApi {
        find_fn: FindFn,
        list_fn: ListFn,
        location_fn: LocationFn,
    }

    impl PickerFileApi for MockPickerApi {
        fn find(&self, input: PickerFindInput) -> ApiFuture {
            (self.find_fn)(input)
        }

        fn list(&self, input: PickerListInput) -> ApiFuture {
            (self.list_fn)(input)
        }
    }

    impl DirectoryPickerApi for MockPickerApi {
        fn get_location(&self) -> LocationFuture {
            (self.location_fn)()
        }
    }

    fn test_server() -> ServerConnectionAny {
        ServerConnectionAny::Sidecar(ServerSidecar {
            variant: "base".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn entry(path: &str, kind: PickerNodeType) -> PickerApiEntry {
        PickerApiEntry {
            path: path.to_owned(),
            r#type: kind,
        }
    }

    fn make_tree_api(
        fs: HashMap<String, Vec<PickerApiEntry>>,
        find_results: HashMap<String, Vec<PickerApiEntry>>,
        fallback_location: Option<PickerLocation>,
        list_calls: Arc<Mutex<Vec<String>>>,
    ) -> Arc<MockPickerApi> {
        let fs = Arc::new(fs);
        let find_results = Arc::new(find_results);
        Arc::new(MockPickerApi {
            find_fn: Box::new(move |input| {
                let find_results = Arc::clone(&find_results);
                Box::pin(async move {
                    let data = find_results
                        .get(&input.query)
                        .map(|entries| {
                            entries
                                .iter()
                                .filter(|entry| entry.r#type == input.r#type)
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    Ok(PickerApiResponse {
                        location: input.location,
                        data,
                    })
                })
            }),
            list_fn: Box::new(move |input| {
                let fs = Arc::clone(&fs);
                let list_calls = Arc::clone(&list_calls);
                Box::pin(async move {
                    list_calls.lock().unwrap().push(input.path.clone());
                    let Some(data) = fs.get(&input.path).cloned() else {
                        return Err(format!("missing directory: {}", input.path));
                    };
                    Ok(PickerApiResponse {
                        location: input.location,
                        data,
                    })
                })
            }),
            location_fn: Box::new(move || {
                let fallback = fallback_location.clone();
                Box::pin(async move { fallback.ok_or_else(|| "no fallback".to_owned()) })
            }),
        })
    }

    fn default_props(
        on_select: DirectoryPickerCallback,
    ) -> DirectoryPickerDialogProps {
        DirectoryPickerDialogProps {
            title: None,
            multiple: None,
            on_select,
            server: test_server(),
            location: None,
            mode: None,
            start: None,
        }
    }

    #[tokio::test]
    async fn initializes_from_fallback_location_and_preloads_child_directories_one_level_deep() {
        let mut fs = HashMap::new();
        fs.insert(
            "/home/user".to_owned(),
            vec![
                entry("/home/user/projects", PickerNodeType::Directory),
                entry("/home/user/notes.txt", PickerNodeType::File),
            ],
        );
        fs.insert(
            "/home/user/projects".to_owned(),
            vec![
                entry("/home/user/projects/redcode", PickerNodeType::Directory),
                entry("/home/user/projects/README.md", PickerNodeType::File),
            ],
        );
        fs.insert(
            "/home/user/projects/redcode".to_owned(),
            vec![entry(
                "/home/user/projects/redcode/crates",
                PickerNodeType::Directory,
            )],
        );

        let list_calls = Arc::new(Mutex::new(Vec::new()));
        let api = make_tree_api(
            fs,
            HashMap::new(),
            Some(PickerLocation {
                directory: "/home/user".to_owned(),
                workspace: None,
            }),
            Arc::clone(&list_calls),
        );

        let modal = Arc::new(NativeDialogHandle::default());
        let dialog = DirectoryPickerDialog::new(
            default_props(Arc::new(|_| {})),
            DirectoryPickerDependencies {
                api,
                path: ServerPath {
                    home: "/home/user".to_owned(),
                    directory: "/home/user/work".to_owned(),
                    ..ServerPath::default()
                },
                modal,
                language: LanguageContext::default(),
            },
        );
        let services = dialog.services();

        assert!(services.mount_and_initialize().await);

        // Allow background preload task(s) to finish.
        tokio::task::yield_now().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        let snap = services.snapshot();
        assert!(snap.open);
        assert_eq!(snap.title, "Open project");
        assert_eq!(snap.action, "Select folder");
        assert_eq!(snap.state.root, "/home/user");
        assert_eq!(snap.state.input, "~");
        assert!(snap.state.root_valid);
        assert!(!snap.state.loading);
        assert!(!snap.state.error);
        assert_eq!(snap.result.as_deref(), Some("/home/user"));

        // Directory mode includes directories only, and eager preload loads 1 level deep (projects/*)
        // without preloading projects/redcode/*.
        let paths = services.tree_paths();
        assert!(paths.contains(&"projects/".to_owned()));
        assert!(paths.contains(&"projects/redcode/".to_owned()));
        assert!(!paths.contains(&"notes.txt".to_owned()));
        assert!(!paths.contains(&"projects/redcode/crates/".to_owned()));

        // Expanding `projects/` advances preload to `projects/redcode/`.
        assert!(services.on_expansion_change("projects/", true).await);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(
            services
                .tree_paths()
                .contains(&"projects/redcode/crates/".to_owned())
        );
    }

    #[tokio::test]
    async fn suggestions_respect_mode_limits_dedup_and_stale_query_clearing() {
        let mut fs = HashMap::new();
        fs.insert(
            "/repo".to_owned(),
            vec![
                entry("/repo/src", PickerNodeType::Directory),
                entry("/repo/scripts", PickerNodeType::Directory),
                entry("/repo/specs", PickerNodeType::Directory),
                entry("/repo/samples", PickerNodeType::Directory),
                entry("/repo/schemas", PickerNodeType::Directory),
                entry("/repo/server", PickerNodeType::Directory),
            ],
        );

        let mut finds = HashMap::new();
        finds.insert(
            "s".to_owned(),
            vec![
                entry("src", PickerNodeType::File),
                entry("src/main.rs", PickerNodeType::File),
                entry("src/lib.rs", PickerNodeType::File),
                entry("scripts/build.sh", PickerNodeType::File),
            ],
        );

        // Directory mode caps at 5 directories and excludes files.
        let dir_api = make_tree_api(fs.clone(), finds.clone(), None, Arc::new(Mutex::new(Vec::new())));
        let mut dir_props = default_props(Arc::new(|_| {}));
        dir_props.location = Some(LocationRef {
            directory: AbsolutePath::new("/repo"),
            workspace_id: None,
        });
        dir_props.start = Some("/repo".to_owned());
        dir_props.title = Some("Choose folder".to_owned());

        let dir_services = create_directory_picker_services(
            dir_props,
            DirectoryPickerDependencies {
                api: dir_api,
                path: ServerPath::default(),
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        assert!(dir_services.mount_and_initialize().await);
        assert_eq!(dir_services.snapshot().title, "Choose folder");

        // Matching current root yields empty suggestions.
        assert!(dir_services.input_and_search("/repo/").await.is_empty());

        // Typing relative query finds directories capped at 5.
        let items = dir_services.input_and_search("s").await;
        assert_eq!(items.len(), 5);
        assert!(items.iter().all(|i| i.r#type == PickerNodeType::Directory));
        assert!(
            dir_services
                .snapshot()
                .suggestions
                .iter()
                .all(|s| s.label.ends_with('/'))
        );

        // Changing input clears stale suggestions until refreshed.
        dir_services.input("other");
        assert!(dir_services.snapshot().suggestions.is_empty());

        // File mode merges directories + file results, deduplicates by absolute path (JS Map semantics),
        // and caps at 8.
        let file_api = make_tree_api(fs, finds, None, Arc::new(Mutex::new(Vec::new())));
        let mut file_props = default_props(Arc::new(|_| {}));
        file_props.location = Some(LocationRef {
            directory: AbsolutePath::new("/repo"),
            workspace_id: None,
        });
        file_props.mode = Some(PickerModeKind::File);
        file_props.start = Some("/repo".to_owned());

        let file_services = create_directory_picker_services(
            file_props,
            DirectoryPickerDependencies {
                api: file_api,
                path: ServerPath::default(),
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        assert!(file_services.mount_and_initialize().await);
        assert_eq!(file_services.snapshot().action, "Select file");

        let merged = file_services.input_and_search("s").await;
        assert_eq!(merged.len(), 8);
        // Duplicate `/repo/src` keeps original slot and takes the later `File` entry like JS `new Map`.
        let src_entry = merged.iter().find(|s| s.absolute == "/repo/src").unwrap();
        assert_eq!(src_entry.r#type, PickerNodeType::File);
        assert!(merged.iter().any(|s| s.absolute == "/repo/src/main.rs"));

        let snap = file_services.snapshot();
        let file_label = snap
            .suggestions
            .iter()
            .find(|s| s.absolute == "/repo/src/main.rs")
            .unwrap();
        assert_eq!(file_label.label, "/repo/src/main.rs");
    }

    #[tokio::test]
    async fn keyboard_navigation_tab_completion_and_enter_behave_faithfully() {
        let mut fs = HashMap::new();
        fs.insert(
            "/home/u".to_owned(),
            vec![
                entry("/home/u/alpha", PickerNodeType::Directory),
                entry("/home/u/docs", PickerNodeType::Directory),
                entry("/home/u/readme.md", PickerNodeType::File),
            ],
        );
        fs.insert("/home/u/alpha".to_owned(), vec![]);
        fs.insert("/home/u/docs".to_owned(), vec![]);

        let mut finds = HashMap::new();
        finds.insert(
            "a".to_owned(),
            vec![entry("readme.md", PickerNodeType::File)],
        );

        let api = make_tree_api(fs, finds, None, Arc::new(Mutex::new(Vec::new())));
        let mut props = default_props(Arc::new(|_| {}));
        props.location = Some(LocationRef {
            directory: AbsolutePath::new("/home/u"),
            workspace_id: None,
        });
        props.mode = Some(PickerModeKind::File);
        props.start = Some("/home/u".to_owned());

        let services = create_directory_picker_services(
            props,
            DirectoryPickerDependencies {
                api,
                path: ServerPath {
                    home: "/home/u".to_owned(),
                    ..ServerPath::default()
                },
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        assert!(services.mount_and_initialize().await);

        let items = services.input_and_search("a").await;
        assert_eq!(items.len(), 2); // /home/u/alpha (dir) and /home/u/readme.md (file)

        // Shift+Tab and unhandled keys are ignored.
        assert_eq!(
            services.handle_input_key(&PickerKeyEvent::with_shift("Tab", true)),
            PickerKeyOutcome::Ignored
        );
        assert_eq!(
            services.handle_input_key(&PickerKeyEvent::new("Escape")),
            PickerKeyOutcome::Ignored
        );

        // ArrowDown moves -1 -> 0, ArrowDown -> 1, ArrowUp -> 0.
        assert_eq!(
            services.handle_input_key(&PickerKeyEvent::new("ArrowDown")),
            PickerKeyOutcome::Handled {
                prevent_default: true,
                navigate_to: None,
            }
        );
        assert_eq!(services.state().active_suggestion, 0);

        services.handle_input_key(&PickerKeyEvent::new("ArrowDown"));
        assert_eq!(services.state().active_suggestion, 1);

        // Tab on active file suggestion completes input, sets selected, and closes suggestions.
        services.handle_input_key(&PickerKeyEvent::new("Tab"));
        let st = services.state();
        assert_eq!(st.input, "~/readme.md");
        assert_eq!(st.selected, "readme.md");
        assert!(!st.suggestions_open);
        assert_eq!(st.active_suggestion, -1);

        // Re-search and Tab on directory suggestion appends trailing `/` and keeps suggestions open.
        let _ = services.input_and_search("a").await;
        services.handle_input_key(&PickerKeyEvent::new("Tab"));
        assert_eq!(services.state().input, "~/alpha/");
        assert!(services.state().suggestions_open);

        // Enter with active directory suggestion navigates into it.
        let _ = services.input_and_search("a").await;
        let outcome = services
            .handle_input_key_async(&PickerKeyEvent::new("Enter"))
            .await;
        assert_eq!(
            outcome,
            PickerKeyOutcome::Handled {
                prevent_default: true,
                navigate_to: Some("/home/u/alpha".to_owned()),
            }
        );
        assert_eq!(services.state().root, "/home/u/alpha");

        // Enter with no matching suggestions navigates to the typed input path.
        services.input("~/docs");
        let _ = services
            .handle_input_key_async(&PickerKeyEvent::new("Enter"))
            .await;
        assert_eq!(services.state().root, "/home/u/docs");
    }

    #[tokio::test]
    async fn home_root_parent_navigation_and_file_mode_boundary() {
        let mut fs = HashMap::new();
        fs.insert("/".to_owned(), vec![]);
        fs.insert("/home".to_owned(), vec![]);
        fs.insert("/home/user".to_owned(), vec![]);
        fs.insert("/home/user/repo".to_owned(), vec![]);
        fs.insert("/home/user/repo/sub".to_owned(), vec![]);

        let api = make_tree_api(fs.clone(), HashMap::new(), None, Arc::new(Mutex::new(Vec::new())));
        let mut props = default_props(Arc::new(|_| {}));
        props.location = Some(LocationRef {
            directory: AbsolutePath::new("/home/user/repo/sub"),
            workspace_id: None,
        });
        props.start = Some("/home/user/repo/sub".to_owned());

        let services = create_directory_picker_services(
            props,
            DirectoryPickerDependencies {
                api,
                path: ServerPath {
                    home: "/home/user".to_owned(),
                    ..ServerPath::default()
                },
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        assert!(services.mount_and_initialize().await);
        assert_eq!(services.state().root, "/home/user/repo/sub");

        assert!(services.parent().await);
        assert_eq!(services.state().root, "/home/user/repo");

        assert!(services.home().await);
        assert_eq!(services.state().root, "/home/user");

        assert!(services.root().await);
        assert_eq!(services.state().root, "/");

        // In file mode with `start = "/home/user/repo"`, navigating outside `start` is blocked.
        let file_api = make_tree_api(fs, HashMap::new(), None, Arc::new(Mutex::new(Vec::new())));
        let mut file_props = default_props(Arc::new(|_| {}));
        file_props.location = Some(LocationRef {
            directory: AbsolutePath::new("/home/user/repo"),
            workspace_id: None,
        });
        file_props.mode = Some(PickerModeKind::File);
        file_props.start = Some("/home/user/repo".to_owned());

        let file_services = create_directory_picker_services(
            file_props,
            DirectoryPickerDependencies {
                api: file_api,
                path: ServerPath {
                    home: "/home/user".to_owned(),
                    ..ServerPath::default()
                },
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        assert!(file_services.mount_and_initialize().await);
        assert!(!file_services.parent().await);
        assert_eq!(file_services.state().root, "/home/user/repo");
        assert!(file_services.navigate("/home/user/repo/sub").await);
        assert_eq!(file_services.state().root, "/home/user/repo/sub");
    }

    #[tokio::test]
    async fn stale_navigation_cannot_corrupt_newer_navigation_state() {
        let slow_gate = Arc::new(Notify::new());
        let slow_started = Arc::new(Notify::new());
        let gate_for_api = Arc::clone(&slow_gate);
        let started_for_api = Arc::clone(&slow_started);

        let api = Arc::new(MockPickerApi {
            find_fn: Box::new(|input| {
                Box::pin(async move {
                    Ok(PickerApiResponse {
                        location: input.location,
                        data: Vec::new(),
                    })
                })
            }),
            list_fn: Box::new(move |input| {
                let gate = Arc::clone(&gate_for_api);
                let started = Arc::clone(&started_for_api);
                Box::pin(async move {
                    if input.path == "/slow" {
                        started.notify_one();
                        gate.notified().await;
                        return Err("slow failed".to_owned());
                    }
                    let data = if input.path == "/fast" {
                        vec![entry("/fast/ok", PickerNodeType::Directory)]
                    } else {
                        Vec::new()
                    };
                    Ok(PickerApiResponse {
                        location: input.location,
                        data,
                    })
                })
            }),
            location_fn: Box::new(|| Box::pin(async { Err("unused".to_owned()) })),
        });

        let mut props = default_props(Arc::new(|_| {}));
        props.location = Some(LocationRef {
            directory: AbsolutePath::new("/"),
            workspace_id: None,
        });
        let services = create_directory_picker_services(
            props,
            DirectoryPickerDependencies {
                api,
                path: ServerPath::default(),
                modal: Arc::new(NativeDialogHandle::default()),
                language: LanguageContext::default(),
            },
        );
        services.mount_tree();

        let slow_services = services.clone();
        let slow_task = tokio::spawn(async move { slow_services.navigate("/slow").await });
        slow_started.notified().await;

        assert!(services.navigate("/fast").await);
        assert_eq!(services.state().root, "/fast");
        assert!(services.state().root_valid);
        assert!(!services.state().error);

        slow_gate.notify_one();
        assert!(!slow_task.await.unwrap());

        // Newer navigation remains intact and error-free.
        assert_eq!(services.state().root, "/fast");
        assert!(services.state().root_valid);
        assert!(!services.state().loading);
        assert!(!services.state().error);
        assert_eq!(services.tree_paths(), vec!["ok/".to_owned()]);
    }

    #[tokio::test]
    async fn root_failure_blocks_resolve_while_selection_scroll_and_multiple_resolve_work() {
        let mut fs = HashMap::new();
        fs.insert(
            "/workspace".to_owned(),
            vec![entry("/workspace/crates", PickerNodeType::Directory)],
        );
        // `/workspace/crates` intentionally missing to test subdir failure.

        let api = make_tree_api(fs, HashMap::new(), None, Arc::new(Mutex::new(Vec::new())));
        let selections = Arc::new(Mutex::new(Vec::new()));
        let selections_cb = Arc::clone(&selections);
        let closed_count = Arc::new(Mutex::new(0usize));
        let closed_cb = Arc::clone(&closed_count);

        let mut props = default_props(Arc::new(move |res| {
            selections_cb.lock().unwrap().push(res);
        }));
        props.location = Some(LocationRef {
            directory: AbsolutePath::new("/workspace"),
            workspace_id: None,
        });
        props.multiple = Some(true);

        let modal = Arc::new(NativeDialogHandle::new(Some(Arc::new(move || {
            *closed_cb.lock().unwrap() += 1;
        }))));

        let services = create_directory_picker_services(
            props,
            DirectoryPickerDependencies {
                api,
                path: ServerPath::default(),
                modal,
                language: LanguageContext::default(),
            },
        );
        services.mount_tree();

        // Failing root sets error = true, root_valid = false, and prevents resolve().
        assert!(!services.navigate("/missing").await);
        assert!(services.state().error);
        assert!(!services.state().root_valid);
        assert_eq!(services.resolve(), None);
        assert!(selections.lock().unwrap().is_empty());
        assert_eq!(*closed_count.lock().unwrap(), 0);

        // Navigating to a valid root clears error and succeeds; subdir error does not set root error.
        assert!(services.navigate("/workspace").await);
        assert!(!services.state().error);
        assert!(services.state().root_valid);
        assert!(!services.on_expansion_change("crates/", true).await);
        assert!(!services.state().error);

        // Tree scrolling clamps to viewport bounds.
        assert!(!services.scroll_tree(50.0)); // no viewport yet
        services.set_tree_viewport(Some(TreeScrollViewport {
            scroll_top: 0.0,
            scroll_height: 300.0,
            client_height: 100.0,
        }));
        assert!(!services.scroll_tree(-10.0)); // already at top
        assert!(services.scroll_tree(60.0));
        assert_eq!(services.tree_scroll_top(), Some(60.0));
        assert!(services.scroll_tree(500.0));
        assert_eq!(services.tree_scroll_top(), Some(200.0));
        assert!(!services.scroll_tree(10.0)); // already at bottom

        // Selection change updates result and resolve() emits Multiple and closes modal.
        services.on_selection_change(&["ignored.txt".to_owned(), "crates/".to_owned()]);
        assert_eq!(
            services.snapshot().result.as_deref(),
            Some("/workspace/crates")
        );
        assert_eq!(
            services.resolve(),
            Some(DirectoryPickerSelection::Multiple(vec![
                "/workspace/crates".to_owned()
            ]))
        );
        assert!(!services.snapshot().open);
        assert_eq!(*closed_count.lock().unwrap(), 1);
        assert_eq!(
            *selections.lock().unwrap(),
            vec![Some(DirectoryPickerSelection::Multiple(vec![
                "/workspace/crates".to_owned()
            ]))]
        );

        // Unmounting clears mounted flag and disables tree scrolling.
        services.unmount_tree();
        assert!(!services.state().mounted);
        assert!(!services.scroll_tree(-10.0));
    }
}
