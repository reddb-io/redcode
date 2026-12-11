//! 1:1 port of `packages/app/src/settings/keybinds/controller.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::settings::model::SettingsModel;
use crate::settings::state::{SettingsState, settings_state};
use crate::shell::commands::command::{CommandCatalogEntry, CommandOption, CommandSection};
use crate::shell::commands::keys::{
    DEFAULT_PALETTE_KEYBIND, IS_MAC, KeyboardEvent, format_keybind_for_platform,
    key_from_keyboard_event, parse_keybind_for_platform,
};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex};

const PALETTE_ID: &str = "command.palette";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KeybindGroup {
    General,
    Session,
    Navigation,
    #[serde(rename = "Model and agent")]
    ModelAndAgent,
    Terminal,
    Prompt,
}

impl KeybindGroup {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Session => "Session",
            Self::Navigation => "Navigation",
            Self::ModelAndAgent => "Model and agent",
            Self::Terminal => "Terminal",
            Self::Prompt => "Prompt",
        }
    }
}

impl fmt::Display for KeybindGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub const GROUPS: [KeybindGroup; 6] = [
    KeybindGroup::General,
    KeybindGroup::Session,
    KeybindGroup::Navigation,
    KeybindGroup::ModelAndAgent,
    KeybindGroup::Terminal,
    KeybindGroup::Prompt,
];

