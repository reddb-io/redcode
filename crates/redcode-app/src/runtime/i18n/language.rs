//! 1:1 port of `packages/app/src/runtime/i18n/language.tsx`.
//!
//! Rule 8 (English-only): UI dictionaries use the English (`en`) catalog with
//! English fallback and do not bundle non-English locale tables, while preserving
//! `languageSchema`, locale normalization, RTL direction, native bundle generation,
//! and the full `LanguageContext` contract.

use crate::runtime::i18n::desktop_native::{
    DESKTOP_NATIVE_ENGLISH, DESKTOP_NATIVE_LABELS, DESKTOP_NATIVE_LOCALES,
    DESKTOP_NATIVE_LOCALE_TAGS, DesktopNativeBundle, DesktopNativeLocale,
    create_desktop_native_bundle, desktop_native_locale_tag, detect_desktop_native_locale,
};
use crate::runtime::persistence::schema::{fallback, with_initial};
use crate::runtime::persistence::storage::{KvStorage, Persist, PersistTarget};
use crate::ui::context::i18n::{
    UiI18n, UiI18nParamValue, UiI18nParams, UiI18nSource, UiPluralCategory, create_ui_i18n,
    localized_list_separator, plural_category, plural_key, resolve_template,
};
use crate::ui::i18n::en::EN_ENTRIES;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

pub type Locale = DesktopNativeLocale;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

impl Direction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

pub const RTL_LOCALES: [&str; 6] = ["ar", "he", "ur", "pa", "fa", "dv"];

pub fn locale_direction(locale: &str) -> Direction {
    if RTL_LOCALES.contains(&locale) {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

/// A part returned by [`rich_template_parts`] or [`localized_list_parts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichPart<V> {
    Text(String),
    Value(V),
}

static RICH_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([^}]+?)\s*\}\}").unwrap());

/// Splits a template around `{{key}}` slots, interleaving literal text segments with
/// rich parameter values (empty string text when a key is absent).
pub fn rich_template_parts<V: Clone>(
    template: &str,
    params: &BTreeMap<String, V>,
) -> Vec<RichPart<V>> {
    let mut parts = Vec::new();
    let mut last_end = 0usize;

    for caps in RICH_TOKEN_RE.captures_iter(template) {
        let Some(full) = caps.get(0) else {
            continue;
        };
        if full.start() > last_end {
            parts.push(RichPart::Text(template[last_end..full.start()].to_owned()));
        }
        let key = caps.get(1).map_or("", |m| m.as_str()).trim();
        match params.get(key) {
            Some(value) => parts.push(RichPart::Value(value.clone())),
            None => parts.push(RichPart::Text(String::new())),
        }
        last_end = full.end();
    }

    if last_end < template.len() {
        parts.push(RichPart::Text(template[last_end..].to_owned()));
    }

    parts
}

/// Formats a list of rich items using locale conjunction separators while keeping
/// each element intact as [`RichPart::Value`].
pub fn localized_list_parts<V: Clone>(locale: &str, items: &[V]) -> Vec<RichPart<V>> {
    let count = items.len();
    let mut parts = Vec::with_capacity(count.saturating_mul(2));
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            let sep = localized_list_separator(locale, index, count);
            if !sep.is_empty() {
                parts.push(RichPart::Text(sep.to_owned()));
            }
        }
        parts.push(RichPart::Value(item.clone()));
    }
    parts
}

pub fn locale_cookie(locale: Locale) -> String {
    let encoded = percent_encode_component(locale);
    format!("oc_locale={encoded}; Path=/; Max-Age=31536000; SameSite=Lax")
}

fn percent_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub const LOCALES: &[Locale] = &DESKTOP_NATIVE_LOCALES;

pub const STORED_LOCALE_KEY: &str = "opencode.global.dat:language";

