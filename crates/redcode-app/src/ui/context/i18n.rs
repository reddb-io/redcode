//! 1:1 port of `packages/ui/src/context/i18n.tsx`.

use crate::ui::i18n::en::{self, Key, LocaleKey, PluralCategory, PluralKey, PluralLookupKey};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub type UiI18nKey = Key;
pub type UiI18nPluralKey = PluralKey;
pub type UiPluralCategory = PluralCategory;
pub type UiI18nPluralLookupKey = PluralLookupKey;
pub type UiI18nLocaleKey = LocaleKey;
pub type UiI18nOrdinaryKey = Key;

#[derive(Clone, Debug, PartialEq)]
pub enum UiI18nParamValue {
    String(String),
    Number(f64),
    Bool(bool),
}

impl UiI18nParamValue {
    pub fn as_display_string(&self) -> String {
        match self {
            Self::String(s) => s.clone(),
            Self::Number(n) => {
                if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                    (*n as i64).to_string()
                } else {
                    n.to_string()
                }
            }
            Self::Bool(b) => b.to_string(),
        }
    }
}

impl From<&str> for UiI18nParamValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for UiI18nParamValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<usize> for UiI18nParamValue {
    fn from(value: usize) -> Self {
        Self::Number(value as f64)
    }
}

impl From<i64> for UiI18nParamValue {
    fn from(value: i64) -> Self {
        Self::Number(value as f64)
    }
}

impl From<f64> for UiI18nParamValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for UiI18nParamValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

pub type UiI18nParams = BTreeMap<String, UiI18nParamValue>;

pub trait UiTranslate {
    fn translate(&self, key: &str, params: Option<&UiI18nParams>) -> String;
}

pub trait UiI18nSource {
    fn locale(&self) -> &str;

    fn layout_locale(&self) -> &str {
        self.locale()
    }

    fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String;

    fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String;

    fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> Option<String> {
        let _ = (key, category, params);
        None
    }
}

fn base_language(locale: &str) -> String {
    locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn plural_category(locale: &str, count: u64) -> UiPluralCategory {
    match base_language(locale).as_str() {
        "fr" => {
            if count == 0 || count == 1 {
                UiPluralCategory::One
            } else if count >= 1_000_000 && count.is_multiple_of(1_000_000) {
                UiPluralCategory::Many
            } else {
                UiPluralCategory::Other
            }
        }
        "ru" => {
            let mod10 = count % 10;
            let mod100 = count % 100;
            if mod10 == 1 && mod100 != 11 {
                UiPluralCategory::One
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                UiPluralCategory::Few
            } else {
                UiPluralCategory::Many
            }
        }
        "ar" => {
            let mod100 = count % 100;
            if count == 0 {
                UiPluralCategory::Zero
            } else if count == 1 {
                UiPluralCategory::One
            } else if count == 2 {
                UiPluralCategory::Two
            } else if (3..=10).contains(&mod100) {
                UiPluralCategory::Few
            } else if (11..=99).contains(&mod100) {
                UiPluralCategory::Many
            } else {
                UiPluralCategory::Other
            }
        }
        "ja" | "zh" | "ko" | "vi" | "th" => UiPluralCategory::Other,
        _ => {
            if count == 1 {
                UiPluralCategory::One
            } else {
                UiPluralCategory::Other
            }
        }
    }
}

pub fn plural_category_name(category: UiPluralCategory) -> &'static str {
    match category {
        UiPluralCategory::Zero => "zero",
        UiPluralCategory::One => "one",
        UiPluralCategory::Two => "two",
        UiPluralCategory::Few => "few",
        UiPluralCategory::Many => "many",
        UiPluralCategory::Other => "other",
    }
}

pub fn plural_key(key: &str, category: UiPluralCategory) -> UiI18nPluralLookupKey {
    format!("{key}.{}", plural_category_name(category))
}