pub const fn group_key(group: KeybindGroup) -> &'static str {
    match group {
        KeybindGroup::General => "settings.shortcuts.group.general",
        KeybindGroup::Session => "settings.shortcuts.group.session",
        KeybindGroup::Navigation => "settings.shortcuts.group.navigation",
        KeybindGroup::ModelAndAgent => "settings.shortcuts.group.modelAndAgent",
        KeybindGroup::Terminal => "settings.shortcuts.group.terminal",
        KeybindGroup::Prompt => "settings.shortcuts.group.prompt",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct KeybindMeta {
    title: String,
    group: KeybindGroup,
}

/// Ordered insertion-preserving map matching JS `Map<string, KeybindMeta>` iteration order.
#[derive(Clone, Debug, Default)]
struct OrderedMetaMap {
    entries: Vec<(String, KeybindMeta)>,
    index: HashMap<String, usize>,
}

impl OrderedMetaMap {
    fn set(&mut self, key: String, value: KeybindMeta) {
        if let Some(&pos) = self.index.get(&key) {
            self.entries[pos].1 = value;
        } else {
            let pos = self.entries.len();
            self.index.insert(key.clone(), pos);
            self.entries.push((key, value));
        }
    }

    fn has(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    fn get(&self, key: &str) -> Option<&KeybindMeta> {
        self.index.get(key).map(|&pos| &self.entries[pos].1)
    }

    fn iter(&self) -> impl Iterator<Item = (&str, &KeybindMeta)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}

fn section_group(section: CommandSection) -> KeybindGroup {
    match section {
        CommandSection::General => KeybindGroup::General,
        CommandSection::Session => KeybindGroup::Session,
        CommandSection::Navigation => KeybindGroup::Navigation,
        CommandSection::Model => KeybindGroup::ModelAndAgent,
        CommandSection::Terminal => KeybindGroup::Terminal,
        CommandSection::Prompt => KeybindGroup::Prompt,
    }
}

fn group_for(id: &str, section: Option<CommandSection>) -> KeybindGroup {
    if let Some(section) = section {
        return section_group(section);
    }

    if id == PALETTE_ID {
        return KeybindGroup::General;
    }

    if id.starts_with("model.") || id.starts_with("agent.") || id.starts_with("mcp.") {
        return KeybindGroup::ModelAndAgent;
    }

    if id.starts_with("file.") || id.starts_with("fileTree.") {
        return KeybindGroup::Navigation;
    }

    if id.starts_with("prompt.") {
        return KeybindGroup::Prompt;
    }

    if id.starts_with("session.")
        || id.starts_with("message.")
        || id.starts_with("permissions.")
        || id.starts_with("steps.")
        || id.starts_with("review.")
    {
        return KeybindGroup::Session;
    }

    KeybindGroup::General
}

fn is_modifier(key: &str) -> bool {
    matches!(key, "Shift" | "Control" | "Alt" | "Meta")
}

fn record_keybind_for_platform(event: &KeyboardEvent, is_mac: bool) -> Option<String> {
    if is_modifier(&event.key) {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    let mod_pressed = if is_mac {
        event.meta_key
    } else {
        event.ctrl_key
    };

    if mod_pressed {
        parts.push("mod".to_owned());
    }
    if is_mac && event.ctrl_key {
        parts.push("ctrl".to_owned());
    }
    if !is_mac && event.meta_key {
        parts.push("meta".to_owned());
    }
    if event.alt_key {
        parts.push("alt".to_owned());
    }
    if event.shift_key {
        parts.push("shift".to_owned());
    }

    let key = key_from_keyboard_event(event);
    if key.is_empty() {
        return None;
    }
    parts.push(key);

    Some(parts.join("+"))
}

fn signatures_for_platform(config: Option<&str>, is_mac: bool) -> Vec<String> {
    let Some(config) = config else {
        return Vec::new();
    };
    if config.is_empty() {
        return Vec::new();
    }

    let mut sigs = Vec::new();
    for kb in parse_keybind_for_platform(config, is_mac) {
        let mut parts: Vec<&str> = Vec::new();
        if kb.ctrl {
            parts.push("ctrl");
        }
        if kb.alt {
            parts.push("alt");
        }
        if kb.shift {
            parts.push("shift");
        }
        if kb.meta {
            parts.push("meta");
        }
        if !kb.key.is_empty() {
            parts.push(kb.key.as_str());
        }
        if parts.is_empty() {
            continue;
        }
        sigs.push(parts.join("+"));
    }

    sigs
}

/// Extracts valid string keybind overrides from an untyped JSON value, mirroring `keybinds(value)`.
pub fn extract_keybinds(value: &Value) -> BTreeMap<String, String> {
    let Some(obj) = value.as_object() else {
        return BTreeMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
        .collect()
}

fn locale_compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn subsequence_score(query: &str, target: &str) -> Option<f64> {
    let q: Vec<char> = query.chars().collect();
    let t: Vec<char> = target.chars().collect();
    let m = q.len();
    let n = t.len();

    if m == 0 || n == 0 || m > n {
        return None;
    }
    if q == t {
        return Some(1.0);
    }

    let mut qi = 0usize;
    for &ch in &t {
        if ch == q[qi] {
            qi += 1;
            if qi == m {
                break;
            }
        }
    }
    if qi < m {
        return None;
    }

    let is_word_start: Vec<bool> = (0..n)
        .map(|j| {
            j == 0
                || matches!(
                    t[j - 1],
                    ' ' | '+' | '-' | '_' | '/' | '.' | ':' | '(' | ')' | '[' | ']'
                )
        })
        .collect();

    let mut prev: Vec<f64> = t
        .iter()
        .enumerate()
        .map(|(j, &ch)| {
            if ch != q[0] {
                f64::INFINITY
            } else if j == 0 {
                0.0
            } else if is_word_start[j] {
                j as f64 * 1.5
            } else {
                20.0 + j as f64 * 2.0
            }
        })
        .collect();

    for &q_ch in &q[1..] {
        let mut curr = vec![f64::INFINITY; n];
        for (j, slot) in curr.iter_mut().enumerate() {
            if t[j] != q_ch {
                continue;
            }
            let mut best = f64::INFINITY;
            for (k, &prev_cost) in prev.iter().enumerate().take(j) {
                if !prev_cost.is_finite() {
                    continue;
                }
                let step = if j == k + 1 {
                    0.0
                } else if is_word_start[j] {
                    4.0 + (j - k - 1) as f64
                } else {
                    25.0 + (j - k - 1) as f64 * 2.0
                };
                let candidate = prev_cost + step;
                if candidate < best {
                    best = candidate;
                }
            }
            *slot = best;
        }
        prev = curr;
    }

    let min_penalty = prev.into_iter().fold(f64::INFINITY, f64::min);
    if !min_penalty.is_finite() {
        return None;
    }

    let total_penalty = min_penalty + (n - m) as f64 * 0.5;
    let scale = m as f64 * 4.0 + 4.0;
    Some(1.0 / (1.0 + total_penalty / scale))
}

/// Fuzzy match score mirroring `fuzzysort.go` multi-term space matching on a single target string.
fn fuzzysort_field_score(query: &str, target: &str) -> Option<f64> {
    let target_lower = target.to_lowercase();
    if let Some(score) = subsequence_score(query, &target_lower) {
        return Some(score);
    }

    let terms: Vec<&str> = query.split_whitespace().collect();
    if terms.len() <= 1 {
        return None;
    }

    let mut total = 0.0;
    for term in &terms {
        let score = subsequence_score(term, &target_lower)?;
        total += score;
    }
    Some((total / terms.len() as f64) * 0.95)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeybindCommandItem {
    pub id: String,
    pub title: String,
    pub section: Option<CommandSection>,
    pub keybind: Option<String>,
    pub hidden: Option<bool>,
}

impl From<&CommandOption> for KeybindCommandItem {
    fn from(option: &CommandOption) -> Self {
        Self {
            id: option.id.clone(),
            title: option.title.clone(),
            section: option.section,
            keybind: option.keybind.clone(),
            hidden: option.hidden,
        }
    }
}

impl From<&CommandCatalogEntry> for KeybindCommandItem {
    fn from(entry: &CommandCatalogEntry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.item.title.clone(),
            section: entry.item.section,
            keybind: entry.item.keybind.clone(),
            hidden: entry.item.hidden,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeybindToast {
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeybindCaptureState {
    pub active: Option<String>,
}

/// Command source contract mirroring `Pick<CommandContext, "catalog" | "options" | "keybinds">`.
pub trait KeybindCommandSource: Send + Sync {
    fn catalog(&self) -> Vec<KeybindCommandItem>;
    fn options(&self) -> Vec<KeybindCommandItem>;
    fn keybinds(&self, enabled: bool);
}

/// Settings contract mirroring `input.settings` in `createKeybindSettingsController`.
pub trait KeybindSettingsStore: Send + Sync {
    fn current_keybinds(&self) -> BTreeMap<String, String>;
    fn get(&self, id: &str) -> Option<String>;
    fn set(&self, id: &str, value: &str);
    fn reset_all(&self);
}

impl KeybindSettingsStore for SettingsModel {
    fn current_keybinds(&self) -> BTreeMap<String, String> {
        self.current().keybinds
    }

    fn get(&self, id: &str) -> Option<String> {
        self.keybinds().get(id)
    }

    fn set(&self, id: &str, value: &str) {
        self.keybinds().set(id, value);
    }

    fn reset_all(&self) {
        self.keybinds().reset_all();
    }
}

/// Language contract mirroring `Pick<LanguageContext, "locale" | "t">`.
pub trait KeybindLanguage: Send + Sync {
    fn locale(&self) -> String;
    fn t(&self, key: &str, params: Option<&BTreeMap<String, String>>) -> String;
}

impl KeybindLanguage for LanguageContext {
    fn locale(&self) -> String {
        LanguageContext::locale(self).to_owned()
    }

    fn t(&self, key: &str, params: Option<&BTreeMap<String, String>>) -> String {
        let converted = params.map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), UiI18nParamValue::String(v.clone())))
                .collect::<UiI18nParams>()
        });
        LanguageContext::t(self, key, converted.as_ref())
    }
}

/// Mutable keydown event wrapper tracking DOM propagation/prevention flags in headless tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeybindDispatchEvent {
    pub event: KeyboardEvent,
    pub default_prevented: bool,
    pub propagation_stopped: bool,
    pub immediate_propagation_stopped: bool,
}

impl KeybindDispatchEvent {
    pub fn new(event: KeyboardEvent) -> Self {
        Self {
            event,
            default_prevented: false,
            propagation_stopped: false,
            immediate_propagation_stopped: false,
        }
    }

    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }

    pub fn stop_propagation(&mut self) {
        self.propagation_stopped = true;
    }

    pub fn stop_immediate_propagation(&mut self) {
        self.immediate_propagation_stopped = true;
    }
}

pub type KeybindNotifyFn = Arc<dyn Fn(KeybindToast) + Send + Sync>;
pub type KeybindKeydownListener = Arc<dyn Fn(&mut KeybindDispatchEvent) + Send + Sync>;
pub type KeybindDisposeFn = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct KeybindEventTargetInner {
    next_id: u64,
    listeners: BTreeMap<u64, KeybindKeydownListener>,
}

/// Headless keydown target mirroring `Document` capture listener registration in `listen()`.
#[derive(Default)]
pub struct KeybindEventTarget {
    inner: Mutex<KeybindEventTargetInner>,
}

impl KeybindEventTarget {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_keydown_listener(&self, listener: KeybindKeydownListener) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.listeners.insert(id, listener);
        id
    }

    pub fn remove_keydown_listener(&self, id: u64) {
        self.inner.lock().unwrap().listeners.remove(&id);
    }

    pub fn dispatch_keydown(&self, event: KeyboardEvent) -> KeybindDispatchEvent {
        let listeners: Vec<KeybindKeydownListener> = self
            .inner
            .lock()
            .unwrap()
            .listeners
            .values()
            .cloned()
            .collect();
        let mut dispatch = KeybindDispatchEvent::new(event);
        for listener in listeners {
            listener(&mut dispatch);
            if dispatch.immediate_propagation_stopped {
                break;
            }
        }
        dispatch
    }
}