pub fn normalize_locale(value: &str) -> Locale {
    DESKTOP_NATIVE_LOCALES
        .iter()
        .copied()
        .find(|&candidate| candidate == value)
        .unwrap_or("en")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageStoreState {
    pub locale: String,
}

impl Default for LanguageStoreState {
    fn default() -> Self {
        Self {
            locale: "en".to_owned(),
        }
    }
}

/// Decodes a stored `{ locale: string }` payload, normalizing unknown locales to `"en"`.
pub fn decode_stored_locale(raw: &Value) -> Option<Locale> {
    let locale = raw.as_object()?.get("locale")?.as_str()?;
    Some(normalize_locale(locale))
}

/// Decodes persisted language state against `initial`, matching `languageSchema` in `language.tsx`.
pub fn language_schema(raw: &Value, initial: Locale) -> LanguageStoreState {
    let init = LanguageStoreState {
        locale: normalize_locale(initial).to_owned(),
    };
    with_initial(raw, init, |merged| {
        let locale = fallback(
            merged.as_object().and_then(|obj| obj.get("locale")),
            |v| v.as_str().map(|s| normalize_locale(s).to_owned()),
            || normalize_locale(initial).to_owned(),
        );
        Some(LanguageStoreState { locale })
    })
}

/// Reads and decodes the persisted locale from `opencode.global.dat:language`.
pub fn read_stored_locale(storage: &dyn KvStorage) -> Option<Locale> {
    let raw = storage.get_item(STORED_LOCALE_KEY).ok().flatten()?;
    if raw.is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(&raw).ok()?;
    decode_stored_locale(&parsed)
}

pub fn detect_locale(navigator_languages: &[&str]) -> Locale {
    if navigator_languages.is_empty() {
        return "en";
    }
    detect_desktop_native_locale(navigator_languages)
}

const APP_ENGLISH_ENTRIES: &[(&str, &str)] = &[
    ("common.requestFailed", "Request failed"),
    (
        "mcp.auth.interactiveForm",
        "MCP server {{name}} requires an interactive authentication form",
    ),
];

static BASE_ENGLISH_DICT: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut map = HashMap::with_capacity(
        EN_ENTRIES.len() + DESKTOP_NATIVE_ENGLISH.len() + APP_ENGLISH_ENTRIES.len(),
    );
    for &(k, v) in EN_ENTRIES {
        map.insert(k, v);
    }
    for &(k, v) in &DESKTOP_NATIVE_ENGLISH {
        map.insert(k, v);
    }
    for &(k, v) in APP_ENGLISH_ENTRIES {
        map.insert(k, v);
    }
    map
});

pub fn base_dictionary() -> &'static HashMap<&'static str, &'static str> {
    &BASE_ENGLISH_DICT
}

/// English-only dictionary loader (Rule 8): always resolves with the English catalog.
pub async fn load_locale_dict(_locale: Locale) {}

/// Resolves the initial locale from stored state or navigator preferences.
pub async fn load_initial_locale(
    stored: Option<Locale>,
    navigator_languages: &[&str],
) -> Locale {
    let warm = stored.unwrap_or_else(|| detect_locale(navigator_languages));
    if warm != "en" {
        load_locale_dict(warm).await;
    }
    warm
}

pub type NativeTranslationsCallback = Arc<dyn Fn(DesktopNativeBundle) + Send + Sync>;

#[derive(Clone, Default)]
pub struct LanguageProviderProps {
    pub locale: Option<Locale>,
    pub navigator_languages: Vec<String>,
    pub storage: Option<Arc<dyn KvStorage>>,
    pub on_native_translations: Option<NativeTranslationsCallback>,
}

struct LanguageStateInner {
    locale: Locale,
    direction_override: Option<Direction>,
    ready: bool,
    extra_entries: HashMap<String, String>,
    storage: Option<Arc<dyn KvStorage>>,
    on_native_translations: Option<NativeTranslationsCallback>,
}

impl LanguageStateInner {
    fn intl(&self) -> &'static str {
        desktop_native_locale_tag(self.locale).unwrap_or("en")
    }

    fn direction(&self) -> Direction {
        self.direction_override
            .unwrap_or_else(|| locale_direction(self.locale))
    }

    fn layout_locale(&self) -> &'static str {
        match self.direction_override {
            None => self.intl(),
            Some(Direction::Rtl) => "ar",
            Some(Direction::Ltr) => "en",
        }
    }

    fn lookup(&self, key: &str) -> Option<&str> {
        self.extra_entries
            .get(key)
            .map(String::as_str)
            .or_else(|| BASE_ENGLISH_DICT.get(key).copied())
    }

    fn build_native_bundle(&self) -> DesktopNativeBundle {
        create_desktop_native_bundle(self.locale, |key| {
            self.lookup(key)
                .map(str::to_owned)
                .or_else(|| {
                    DESKTOP_NATIVE_ENGLISH
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map(|(_, v)| (*v).to_owned())
                })
                .unwrap_or_else(|| key.to_owned())
        })
    }

    fn persist_locale(&self) {
        let Some(ref storage) = self.storage else {
            return;
        };
        let payload = serde_json::json!({ "locale": self.locale }).to_string();
        let _ = storage.set_item(STORED_LOCALE_KEY, &payload);
    }
}

/// Headless reactive language state controller mirroring `LanguageProvider` / `useLanguage`.
#[derive(Clone)]
pub struct LanguageContext {
    inner: Arc<Mutex<LanguageStateInner>>,
}

impl Default for LanguageContext {
    fn default() -> Self {
        Self::new(LanguageProviderProps::default())
    }
}