pub fn localized_list_separator(locale: &str, index: usize, count: usize) -> &'static str {
    if index == 0 || index >= count {
        return "";
    }
    let lang = base_language(locale);
    if count == 2 {
        return match lang.as_str() {
            "de" => " und ",
            "fr" => " et ",
            "es" => " y ",
            "pt" => " e ",
            _ => " and ",
        };
    }
    if index == count - 1 {
        return match lang.as_str() {
            "de" => " und ",
            "fr" => " et ",
            "es" => " y ",
            "pt" => " e ",
            _ => ", and ",
        };
    }
    ", "
}

static TEMPLATE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([^}]+?)\s*\}\}").unwrap());

pub fn resolve_template(text: &str, params: Option<&UiI18nParams>) -> String {
    let Some(params) = params else {
        return text.to_owned();
    };
    TEMPLATE_RE
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let key = caps.get(1).map_or("", |m| m.as_str());
            params
                .get(key)
                .map(UiI18nParamValue::as_display_string)
                .unwrap_or_default()
        })
        .into_owned()
}

pub struct UiI18n<S: UiI18nSource = FallbackI18nSource> {
    source: S,
}

impl<S: UiI18nSource> UiI18n<S> {
    pub fn locale(&self) -> &str {
        self.source.locale()
    }

    pub fn layout_locale(&self) -> &str {
        self.source.layout_locale()
    }

    pub fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        self.source.t(key, params)
    }

    pub fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        self.source.plural(key, count, params)
    }

    pub fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> Option<String> {
        self.source.plural_form(key, category, params)
    }

    /// Preserve runtime-generated English copy while using the keyed dictionary for every other locale.
    pub fn t_dynamic(&self, key: &str, value: &str, params: Option<&UiI18nParams>) -> String {
        if base_language(self.source.locale()) == "en" {
            resolve_template(value, params)
        } else {
            self.source.t(key, params)
        }
    }

    /// English tool labels intentionally use comma-only lists; other locales use conjunction formatting.
    pub fn list(&self, items: &[&str]) -> String {
        if base_language(self.source.locale()) == "en" {
            return items.join(", ");
        }
        let mut out = String::new();
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                out.push_str(localized_list_separator(
                    self.source.locale(),
                    index,
                    items.len(),
                ));
            }
            out.push_str(item);
        }
        out
    }

    pub fn list_separator(&self, index: usize, count: usize) -> &'static str {
        if base_language(self.source.locale()) == "en" {
            if index > 0 && index < count { "," } else { "" }
        } else {
            localized_list_separator(self.source.locale(), index, count)
        }
    }
}

impl<S: UiI18nSource> UiI18nSource for UiI18n<S> {
    fn locale(&self) -> &str {
        self.source.locale()
    }

    fn layout_locale(&self) -> &str {
        self.source.layout_locale()
    }

    fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        self.source.t(key, params)
    }

    fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        self.source.plural(key, count, params)
    }

    fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> Option<String> {
        self.source.plural_form(key, category, params)
    }
}

pub fn create_ui_i18n<S: UiI18nSource>(source: S) -> UiI18n<S> {
    UiI18n { source }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FallbackI18nSource;

impl UiI18nSource for FallbackI18nSource {
    fn locale(&self) -> &str {
        "en"
    }

    fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        let value = en::lookup(key).unwrap_or(key);
        resolve_template(value, params)
    }

    fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        let category = plural_category(self.locale(), count);
        let mut merged = params.cloned().unwrap_or_default();
        merged.insert("count".to_owned(), UiI18nParamValue::Number(count as f64));
        self.plural_form(key, category, Some(&merged))
            .unwrap_or_else(|| format!("{key}.other"))
    }

    fn plural_form(
        &self,
        key: &str,
        category: UiPluralCategory,
        params: Option<&UiI18nParams>,
    ) -> Option<String> {
        let lookup_key = plural_key(key, category);
        let fallback_key = format!("{key}.other");
        let value = en::lookup(&lookup_key)
            .or_else(|| en::lookup(&fallback_key))
            .unwrap_or(&fallback_key);
        Some(resolve_template(value, params))
    }
}