pub struct KeybindSettingsControllerInput {
    pub command: Arc<dyn KeybindCommandSource>,
    pub settings: Arc<dyn KeybindSettingsStore>,
    pub target: Option<Arc<KeybindEventTarget>>,
    pub notify: Option<KeybindNotifyFn>,
    /// Optional platform override (defaults to `IS_MAC` when `None`).
    pub is_mac: Option<bool>,
}

fn list_for(
    command: &dyn KeybindCommandSource,
    overrides: &BTreeMap<String, String>,
    palette: String,
) -> OrderedMetaMap {
    let mut out = OrderedMetaMap::default();
    out.set(
        PALETTE_ID.to_owned(),
        KeybindMeta {
            title: palette,
            group: KeybindGroup::General,
        },
    );

    for opt in command.catalog() {
        if opt.id.starts_with("suggested.") || opt.hidden == Some(true) {
            continue;
        }
        let group = group_for(&opt.id, opt.section);
        out.set(
            opt.id,
            KeybindMeta {
                title: opt.title,
                group,
            },
        );
    }

    for opt in command.options() {
        if opt.id.starts_with("suggested.") || opt.hidden == Some(true) {
            continue;
        }
        let group = group_for(&opt.id, opt.section);
        out.set(
            opt.id,
            KeybindMeta {
                title: opt.title,
                group,
            },
        );
    }

    for id in overrides.keys() {
        if out.has(id) {
            continue;
        }
        out.set(
            id.clone(),
            KeybindMeta {
                title: id.clone(),
                group: group_for(id, None),
            },
        );
    }

    out
}