impl LanguageContext {
    pub fn new(props: LanguageProviderProps) -> Self {
        let stored = props
            .storage
            .as_deref()
            .and_then(read_stored_locale);
        let nav_refs: Vec<&str> = props
            .navigator_languages
            .iter()
            .map(String::as_str)
            .collect();
        let initial = props
            .locale
            .map(normalize_locale)
            .or(stored)
            .unwrap_or_else(|| detect_locale(&nav_refs));

        let inner = LanguageStateInner {
            locale: initial,
            direction_override: None,
            ready: true,
            extra_entries: HashMap::new(),
            storage: props.storage,
            on_native_translations: props.on_native_translations,
        };
        let pending_emit = inner
            .on_native_translations
            .clone()
            .map(|cb| (cb, inner.build_native_bundle()));

        let ctx = Self {
            inner: Arc::new(Mutex::new(inner)),
        };
        if let Some((cb, bundle)) = pending_emit {
            cb(bundle);
        }
        ctx
    }

    pub fn persist_target() -> PersistTarget {
        Persist::global("language")
    }

    pub fn ready(&self) -> bool {
        self.inner.lock().unwrap().ready
    }

    pub fn locale(&self) -> Locale {
        self.inner.lock().unwrap().locale
    }

    pub fn intl(&self) -> &'static str {
        self.inner.lock().unwrap().intl()
    }

    pub fn direction(&self) -> Direction {
        self.inner.lock().unwrap().direction()
    }

    pub fn layout_locale(&self) -> &'static str {
        self.inner.lock().unwrap().layout_locale()
    }

    pub fn locales(&self) -> &'static [Locale] {
        LOCALES
    }

    pub fn label(&self, value: Locale) -> &'static str {
        DESKTOP_NATIVE_LABELS
            .iter()
            .find(|(k, _)| *k == value)
            .map(|(_, label)| *label)
            .unwrap_or(value)
    }

    pub fn insert_messages<I, K, V>(&self, entries: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let mut guard = self.inner.lock().unwrap();
        for (k, v) in entries {
            guard.extra_entries.insert(k.into(), v.into());
        }
    }

    pub fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        let guard = self.inner.lock().unwrap();
        let template = guard.lookup(key).unwrap_or(key);
        resolve_template(template, params)
    }

    pub fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> String {
        let guard = self.inner.lock().unwrap();
        let candidate = plural_key(key, category);
        let fallback_key = format!("{key}.other");
        let template = guard
            .lookup(&candidate)
            .or_else(|| guard.lookup(&fallback_key))
            .unwrap_or(&fallback_key);
        resolve_template(template, params)
    }

    pub fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        let intl = self.intl();
        let category = plural_category(intl, count);
        let mut merged = params.cloned().unwrap_or_default();
        merged.insert("count".to_owned(), UiI18nParamValue::Number(count as f64));
        self.plural_form(key, category, Some(&merged))
    }

    pub fn t_dynamic(&self, key: &str, source: &str, params: Option<&UiI18nParams>) -> String {
        let is_en = self
            .intl()
            .to_ascii_lowercase()
            .split('-')
            .next()
            .is_some_and(|lang| lang == "en");
        if is_en {
            resolve_template(source, params)
        } else {
            self.t(key, params)
        }
    }

    pub fn rich<V: Clone>(&self, key: &str, params: &BTreeMap<String, V>) -> Vec<RichPart<V>> {
        let template = {
            let guard = self.inner.lock().unwrap();
            guard.lookup(key).unwrap_or(key).to_owned()
        };
        rich_template_parts(&template, params)
    }

    pub fn list<V: Clone>(&self, items: &[V]) -> Vec<RichPart<V>> {
        localized_list_parts(self.intl(), items)
    }

    pub fn set_locale(&self, next: &str) {
        let normalized = normalize_locale(next);
        let pending_emit = {
            let mut guard = self.inner.lock().unwrap();
            guard.locale = normalized;
            guard.persist_locale();
            guard
                .on_native_translations
                .clone()
                .map(|cb| (cb, guard.build_native_bundle()))
        };
        if let Some((cb, bundle)) = pending_emit {
            cb(bundle);
        }
    }

    pub fn set_direction(&self, next: Direction) {
        let mut guard = self.inner.lock().unwrap();
        guard.direction_override = if next == locale_direction(guard.locale) {
            None
        } else {
            Some(next)
        };
    }

    pub fn cookie(&self) -> String {
        locale_cookie(self.locale())
    }

    pub fn native_bundle(&self) -> DesktopNativeBundle {
        self.inner.lock().unwrap().build_native_bundle()
    }
}

pub type LanguageProvider = LanguageContext;

pub fn use_language(provider: &LanguageProvider) -> LanguageContext {
    provider.clone()
}