pub struct I18nProvider<S: UiI18nSource = FallbackI18nSource> {
    value: UiI18n<S>,
}

impl<S: UiI18nSource> I18nProvider<S> {
    pub fn new(source: S) -> Self {
        Self {
            value: create_ui_i18n(source),
        }
    }

    pub fn value(&self) -> &UiI18n<S> {
        &self.value
    }
}

pub fn use_i18n() -> UiI18n<FallbackI18nSource> {
    create_ui_i18n(FallbackI18nSource)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestSource {
        locale: &'static str,
        translated: &'static str,
    }

    impl UiI18nSource for TestSource {
        fn locale(&self) -> &str {
            self.locale
        }

        fn t(&self, _key: &str, _params: Option<&UiI18nParams>) -> String {
            self.translated.to_owned()
        }

        fn plural(&self, _key: &str, _count: u64, _params: Option<&UiI18nParams>) -> String {
            String::new()
        }
    }

    fn make_i18n(locale: &'static str, translated: &'static str) -> UiI18n<TestSource> {
        create_ui_i18n(TestSource { locale, translated })
    }

    #[test]
    fn plural_category_selects_cldr_categories() {
        let cases = [
            ("en", 0, UiPluralCategory::Other),
            ("en", 1, UiPluralCategory::One),
            ("fr", 0, UiPluralCategory::One),
            ("fr", 1_000_000, UiPluralCategory::Many),
            ("ru", 1, UiPluralCategory::One),
            ("ru", 2, UiPluralCategory::Few),
            ("ru", 5, UiPluralCategory::Many),
            ("ru", 21, UiPluralCategory::One),
            ("ar", 0, UiPluralCategory::Zero),
            ("ar", 1, UiPluralCategory::One),
            ("ar", 2, UiPluralCategory::Two),
            ("ar", 3, UiPluralCategory::Few),
            ("ar", 11, UiPluralCategory::Many),
            ("ar", 100, UiPluralCategory::Other),
            ("ja", 1, UiPluralCategory::Other),
        ];
        for (locale, count, expected) in cases {
            assert_eq!(
                plural_category(locale, count),
                expected,
                "locale={locale}, count={count}"
            );
        }
    }

    #[test]
    fn dynamic_source_copy_keeps_runtime_copy_for_english_and_dictionary_for_other() {
        let mut params = UiI18nParams::new();
        params.insert("name".to_owned(), "copy".into());

        assert_eq!(
            make_i18n("en-US", "Dictionary copy").t_dynamic(
                "dialog.usageExceeded.freeTier.title",
                "Runtime {{name}}",
                Some(&params)
            ),
            "Runtime copy"
        );
        assert_eq!(
            make_i18n("fr", "Texte traduit").t_dynamic(
                "dialog.usageExceeded.freeTier.title",
                "Runtime copy",
                None
            ),
            "Texte traduit"
        );
    }

    #[test]
    fn localized_list_separator_and_list_formatting() {
        assert_eq!(localized_list_separator("en", 1, 3), ", ");
        assert_eq!(localized_list_separator("en", 2, 3), ", and ");
        assert_eq!(localized_list_separator("de", 1, 2), " und ");

        assert_eq!(
            make_i18n("en", "").list(&["Read", "Search", "List"]),
            "Read, Search, List"
        );
        assert_eq!(
            make_i18n("en-US", "").list(&["Read", "Search"]),
            "Read, Search"
        );
        assert_eq!(make_i18n("en", "").list_separator(2, 3), ",");
        assert_eq!(
            make_i18n("de", "").list(&["Lesen", "Suchen"]),
            "Lesen und Suchen"
        );
    }
}