fn grouped_for(list: &OrderedMetaMap) -> BTreeMap<KeybindGroup, Vec<String>> {
    let mut out: BTreeMap<KeybindGroup, Vec<String>> = BTreeMap::new();
    for group in GROUPS {
        out.insert(group, Vec::new());
    }

    for (id, item) in list.iter() {
        if let Some(ids) = out.get_mut(&item.group) {
            ids.push(id.to_owned());
        }
    }

    for group in GROUPS {
        if let Some(ids) = out.get_mut(&group) {
            ids.sort_by(|a, b| {
                let title_a = list.get(a).map_or("", |m| m.title.as_str());
                let title_b = list.get(b).map_or("", |m| m.title.as_str());
                locale_compare(title_a, title_b)
            });
        }
    }

    out
}

fn filtered_for(
    query: &str,
    list: &OrderedMetaMap,
    grouped: BTreeMap<KeybindGroup, Vec<String>>,
    keybind: impl Fn(&str) -> String,
) -> BTreeMap<KeybindGroup, Vec<String>> {
    let value = query.to_lowercase();
    let value = value.trim();
    if value.is_empty() {
        return grouped;
    }

    let mut out: BTreeMap<KeybindGroup, Vec<String>> = BTreeMap::new();
    for group in GROUPS {
        out.insert(group, Vec::new());
    }

    struct ScoredItem {
        id: String,
        group: KeybindGroup,
        score: f64,
        order: usize,
    }

    let mut scored: Vec<ScoredItem> = Vec::new();
    for (order, (id, meta)) in list.iter().enumerate() {
        let kb = keybind(id);
        let title_score = fuzzysort_field_score(value, &meta.title);
        let keybind_score = fuzzysort_field_score(value, &kb);
        let best = match (title_score, keybind_score) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if let Some(score) = best {
            scored.push(ScoredItem {
                id: id.to_owned(),
                group: meta.group,
                score,
                order,
            });
        }
    }

    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.order.cmp(&b.order))
    });

    for item in scored {
        if let Some(ids) = out.get_mut(&item.group) {
            ids.push(item.id);
        }
    }

    out
}

#[derive(Clone)]
struct ControllerCore {
    state: SettingsState<KeybindCaptureState>,
    command: Arc<dyn KeybindCommandSource>,
    settings: Arc<dyn KeybindSettingsStore>,
    language: Arc<dyn KeybindLanguage>,
    target: Arc<KeybindEventTarget>,
    notify: KeybindNotifyFn,
    is_mac: bool,
}

impl ControllerCore {
    fn overrides(&self) -> BTreeMap<String, String> {
        self.settings.current_keybinds()
    }

    fn list(&self) -> OrderedMetaMap {
        let _ = self.language.locale();
        list_for(
            self.command.as_ref(),
            &self.overrides(),
            self.language.t("command.palette", None),
        )
    }

    fn title(&self, id: &str) -> String {
        self.list()
            .get(id)
            .map(|meta| meta.title.clone())
            .unwrap_or_default()
    }

    fn effective(&self, id: &str) -> Option<String> {
        if id == PALETTE_ID {
            return Some(
                self.settings
                    .get(id)
                    .unwrap_or_else(|| DEFAULT_PALETTE_KEYBIND.to_owned()),
            );
        }

        if let Some(custom) = self.settings.get(id) {
            return Some(custom);
        }

        if let Some(kb) = self
            .command
            .options()
            .into_iter()
            .find(|item| item.id == id)
            .and_then(|item| item.keybind)
            .filter(|kb| !kb.is_empty())
        {
            return Some(kb);
        }

        self.command
            .catalog()
            .into_iter()
            .find(|item| item.id == id)
            .and_then(|item| item.keybind)
            .filter(|kb| !kb.is_empty())
    }

