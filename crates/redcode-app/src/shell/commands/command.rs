//! 1:1 port of `packages/app/src/shell/commands/command.tsx`
//! (including keybind parsing/matching/formatting re-exports from `keys.ts`).

use crate::runtime::persistence::schema::de_optional_lossy;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub const IS_MAC: bool = cfg!(target_os = "macos");

pub const DEFAULT_PALETTE_KEYBIND: &str = "mod+k,mod+shift+p";

const PALETTE_ID: &str = "command.palette";

const SUGGESTED_PREFIX: &str = "suggested.";

/// Built-in GUI extensions republished these commands under new ids.
/// Mirrors `keybindRenames` in `packages/app/src/settings/keybinds/migration.ts`.
pub const KEYBIND_RENAMES: &[(&str, &str)] = &[
    ("app.checkForUpdates", "updater.check"),
    ("server.pair", "pairing.open"),
    ("server.ssh.add", "ssh.add"),
    ("debugBar.toggle", "debug.toggle"),
    ("session.btw", "btw.ask"),
    ("session.design", "design.open"),
    ("summary.toggle", "details.toggle"),
    ("session.summary.toggle", "details.toggle"),
];

pub type KeyLabelTranslator<'a> = &'a dyn Fn(&str) -> String;

fn default_english_key_label(key: &str) -> &'static str {
    match key {
        "common.key.ctrl" => "Ctrl",
        "common.key.alt" => "Alt",
        "common.key.shift" => "Shift",
        "common.key.meta" => "Meta",
        "common.key.space" => "Space",
        "common.key.backspace" => "Backspace",
        "common.key.enter" => "Enter",
        "common.key.tab" => "Tab",
        "common.key.delete" => "Delete",
        "common.key.home" => "Home",
        "common.key.end" => "End",
        "common.key.pageUp" => "Page Up",
        "common.key.pageDown" => "Page Down",
        "common.key.insert" => "Insert",
        "common.key.esc" => "ESC",
        _ => "",
    }
}

fn key_text(key: &str, t: Option<KeyLabelTranslator<'_>>) -> String {
    match t {
        Some(translate) => translate(key),
        None => default_english_key_label(key).to_owned(),
    }
}

/// Headless keyboard event payload matching browser `KeyboardEvent` fields used by commands & menus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardEvent {
    pub key: String,
    pub code: String,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
    pub editable_target: bool,
    pub default_prevented: bool,
}

impl KeyboardEvent {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ..Self::default()
        }
    }
}

fn normalize_key(key: &str) -> String {
    match key {
        "," => "comma".to_owned(),
        "+" => "plus".to_owned(),
        " " => "space".to_owned(),
        other => other.to_lowercase(),
    }
}

pub fn key_from_keyboard_event(event: &KeyboardEvent) -> String {
    let key = normalize_key(&event.key);
    let is_ascii_alnum = key.len() == 1
        && key
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());

    if !event.alt_key || is_ascii_alnum {
        return key;
    }

    if !event.code.starts_with("Key") || event.code.len() != 4 {
        return key;
    }

    event.code[3..].to_lowercase()
}

pub type KeybindConfig = String;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keybind {
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
}

pub fn parse_keybind_for_platform(config: &str, is_mac: bool) -> Vec<Keybind> {
    if config.is_empty() || config == "none" {
        return Vec::new();
    }

    config
        .split(',')
        .map(|combo| {
            let lowered = combo.trim().to_lowercase();
            let mut keybind = Keybind::default();

            for part in lowered.split('+') {
                match part {
                    "ctrl" | "control" => keybind.ctrl = true,
                    "meta" | "cmd" | "command" => keybind.meta = true,
                    "mod" => {
                        if is_mac {
                            keybind.meta = true;
                        } else {
                            keybind.ctrl = true;
                        }
                    }
                    "alt" | "option" => keybind.alt = true,
                    "shift" => keybind.shift = true,
                    other => keybind.key = other.to_owned(),
                }
            }

            keybind
        })
        .collect()
}