/// Bridge adapting [`LanguageContext`] to [`UiI18nSource`] (`UiI18nBridge` in `language.tsx`).
#[derive(Clone)]
pub struct UiI18nBridge {
    language: LanguageContext,
}

impl UiI18nBridge {
    pub fn new(language: LanguageContext) -> Self {
        Self { language }
    }

    pub fn into_ui_i18n(self) -> UiI18n<Self> {
        create_ui_i18n(self)
    }
}

impl UiI18nSource for UiI18nBridge {
    fn locale(&self) -> &str {
        self.language.intl()
    }

    fn layout_locale(&self) -> &str {
        self.language.layout_locale()
    }

    fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        self.language.t(key, params)
    }

    fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        self.language.plural(key, count, params)
    }

    fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> Option<String> {
        Some(self.language.plural_form(key, category, params))
    }
}

pub fn locale_tags() -> &'static [(&'static str, &'static str)] {
    &DESKTOP_NATIVE_LOCALE_TAGS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use serde_json::json;

    #[test]
    fn lets_the_translated_phrase_position_a_rich_slot() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct Slot {
            r#type: &'static str,
        }

        let names = Slot { r#type: "names" };
        let mut params = BTreeMap::new();
        params.insert("names".to_owned(), names.clone());

        assert_eq!(
            rich_template_parts("Written by {{names}}", &params),
            vec![
                RichPart::Text("Written by ".to_owned()),
                RichPart::Value(names.clone()),
            ]
        );
        assert_eq!(
            rich_template_parts("{{names}} tarafından yazıldı", &params),
            vec![
                RichPart::Value(names),
                RichPart::Text(" tarafından yazıldı".to_owned()),
            ]
        );
    }

    #[test]
    fn keeps_list_elements_intact_while_localizing_punctuation() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct Item {
            id: usize,
        }

        let items = vec![Item { id: 1 }, Item { id: 2 }, Item { id: 3 }];
        let extracted: Vec<Item> = localized_list_parts("en", &items)
            .into_iter()
            .filter_map(|part| match part {
                RichPart::Value(v) => Some(v),
                RichPart::Text(_) => None,
            })
            .collect();
        assert_eq!(extracted, items);
    }

    #[test]
    fn normalizes_and_persists_locale_with_rtl_override_and_bridge() {
        assert_eq!(normalize_locale("fr"), "fr");
        assert_eq!(normalize_locale("invalid"), "en");
        assert_eq!(locale_direction("ar"), Direction::Rtl);
        assert_eq!(locale_direction("en"), Direction::Ltr);

        assert_eq!(
            language_schema(&json!({ "locale": "de" }), "en"),
            LanguageStoreState {
                locale: "de".to_owned()
            }
        );
        assert_eq!(
            language_schema(&json!({ "locale": "unknown" }), "fr"),
            LanguageStoreState {
                locale: "en".to_owned()
            }
        );
        assert_eq!(
            language_schema(&json!({ "locale": 123 }), "fr"),
            LanguageStoreState {
                locale: "fr".to_owned()
            }
        );

        let storage = Arc::new(MemoryKvStorage::new());
        storage.set_raw(STORED_LOCALE_KEY, r#"{"locale":"he"}"#);
        let bundles = Arc::new(Mutex::new(Vec::<DesktopNativeBundle>::new()));
        let bundles_cb = Arc::clone(&bundles);

        let lang = LanguageProvider::new(LanguageProviderProps {
            locale: None,
            navigator_languages: vec!["en-US".to_owned()],
            storage: Some(storage.clone()),
            on_native_translations: Some(Arc::new(move |bundle| {
                bundles_cb.lock().unwrap().push(bundle);
            })),
        });

        assert_eq!(lang.locale(), "he");
        assert_eq!(lang.intl(), "he-IL");
        assert_eq!(lang.direction(), Direction::Rtl);
        assert_eq!(lang.layout_locale(), "he-IL");

        lang.set_direction(Direction::Ltr);
        assert_eq!(lang.direction(), Direction::Ltr);
        assert_eq!(lang.layout_locale(), "en");

        lang.set_direction(Direction::Rtl);
        assert_eq!(lang.direction(), Direction::Rtl);
        assert_eq!(lang.layout_locale(), "he-IL");

        lang.set_locale("en");
        assert_eq!(lang.locale(), "en");
        assert_eq!(read_stored_locale(storage.as_ref()), Some("en"));
        assert_eq!(bundles.lock().unwrap().len(), 2);

        let ui = UiI18nBridge::new(lang.clone()).into_ui_i18n();
        assert_eq!(ui.locale(), "en");
        assert_eq!(ui.t("common.requestFailed", None), "Request failed");
        assert_eq!(ui.plural("ui.common.fileCount", 1, None), "1 file");
        assert_eq!(ui.plural("ui.common.fileCount", 3, None), "3 files");
    }
}