    fn format_binding(&self, config: &str) -> String {
        let translate = |key: &str| self.language.t(key, None);
        format_keybind_for_platform(config, self.is_mac, Some(&translate))
    }

    fn used(&self) -> HashMap<String, Vec<(String, String)>> {
        let mut value: HashMap<String, Vec<(String, String)>> = HashMap::new();
        let list = self.list();

        for (id, meta) in list.iter() {
            let eff = self.effective(id);
            for sig in signatures_for_platform(eff.as_deref(), self.is_mac) {
                value
                    .entry(sig)
                    .or_default()
                    .push((id.to_owned(), meta.title.clone()));
            }
        }

        value
    }

    fn stop(&self) {
        if self.state.get_snapshot().active.is_none() {
            return;
        }
        self.state.update(|s| {
            s.active = None;
        });
        self.command.keybinds(true);
    }

    fn toggle(&self, id: &str) {
        let current = self.state.get_snapshot().active;
        if current.as_deref() == Some(id) {
            self.stop();
            return;
        }

        if current.is_some() {
            self.stop();
        }
        self.state.update(|s| {
            s.active = Some(id.to_owned());
        });
        self.command.keybinds(false);
    }

    fn handle(&self, dispatch: &mut KeybindDispatchEvent) {
        let Some(id) = self.state.get_snapshot().active else {
            return;
        };

        dispatch.prevent_default();
        dispatch.stop_propagation();
        dispatch.stop_immediate_propagation();

        if dispatch.event.key == "Escape" {
            self.stop();
            return;
        }

        let clear = (dispatch.event.key == "Backspace" || dispatch.event.key == "Delete")
            && !dispatch.event.ctrl_key
            && !dispatch.event.meta_key
            && !dispatch.event.alt_key
            && !dispatch.event.shift_key;

        if clear {
            self.settings.set(&id, "none");
            self.stop();
            return;
        }

        let Some(next) = record_keybind_for_platform(&dispatch.event, self.is_mac) else {
            return;
        };

        let used = self.used();
        let mut conflict_ids: Vec<String> = Vec::new();
        let mut conflicts: HashMap<String, String> = HashMap::new();
        for sig in signatures_for_platform(Some(&next), self.is_mac) {
            if let Some(items) = used.get(&sig) {
                for (item_id, item_title) in items {
                    if item_id == &id {
                        continue;
                    }
                    if !conflicts.contains_key(item_id) {
                        conflict_ids.push(item_id.clone());
                    }
                    conflicts.insert(item_id.clone(), item_title.clone());
                }
            }
        }

        if !conflicts.is_empty() {
            let titles: Vec<&str> = conflict_ids
                .iter()
                .filter_map(|cid| conflicts.get(cid).map(String::as_str))
                .collect();
            let mut params = BTreeMap::new();
            params.insert("keybind".to_owned(), self.format_binding(&next));
            params.insert("titles".to_owned(), titles.join(", "));
            (self.notify)(KeybindToast {
                title: self
                    .language
                    .t("settings.shortcuts.conflict.title", None),
                description: self
                    .language
                    .t("settings.shortcuts.conflict.description", Some(&params)),
            });
            return;
        }

        self.settings.set(&id, &next);
        self.stop();
    }
}

/// Catalog sub-controller exposed on [`KeybindSettingsController`].
#[derive(Clone)]
pub struct KeybindCatalogController {
    core: ControllerCore,
}

impl KeybindCatalogController {
    pub fn groups(&self) -> &'static [KeybindGroup] {
        &GROUPS
    }

    pub fn filtered(&self, query: &str) -> BTreeMap<KeybindGroup, Vec<String>> {
        let list = self.core.list();
        let grouped = grouped_for(&list);
        filtered_for(query, &list, grouped, |id| {
            let eff = self.core.effective(id).unwrap_or_default();
            self.core.format_binding(&eff)
        })
    }

    pub fn title(&self, id: &str) -> String {
        self.core.title(id)
    }

    pub fn keybind(&self, id: &str) -> String {
        let eff = self.core.effective(id).unwrap_or_default();
        self.core.format_binding(&eff)
    }
}

/// Capture sub-controller exposed on [`KeybindSettingsController`].
#[derive(Clone)]
pub struct KeybindCaptureController {
    core: ControllerCore,
}

impl KeybindCaptureController {
    pub fn active(&self) -> Option<String> {
        self.core.state.get_snapshot().active
    }

    pub fn toggle(&self, id: &str) {
        self.core.toggle(id);
    }
}