pub fn parse_keybind(config: &str) -> Vec<Keybind> {
    parse_keybind_for_platform(config, IS_MAC)
}

pub fn match_keybind(keybinds: &[Keybind], event: &KeyboardEvent) -> bool {
    let event_key = key_from_keyboard_event(event);

    for kb in keybinds {
        if kb.key == event_key
            && kb.ctrl == event.ctrl_key
            && kb.meta == event.meta_key
            && kb.shift == event.shift_key
            && kb.alt == event.alt_key
        {
            return true;
        }
    }

    false
}

fn display_keybind_parts(
    kb: &Keybind,
    is_mac: bool,
    t: Option<KeyLabelTranslator<'_>>,
) -> Vec<String> {
    let mut parts = Vec::new();

    if kb.ctrl {
        parts.push(if is_mac {
            "⌃".to_owned()
        } else {
            key_text("common.key.ctrl", t)
        });
    }
    if kb.alt {
        parts.push(if is_mac {
            "⌥".to_owned()
        } else {
            key_text("common.key.alt", t)
        });
    }
    if kb.shift {
        parts.push(if is_mac {
            "⇧".to_owned()
        } else {
            key_text("common.key.shift", t)
        });
    }
    if kb.meta {
        parts.push(if is_mac {
            "⌘".to_owned()
        } else {
            key_text("common.key.meta", t)
        });
    }

    if kb.key.is_empty() {
        return parts;
    }

    let key = kb.key.to_lowercase();
    let display_key = match key.as_str() {
        "arrowup" => "↑".to_owned(),
        "arrowdown" => "↓".to_owned(),
        "arrowleft" => "←".to_owned(),
        "arrowright" => "→".to_owned(),
        "comma" => ",".to_owned(),
        "plus" => "+".to_owned(),
        "backspace" => key_text("common.key.backspace", t),
        "delete" => key_text("common.key.delete", t),
        "end" => key_text("common.key.end", t),
        "enter" => key_text("common.key.enter", t),
        "esc" | "escape" => key_text("common.key.esc", t),
        "home" => key_text("common.key.home", t),
        "insert" => key_text("common.key.insert", t),
        "pagedown" => key_text("common.key.pageDown", t),
        "pageup" => key_text("common.key.pageUp", t),
        "space" => key_text("common.key.space", t),
        "tab" => key_text("common.key.tab", t),
        _ => {
            let mut chars = key.chars();
            match chars.next() {
                None => String::new(),
                Some(first) if chars.as_str().is_empty() => first.to_uppercase().to_string(),
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            }
        }
    };

    parts.push(display_key);
    parts
}

pub fn format_keybind_parts_for_platform(
    config: &str,
    is_mac: bool,
    t: Option<KeyLabelTranslator<'_>>,
) -> Vec<String> {
    if config.is_empty() || config == "none" {
        return Vec::new();
    }
    let keybinds = parse_keybind_for_platform(config, is_mac);
    keybinds
        .first()
        .map(|kb| display_keybind_parts(kb, is_mac, t))
        .unwrap_or_default()
}

pub fn format_keybind_parts(config: &str, t: Option<KeyLabelTranslator<'_>>) -> Vec<String> {
    format_keybind_parts_for_platform(config, IS_MAC, t)
}

pub fn format_keybind_for_platform(
    config: &str,
    is_mac: bool,
    t: Option<KeyLabelTranslator<'_>>,
) -> String {
    let parts = format_keybind_parts_for_platform(config, is_mac, t);
    if parts.is_empty() {
        return String::new();
    }
    if is_mac {
        parts.join("")
    } else {
        parts.join("+")
    }
}

pub fn format_keybind(config: &str, t: Option<KeyLabelTranslator<'_>>) -> String {
    format_keybind_for_platform(config, IS_MAC, t)
}

fn action_id(id: &str) -> &str {
    id.strip_prefix(SUGGESTED_PREFIX).unwrap_or(id)
}

fn signature(key: &str, ctrl: bool, meta: bool, shift: bool, alt: bool) -> String {
    let mask = (u8::from(ctrl))
        | (u8::from(meta) << 1)
        | (u8::from(shift) << 2)
        | (u8::from(alt) << 3);
    format!("{key}:{mask}")
}

fn signature_from_event(event: &KeyboardEvent) -> String {
    signature(
        &key_from_keyboard_event(event),
        event.ctrl_key,
        event.meta_key,
        event.shift_key,
        event.alt_key,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandSection {
    General,
    Session,
    Navigation,
    Model,
    Terminal,
    Prompt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandSource {
    Palette,
    Keybind,
    Slash,
}

pub type CommandWhenFn = Arc<dyn Fn(&KeyboardEvent) -> bool + Send + Sync>;
pub type CommandSelectFn = Arc<dyn Fn(Option<CommandSource>, Option<&str>) + Send + Sync>;
pub type CommandHighlightCleanup = Box<dyn FnOnce() + Send>;
pub type CommandHighlightFn = Arc<dyn Fn() -> Option<CommandHighlightCleanup> + Send + Sync>;

#[derive(Clone, Default)]
pub struct CommandOption {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    /// Section of Settings > Shortcuts. Host commands leave it unset and are placed by id prefix.
    pub section: Option<CommandSection>,
    pub keybind: Option<KeybindConfig>,
    pub slash: Option<String>,
    pub slash_arguments: Option<bool>,
    /// Listed right after the option whose slash name this is, when one is registered.
    pub slash_after: Option<String>,
    pub suggested: Option<bool>,
    /// Listed when the command palette opens without a query. Host commands are listed by id instead.
    pub featured: Option<bool>,
    pub disabled: Option<bool>,
    pub hidden: Option<bool>,
    /// The keybind also fires while a text field has focus.
    pub editable: Option<bool>,
    pub when: Option<CommandWhenFn>,
    pub on_select: Option<CommandSelectFn>,
    pub on_highlight: Option<CommandHighlightFn>,
}

impl CommandOption {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            ..Self::default()
        }
    }
}

impl fmt::Debug for CommandOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandOption")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("description", &self.description)
            .field("category", &self.category)
            .field("section", &self.section)
            .field("keybind", &self.keybind)
            .field("slash", &self.slash)
            .field("slash_arguments", &self.slash_arguments)
            .field("slash_after", &self.slash_after)
            .field("suggested", &self.suggested)
            .field("featured", &self.featured)
            .field("disabled", &self.disabled)
            .field("hidden", &self.hidden)
            .field("editable", &self.editable)
            .field("when", &self.when.as_ref().map(|_| "<fn>"))
            .field("on_select", &self.on_select.as_ref().map(|_| "<fn>"))
            .field("on_highlight", &self.on_highlight.as_ref().map(|_| "<fn>"))
            .finish()
    }
}

pub fn command_palette_options(options: &[CommandOption]) -> Vec<CommandOption> {
    options
        .iter()
        .filter(|option| {
            !option.disabled.unwrap_or(false)
                && !option.hidden.unwrap_or(false)
                && !option.id.starts_with(SUGGESTED_PREFIX)
                && option.id != "file.open"
        })
        .cloned()
        .collect()
}