/// Settings mutation sub-controller exposed on [`KeybindSettingsController`].
#[derive(Clone)]
pub struct KeybindOverridesController {
    core: ControllerCore,
}

impl KeybindOverridesController {
    pub fn has_overrides(&self) -> bool {
        !self.core.overrides().is_empty()
    }

    pub fn reset(&self) {
        self.core.stop();
        self.core.settings.reset_all();
        (self.core.notify)(KeybindToast {
            title: self
                .core
                .language
                .t("settings.shortcuts.reset.toast.title", None),
            description: self
                .core
                .language
                .t("settings.shortcuts.reset.toast.description", None),
        });
    }
}

/// Keybind settings controller returned by [`create_keybind_settings_controller`].
#[derive(Clone)]
pub struct KeybindSettingsController {
    core: ControllerCore,
    catalog: KeybindCatalogController,
    capture: KeybindCaptureController,
    settings: KeybindOverridesController,
}

impl KeybindSettingsController {
    pub fn source(&self) -> &SettingsState<KeybindCaptureState> {
        &self.core.state
    }

    pub fn target(&self) -> &Arc<KeybindEventTarget> {
        &self.core.target
    }

    pub fn catalog(&self) -> &KeybindCatalogController {
        &self.catalog
    }

    pub fn capture(&self) -> &KeybindCaptureController {
        &self.capture
    }

    pub fn settings(&self) -> &KeybindOverridesController {
        &self.settings
    }

    /// Directly handles a keydown event (identical to what `listen()` dispatches on `target`).
    pub fn handle_keydown(&self, event: KeyboardEvent) -> KeybindDispatchEvent {
        let mut dispatch = KeybindDispatchEvent::new(event);
        self.core.handle(&mut dispatch);
        dispatch
    }

    /// Registers a capture keydown listener on `target` and returns a dispose callback that
    /// removes the listener and stops any active capture.
    pub fn listen(&self) -> KeybindDisposeFn {
        let core_for_handler = self.core.clone();
        let listener_id = self.core.target.add_keydown_listener(Arc::new(move |dispatch| {
            core_for_handler.handle(dispatch);
        }));
        let core_for_dispose = self.core.clone();
        Box::new(move || {
            core_for_dispose.target.remove_keydown_listener(listener_id);
            core_for_dispose.stop();
        })
    }
}