pub fn resolve_keybind_option<'a>(
    candidates: Option<&'a [CommandOption]>,
    event: &KeyboardEvent,
) -> Option<&'a CommandOption> {
    let candidates = candidates?;
    candidates
        .iter()
        .find(|option| option.when.as_ref().is_some_and(|when| when(event)))
        .or_else(|| candidates.iter().find(|option| option.when.is_none()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCatalogItem {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub section: Option<CommandSection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keybind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
}

pub type CommandCatalog = BTreeMap<String, CommandCatalogItem>;

pub fn decode_command_catalog(value: &Value) -> Result<CommandCatalog> {
    let Some(obj) = value.as_object() else {
        bail!("CommandCatalog must be an object");
    };
    let mut out = BTreeMap::new();
    for (id, raw_item) in obj {
        let item: CommandCatalogItem = serde_json::from_value(raw_item.clone())?;
        out.insert(id.clone(), item);
    }
    Ok(out)
}

pub fn encode_command_catalog(catalog: &CommandCatalog) -> Value {
    let mut map = Map::new();
    for (id, item) in catalog {
        map.insert(id.clone(), serde_json::to_value(item).unwrap_or(Value::Null));
    }
    Value::Object(map)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandCatalogEntry {
    pub id: String,
    pub item: CommandCatalogItem,
}

pub type CommandOptionsAccessor = Arc<dyn Fn() -> Vec<CommandOption> + Send + Sync>;

static NEXT_REGISTRATION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct CommandRegistration {
    pub id: u64,
    pub key: Option<String>,
    pub options: CommandOptionsAccessor,
}

impl CommandRegistration {
    pub fn new(key: Option<String>, options: CommandOptionsAccessor) -> Self {
        Self {
            id: NEXT_REGISTRATION_ID.fetch_add(1, Ordering::Relaxed),
            key,
            options,
        }
    }
}

impl fmt::Debug for CommandRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandRegistration")
            .field("id", &self.id)
            .field("key", &self.key)
            .field("options", &"<fn>")
            .finish()
    }
}

pub fn add_command_registration(
    registrations: &[CommandRegistration],
    entry: CommandRegistration,
) -> Vec<CommandRegistration> {
    let mut next = Vec::with_capacity(registrations.len() + 1);
    next.push(entry);
    next.extend_from_slice(registrations);
    next
}

pub fn active_command_registrations(
    registrations: &[CommandRegistration],
) -> Vec<CommandRegistration> {
    let mut keys = HashSet::new();
    registrations
        .iter()
        .filter(|entry| match &entry.key {
            None => true,
            Some(key) => keys.insert(key.clone()),
        })
        .cloned()
        .collect()
}

/// Each option with `slash_after` follows the first option with that slash name, so a command from
/// another registration can sit inside that registration's slash list.
pub fn place_after_slash(options: Vec<CommandOption>) -> Vec<CommandOption> {
    let mut anchors: HashMap<String, usize> = HashMap::new();
    for (index, option) in options.iter().enumerate() {
        if let Some(ref slash) = option.slash
            && !slash.is_empty()
            && option.slash_after.is_none()
        {
            anchors.entry(slash.clone()).or_insert(index);
        }
    }

    let moved_indices: HashSet<usize> = options
        .iter()
        .enumerate()
        .filter_map(|(index, option)| {
            let target = option.slash_after.as_deref()?;
            if !target.is_empty() && anchors.contains_key(target) {
                Some(index)
            } else {
                None
            }
        })
        .collect();

    if moved_indices.is_empty() {
        return options;
    }

    let moved: Vec<CommandOption> = options
        .iter()
        .enumerate()
        .filter_map(|(index, option)| {
            if moved_indices.contains(&index) {
                Some(option.clone())
            } else {
                None
            }
        })
        .collect();

    let mut out = Vec::with_capacity(options.len());
    for (index, option) in options.into_iter().enumerate() {
        if moved_indices.contains(&index) {
            continue;
        }
        let anchor_slash = option
            .slash
            .as_ref()
            .filter(|slash| anchors.get(*slash) == Some(&index))
            .cloned();
        out.push(option);
        if let Some(slash) = anchor_slash {
            for item in &moved {
                if item.slash_after.as_deref() == Some(slash.as_str()) {
                    out.push(item.clone());
                }
            }
        }
    }
    out
}

/// Headless command registry and keybind dispatcher (1:1 port of `CommandProvider` / `useCommand`).
#[derive(Clone, Debug)]
pub struct CommandController {
    registrations: Vec<CommandRegistration>,
    suspend_count: usize,
    catalog: CommandCatalog,
    custom_keybinds: BTreeMap<String, KeybindConfig>,
    dialog_active: bool,
    suggested_category: String,
}

impl Default for CommandController {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandController {
    pub fn new() -> Self {
        Self {
            registrations: Vec::new(),
            suspend_count: 0,
            catalog: BTreeMap::new(),
            custom_keybinds: BTreeMap::new(),
            dialog_active: false,
            suggested_category: "Suggested".to_owned(),
        }
    }

    pub fn set_dialog_active(&mut self, active: bool) {
        self.dialog_active = active;
    }

    pub fn set_custom_keybind(&mut self, id: impl Into<String>, config: KeybindConfig) {
        self.custom_keybinds.insert(id.into(), config);
    }

    pub fn clear_custom_keybind(&mut self, id: &str) {
        self.custom_keybinds.remove(id);
    }

    pub fn set_catalog(&mut self, catalog: CommandCatalog) {
        self.catalog = catalog;
    }

    pub fn catalog_map(&self) -> &CommandCatalog {
        &self.catalog
    }

    pub fn register(&mut self, key: Option<String>, options: CommandOptionsAccessor) -> u64 {
        let entry = CommandRegistration::new(key, options);
        let id = entry.id;
        self.registrations = add_command_registration(&self.registrations, entry);
        id
    }

    pub fn unregister(&mut self, registration_id: u64) {
        self.registrations.retain(|entry| entry.id != registration_id);
    }

    fn bind(&self, id: &str, default_bind: Option<&str>) -> Option<KeybindConfig> {
        let custom = self.custom_keybinds.get(action_id(id)).map(String::as_str);
        let config = custom.or(default_bind)?;
        if config.is_empty() || config == "none" {
            return None;
        }
        Some(config.to_owned())
    }

    pub fn registered(&self) -> Vec<CommandOption> {
        let mut seen = HashSet::new();
        let mut all = Vec::new();

        for reg in active_command_registrations(&self.registrations) {
            for opt in (reg.options)() {
                if !seen.insert(opt.id.clone()) {
                    continue;
                }
                all.push(opt);
            }
        }

        place_after_slash(all)
    }

    /// Reconciles registered command metadata into the persisted catalog and drops renamed stale entries.
    pub fn sync_catalog(&mut self) {
        for opt in self.registered() {
            if opt.title.is_empty() {
                continue;
            }
            self.catalog.insert(
                action_id(&opt.id).to_owned(),
                CommandCatalogItem {
                    title: opt.title,
                    description: opt.description,
                    category: opt.category,
                    section: opt.section,
                    keybind: opt.keybind,
                    slash: opt.slash,
                    hidden: None,
                },
            );
        }

        for &(stale_id, _) in KEYBIND_RENAMES {
            self.catalog.remove(stale_id);
        }
    }

    pub fn catalog(&self) -> Vec<CommandCatalogEntry> {
        self.catalog
            .iter()
            .map(|(id, item)| CommandCatalogEntry {
                id: id.clone(),
                item: item.clone(),
            })
            .collect()
    }

    pub fn options(&self) -> Vec<CommandOption> {
        let resolved: Vec<CommandOption> = self
            .registered()
            .into_iter()
            .map(|mut opt| {
                opt.keybind = self.bind(&opt.id, opt.keybind.as_deref());
                opt
            })
            .collect();

        let suggested: Vec<CommandOption> = resolved
            .iter()
            .filter(|x| x.suggested.unwrap_or(false) && !x.disabled.unwrap_or(false))
            .map(|x| {
                let mut copy = x.clone();
                copy.id = format!("{SUGGESTED_PREFIX}{}", x.id);
                copy.category = Some(self.suggested_category.clone());
                copy
            })
            .collect();

        let mut out = Vec::with_capacity(suggested.len() + resolved.len());
        out.extend(suggested);
        out.extend(resolved);
        out
    }

    pub fn suspended(&self) -> bool {
        self.suspend_count > 0
    }

    pub fn keybinds(&mut self, enabled: bool) {
        if enabled {
            self.suspend_count = self.suspend_count.saturating_sub(1);
        } else {
            self.suspend_count += 1;
        }
    }

    fn keybind_config(&self, id: &str) -> Option<KeybindConfig> {
        if id == PALETTE_ID {
            return Some(
                self.custom_keybinds
                    .get(PALETTE_ID)
                    .cloned()
                    .unwrap_or_else(|| DEFAULT_PALETTE_KEYBIND.to_owned()),
            );
        }
        let base = action_id(id);
        if let Some(opt) = self.options().into_iter().find(|x| action_id(&x.id) == base) {
            return opt.keybind;
        }
        let catalog_bind = self.catalog.get(base).and_then(|c| c.keybind.as_deref());
        self.bind(base, catalog_bind)
    }

    pub fn keybind(&self, id: &str) -> String {
        match self.keybind_config(id) {
            Some(config) => format_keybind(&config, None),
            None => String::new(),
        }
    }

    pub fn keybind_parts(&self, id: &str) -> Vec<String> {
        match self.keybind_config(id) {
            Some(config) => format_keybind_parts(&config, None),
            None => Vec::new(),
        }
    }

    /// The event matches the command's effective keybind (user override or default).
    pub fn matches(&self, id: &str, event: &KeyboardEvent) -> bool {
        self.keybind_config(id)
            .is_some_and(|config| match_keybind(&parse_keybind(&config), event))
    }

    pub fn trigger(&self, id: &str, source: Option<CommandSource>, input: Option<&str>) -> bool {
        let mut map: HashMap<String, CommandOption> = HashMap::new();
        for option in self.options() {
            let base = action_id(&option.id).to_owned();
            map.insert(option.id.clone(), option.clone());
            map.insert(base, option);
        }

        let Some(option) = map.get(id) else {
            return false;
        };
        if let Some(ref on_select) = option.on_select {
            on_select(source, input);
            true
        } else {
            false
        }
    }

    pub fn show(&self) -> bool {
        self.trigger(PALETTE_ID, Some(CommandSource::Palette), None)
    }

    pub fn handle_key_down(&self, event: &mut KeyboardEvent) -> bool {
        if self.suspended() || self.dialog_active {
            return false;
        }

        let sig = signature_from_event(event);
        let palette_config = self
            .custom_keybinds
            .get(PALETTE_ID)
            .map(String::as_str)
            .unwrap_or(DEFAULT_PALETTE_KEYBIND);
        let palette_sigs: HashSet<String> = parse_keybind(palette_config)
            .into_iter()
            .map(|kb| signature(&kb.key, kb.ctrl, kb.meta, kb.shift, kb.alt))
            .collect();
        let is_palette = palette_sigs.contains(&sig);

        let mut keymap: HashMap<String, Vec<CommandOption>> = HashMap::new();
        for option in self.options() {
            if option.id.starts_with(SUGGESTED_PREFIX) || option.disabled.unwrap_or(false) {
                continue;
            }
            let Some(ref kb_config) = option.keybind else {
                continue;
            };
            for kb in parse_keybind(kb_config) {
                if kb.key.is_empty() {
                    continue;
                }
                let kb_sig = signature(&kb.key, kb.ctrl, kb.meta, kb.shift, kb.alt);
                keymap.entry(kb_sig).or_default().push(option.clone());
            }
        }

        let option = resolve_keybind_option(keymap.get(&sig).map(Vec::as_slice), event).cloned();
        let modified = event.ctrl_key || event.meta_key || event.alt_key;
        let is_tab = event.key == "Tab";

        if event.editable_target
            && !is_palette
            && !option.as_ref().is_some_and(|o| o.editable.unwrap_or(false))
            && !modified
            && !is_tab
        {
            return false;
        }

        if is_palette {
            event.default_prevented = true;
            self.show();
            return true;
        }

        let Some(opt) = option else {
            return false;
        };
        event.default_prevented = true;
        if let Some(ref on_select) = opt.on_select {
            on_select(Some(CommandSource::Keybind), None);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn command_catalog_persistence_validates_metadata_and_omits_executable_fields() {
        let catalog = decode_command_catalog(&json!({
            "open": { "title": "Open", "keybind": "mod+o", "hidden": false, "onSelect": "invalid" },
            "shell": { "title": "Terminal", "section": "terminal" },
            "stale": { "title": "Stale", "section": "removed" }
        }))
        .unwrap();

        assert_eq!(
            catalog,
            BTreeMap::from([
                (
                    "open".to_owned(),
                    CommandCatalogItem {
                        title: "Open".to_owned(),
                        description: None,
                        category: None,
                        section: None,
                        keybind: Some("mod+o".to_owned()),
                        slash: None,
                        hidden: Some(false),
                    }
                ),
                (
                    "shell".to_owned(),
                    CommandCatalogItem {
                        title: "Terminal".to_owned(),
                        description: None,
                        category: None,
                        section: Some(CommandSection::Terminal),
                        keybind: None,
                        slash: None,
                        hidden: None,
                    }
                ),
                (
                    "stale".to_owned(),
                    CommandCatalogItem {
                        title: "Stale".to_owned(),
                        description: None,
                        category: None,
                        section: None,
                        keybind: None,
                        slash: None,
                        hidden: None,
                    }
                ),
            ])
        );

        assert_eq!(decode_command_catalog(&json!({})).unwrap(), BTreeMap::new());
        assert!(decode_command_catalog(&json!({ "open": { "title": 1 } })).is_err());
        assert_eq!(
            decode_command_catalog(&encode_command_catalog(&catalog)).unwrap(),
            catalog
        );
    }

    #[test]
    fn command_palette_options_keeps_visible_enabled_commands() {
        let mut hidden = CommandOption::new("hidden", "Hidden");
        hidden.hidden = Some(true);
        let mut disabled = CommandOption::new("disabled", "Disabled");
        disabled.disabled = Some(true);

        let options = vec![
            CommandOption::new("settings.open", "Open settings"),
            CommandOption::new("session.undo", "Undo"),
            CommandOption::new("suggested.session.undo", "Undo"),
            CommandOption::new("file.open", "Open file"),
            hidden,
            disabled,
        ];

        let ids: Vec<String> = command_palette_options(&options)
            .into_iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(ids, vec!["settings.open", "session.undo"]);
    }

    #[test]
    fn command_registrations_shadow_keyed_owners_restore_previous_and_keep_unkeyed_additive() {
        let one: CommandOptionsAccessor = Arc::new(|| vec![CommandOption::new("one", "One")]);
        let two: CommandOptionsAccessor = Arc::new(|| vec![CommandOption::new("two", "Two")]);

        let reg_one = CommandRegistration::new(Some("layout".to_owned()), Arc::clone(&one));
        let reg_two = CommandRegistration::new(Some("layout".to_owned()), Arc::clone(&two));
        let reg_two_id = reg_two.id;

        let registrations = add_command_registration(&[reg_one], reg_two);
        assert_eq!(registrations.len(), 2);

        let active_ids: Vec<String> = active_command_registrations(&registrations)
            .into_iter()
            .flat_map(|e| (e.options)())
            .map(|o| o.id)
            .collect();
        assert_eq!(active_ids, vec!["two"]);

        let remaining: Vec<CommandRegistration> = registrations
            .into_iter()
            .filter(|e| e.id != reg_two_id)
            .collect();
        let restored_ids: Vec<String> = active_command_registrations(&remaining)
            .into_iter()
            .flat_map(|e| (e.options)())
            .map(|o| o.id)
            .collect();
        assert_eq!(restored_ids, vec!["one"]);

        let unkeyed_one = CommandRegistration::new(None, one);
        let unkeyed_two = CommandRegistration::new(None, two);
        let unkeyed_ids: Vec<String> =
            active_command_registrations(&add_command_registration(&[unkeyed_one], unkeyed_two))
                .into_iter()
                .flat_map(|e| (e.options)())
                .map(|o| o.id)
                .collect();
        assert_eq!(unkeyed_ids, vec!["two", "one"]);
    }

    #[test]
    fn resolve_keybind_option_prefers_contextual_command_only_in_its_context() {
        for inside in [true, false] {
            let fallback = CommandOption::new("tab.close", "Close tab");
            let mut contextual = CommandOption::new("terminal.close", "Close terminal");
            contextual.when = Some(Arc::new(move |_| inside));

            let candidates = [fallback, contextual];
            let resolved =
                resolve_keybind_option(Some(&candidates), &KeyboardEvent::default()).unwrap();
            assert_eq!(
                resolved.id,
                if inside { "terminal.close" } else { "tab.close" }
            );
        }
    }

    #[test]
    fn parse_keybind_handles_aliases_multiple_combos_and_disabled_bindings() {
        let keybinds = parse_keybind("control+option+k, mod+shift+comma");

        assert_eq!(keybinds.len(), 2);
        assert_eq!(
            keybinds[0],
            Keybind {
                key: "k".to_owned(),
                ctrl: true,
                meta: false,
                shift: false,
                alt: true,
            }
        );
        assert!(keybinds[1].shift);
        assert_eq!(keybinds[1].key, "comma");
        assert!(keybinds[1].ctrl || keybinds[1].meta);
        assert!(parse_keybind("none").is_empty());
        assert!(parse_keybind("").is_empty());
    }

    #[test]
    fn match_keybind_cases_match_ts_suite() {
        // happy-dom never reports a Mac platform, so mod is Ctrl here.
        let rows: &[(&str, KeyboardEvent, bool)] = &[
            (
                "ctrl+comma",
                KeyboardEvent {
                    key: ",".to_owned(),
                    ctrl_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "shift+plus",
                KeyboardEvent {
                    key: "+".to_owned(),
                    shift_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "meta+space",
                KeyboardEvent {
                    key: " ".to_owned(),
                    meta_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "ctrl+comma",
                KeyboardEvent {
                    key: ",".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                false,
            ),
            (
                "mod+alt+[",
                KeyboardEvent {
                    key: "[".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "mod+alt+]",
                KeyboardEvent {
                    key: "]".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "mod+alt+[",
                KeyboardEvent {
                    key: "[".to_owned(),
                    meta_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                false,
            ),
            // macOS Option turns L into ¬; the physical key still matches.
            (
                "meta+alt+l",
                KeyboardEvent {
                    key: "¬".to_owned(),
                    code: "KeyL".to_owned(),
                    meta_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
        ];

        for (config, event, expected) in rows {
            assert_eq!(
                match_keybind(&parse_keybind_for_platform(config, false), event),
                *expected,
                "config={config} key={}",
                event.key
            );
        }
    }

    #[test]
    fn format_keybind_returns_human_readable_output_for_the_first_combo() {
        let display = format_keybind("ctrl+alt+arrowup", None);

        assert!(display.contains('↑'));
        assert!(display.contains("Ctrl") || display.contains('⌃'));
        assert!(display.contains("Alt") || display.contains('⌥'));
        assert_eq!(format_keybind("none", None), "");
        assert!(format_keybind("mod+k,mod+p", None).contains('K'));
        assert!(!format_keybind("mod+k,mod+p", None).contains('P'));
    }
}