pub fn create_keybind_settings_controller(
    input: KeybindSettingsControllerInput,
    language: Arc<dyn KeybindLanguage>,
) -> KeybindSettingsController {
    let state = settings_state(KeybindCaptureState { active: None });
    let target = input
        .target
        .unwrap_or_else(|| Arc::new(KeybindEventTarget::new()));
    let notify: KeybindNotifyFn = input.notify.unwrap_or_else(|| Arc::new(|_| {}));
    let is_mac = input.is_mac.unwrap_or(IS_MAC);

    let core = ControllerCore {
        state,
        command: input.command,
        settings: input.settings,
        language,
        target,
        notify,
        is_mac,
    };

    KeybindSettingsController {
        catalog: KeybindCatalogController { core: core.clone() },
        capture: KeybindCaptureController { core: core.clone() },
        settings: KeybindOverridesController { core: core.clone() },
        core,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct MockCommand {
        catalog: Vec<KeybindCommandItem>,
        options: Vec<KeybindCommandItem>,
        suppression: Arc<Mutex<Vec<bool>>>,
    }

    impl KeybindCommandSource for MockCommand {
        fn catalog(&self) -> Vec<KeybindCommandItem> {
            self.catalog.clone()
        }

        fn options(&self) -> Vec<KeybindCommandItem> {
            self.options.clone()
        }

        fn keybinds(&self, enabled: bool) {
            self.suppression.lock().unwrap().push(enabled);
        }
    }

    struct MockSettings {
        overrides: Arc<Mutex<BTreeMap<String, String>>>,
        changes: Arc<Mutex<Vec<(String, String)>>>,
        resets: Arc<Mutex<usize>>,
    }

    impl KeybindSettingsStore for MockSettings {
        fn current_keybinds(&self) -> BTreeMap<String, String> {
            self.overrides.lock().unwrap().clone()
        }

        fn get(&self, id: &str) -> Option<String> {
            self.overrides.lock().unwrap().get(id).cloned()
        }

        fn set(&self, id: &str, value: &str) {
            self.overrides
                .lock()
                .unwrap()
                .insert(id.to_owned(), value.to_owned());
            self.changes
                .lock()
                .unwrap()
                .push((id.to_owned(), value.to_owned()));
        }

        fn reset_all(&self) {
            *self.resets.lock().unwrap() += 1;
        }
    }

    struct MockLanguage;

    impl KeybindLanguage for MockLanguage {
        fn locale(&self) -> String {
            "en".to_owned()
        }

        fn t(&self, key: &str, params: Option<&BTreeMap<String, String>>) -> String {
            if let Some(params) = params {
                let values: Vec<&str> = params.values().map(String::as_str).collect();
                return format!("{key}:{}", values.join("|"));
            }
            if key == "common.key.alt" {
                return "Alt".to_owned();
            }
            key.to_owned()
        }
    }

    struct Fixture {
        controller: KeybindSettingsController,
        target: Arc<KeybindEventTarget>,
        changes: Arc<Mutex<Vec<(String, String)>>>,
        suppression: Arc<Mutex<Vec<bool>>>,
        notifications: Arc<Mutex<Vec<KeybindToast>>>,
        resets: Arc<Mutex<usize>>,
        dispose: Option<KeybindDisposeFn>,
        is_mac: bool,
    }

    impl Fixture {
        fn setup(overrides: &[(&str, &str)], is_mac: bool) -> Self {
            let changes = Arc::new(Mutex::new(Vec::new()));
            let suppression = Arc::new(Mutex::new(Vec::new()));
            let notifications = Arc::new(Mutex::new(Vec::new()));
            let resets = Arc::new(Mutex::new(0));
            let target = Arc::new(KeybindEventTarget::new());

            let map: BTreeMap<String, String> = overrides
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect();

            let notifications_cb = Arc::clone(&notifications);
            let controller = create_keybind_settings_controller(
                KeybindSettingsControllerInput {
                    command: Arc::new(MockCommand {
                        catalog: vec![
                            KeybindCommandItem {
                                id: "session.alpha".to_owned(),
                                title: "Alpha".to_owned(),
                                section: None,
                                keybind: Some("mod+a".to_owned()),
                                hidden: None,
                            },
                            KeybindCommandItem {
                                id: "session.beta".to_owned(),
                                title: "Beta".to_owned(),
                                section: None,
                                keybind: Some("mod+b".to_owned()),
                                hidden: None,
                            },
                        ],
                        options: Vec::new(),
                        suppression: Arc::clone(&suppression),
                    }),
                    settings: Arc::new(MockSettings {
                        overrides: Arc::new(Mutex::new(map)),
                        changes: Arc::clone(&changes),
                        resets: Arc::clone(&resets),
                    }),
                    target: Some(Arc::clone(&target)),
                    notify: Some(Arc::new(move |toast| {
                        notifications_cb.lock().unwrap().push(toast);
                    })),
                    is_mac: Some(is_mac),
                },
                Arc::new(MockLanguage),
            );

            let dispose = controller.listen();

            Self {
                controller,
                target,
                changes,
                suppression,
                notifications,
                resets,
                dispose: Some(dispose),
                is_mac,
            }
        }

        fn mod_key(&self, key: &str) -> KeyboardEvent {
            KeyboardEvent {
                key: key.to_owned(),
                ctrl_key: !self.is_mac,
                meta_key: self.is_mac,
                ..KeyboardEvent::default()
            }
        }

        fn dispose(&mut self) {
            if let Some(dispose) = self.dispose.take() {
                dispose();
            }
        }
    }

    // 1:1 port of `packages/app/test-browser/settings-keybinds.test.ts` test 1
    #[test]
    fn derives_the_catalog_effective_bindings_and_filtered_groups() {
        let mut state = Fixture::setup(&[("session.beta", "alt+k")], false);

        assert_eq!(state.controller.catalog().title("session.alpha"), "Alpha");
        assert_eq!(state.controller.catalog().keybind("session.beta"), "Alt+K");
        assert_eq!(
            state
                .controller
                .catalog()
                .filtered("alt k")
                .get(&KeybindGroup::Session),
            Some(&vec!["session.beta".to_owned()])
        );
        assert!(state.controller.settings().has_overrides());

        state.dispose();
    }

    // 1:1 port of `packages/app/test-browser/settings-keybinds.test.ts` test 2
    #[test]
    fn captures_bindings_rejects_conflicts_and_restores_command_handling() {
        let mut state = Fixture::setup(&[], false);

        state.controller.capture().toggle("session.beta");
        let conflict_event = state.target.dispatch_keydown(state.mod_key("a"));
        assert!(conflict_event.default_prevented);
        assert!(conflict_event.propagation_stopped);
        assert!(conflict_event.immediate_propagation_stopped);
        assert_eq!(*state.changes.lock().unwrap(), Vec::<(String, String)>::new());
        assert_eq!(state.notifications.lock().unwrap().len(), 1);
        assert_eq!(
            state.controller.capture().active().as_deref(),
            Some("session.beta")
        );

        state.target.dispatch_keydown(state.mod_key("x"));
        assert_eq!(
            *state.changes.lock().unwrap(),
            vec![("session.beta".to_owned(), "mod+x".to_owned())]
        );
        assert_eq!(*state.suppression.lock().unwrap(), vec![false, true]);
        assert_eq!(state.controller.capture().active(), None);

        state.controller.capture().toggle("session.alpha");
        state.dispose();
        assert_eq!(
            *state.suppression.lock().unwrap(),
            vec![false, true, false, true]
        );
        state.target.dispatch_keydown(state.mod_key("z"));
        assert_eq!(
            *state.changes.lock().unwrap(),
            vec![("session.beta".to_owned(), "mod+x".to_owned())]
        );
    }

    // 1:1 port of `packages/app/test-browser/settings-keybinds.test.ts` test 3
    #[test]
    fn resets_persisted_overrides_and_reports_success() {
        let mut state = Fixture::setup(&[("session.alpha", "none")], false);

        state.controller.settings().reset();
        assert_eq!(*state.resets.lock().unwrap(), 1);
        assert_eq!(
            state.notifications.lock().unwrap()[0].title,
            "settings.shortcuts.reset.toast.title"
        );

        state.dispose();
    }

    #[test]
    fn handles_escape_clear_modifiers_toggle_and_macos_recording() {
        let mut state = Fixture::setup(&[], true);

        // Modifier-only press does nothing while capture stays active.
        state.controller.capture().toggle("session.beta");
        state.target.dispatch_keydown(KeyboardEvent {
            key: "Meta".to_owned(),
            meta_key: true,
            ..KeyboardEvent::default()
        });
        assert_eq!(
            state.controller.capture().active().as_deref(),
            Some("session.beta")
        );
        assert!(state.changes.lock().unwrap().is_empty());

        // Escape cancels capture and re-enables command keybinds.
        state.target.dispatch_keydown(KeyboardEvent::new("Escape"));
        assert_eq!(state.controller.capture().active(), None);
        assert_eq!(*state.suppression.lock().unwrap(), vec![false, true]);

        // Unmodified Backspace clears binding to "none".
        state.controller.capture().toggle("session.beta");
        state
            .target
            .dispatch_keydown(KeyboardEvent::new("Backspace"));
        assert_eq!(
            *state.changes.lock().unwrap(),
            vec![("session.beta".to_owned(), "none".to_owned())]
        );
        assert_eq!(state.controller.capture().active(), None);

        // macOS records meta as mod and ctrl as ctrl.
        state.controller.capture().toggle("session.beta");
        state.target.dispatch_keydown(KeyboardEvent {
            key: "k".to_owned(),
            meta_key: true,
            ctrl_key: true,
            shift_key: true,
            ..KeyboardEvent::default()
        });
        assert_eq!(
            *state.changes.lock().unwrap(),
            vec![
                ("session.beta".to_owned(), "none".to_owned()),
                ("session.beta".to_owned(), "mod+ctrl+shift+k".to_owned()),
            ]
        );

        // Toggling the same id stops capture.
        state.controller.capture().toggle("session.alpha");
        assert_eq!(
            state.controller.capture().active().as_deref(),
            Some("session.alpha")
        );
        state.controller.capture().toggle("session.alpha");
        assert_eq!(state.controller.capture().active(), None);

        state.dispose();
    }

    #[test]
    fn classifies_groups_hides_suggested_and_extracts_valid_overrides() {
        assert_eq!(group_key(KeybindGroup::General), "settings.shortcuts.group.general");
        assert_eq!(
            group_key(KeybindGroup::ModelAndAgent),
            "settings.shortcuts.group.modelAndAgent"
        );
        assert_eq!(group_for("command.palette", None), KeybindGroup::General);
        assert_eq!(group_for("model.pick", None), KeybindGroup::ModelAndAgent);
        assert_eq!(group_for("agent.next", None), KeybindGroup::ModelAndAgent);
        assert_eq!(group_for("mcp.toggle", None), KeybindGroup::ModelAndAgent);
        assert_eq!(group_for("file.open", None), KeybindGroup::Navigation);
        assert_eq!(group_for("fileTree.toggle", None), KeybindGroup::Navigation);
        assert_eq!(group_for("prompt.submit", None), KeybindGroup::Prompt);
        assert_eq!(group_for("review.open", None), KeybindGroup::Session);
        assert_eq!(
            group_for("session.alpha", Some(CommandSection::Terminal)),
            KeybindGroup::Terminal
        );

        assert_eq!(
            extract_keybinds(&json!({ "a": "mod+a", "b": 123, "c": null })),
            BTreeMap::from([("a".to_owned(), "mod+a".to_owned())])
        );
        assert!(extract_keybinds(&json!(["not", "an", "object"])).is_empty());
    }
}
