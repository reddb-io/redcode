//! 1:1 port of `packages/app/src/runtime/react/language.ts`.
//!
//! Snapshot adapter exposing [`LanguageContext`] fields and translation helpers
//! to React/headless consumers (`sharedLanguage`, `SharedLanguage`).

use crate::runtime::i18n::language::{LanguageContext, Locale, RichPart};
use crate::ui::context::i18n::UiI18nParams;
use std::collections::BTreeMap;

/// Snapshot of language state and helpers produced by [`shared_language`].
#[derive(Clone)]
pub struct SharedLanguage {
    pub locale: Locale,
    pub intl: &'static str,
    /// Tracks the asynchronously loaded dictionary in the host as well as the selected locale.
    pub close: String,
    language: LanguageContext,
}

impl SharedLanguage {
    pub fn t(&self, key: &str, params: Option<&UiI18nParams>) -> String {
        self.language.t(key, params)
    }

    pub fn rich<V: Clone>(&self, key: &str, params: &BTreeMap<String, V>) -> Vec<RichPart<V>> {
        self.language.rich(key, params)
    }

    pub fn t_dynamic(&self, key: &str, source: &str, params: Option<&UiI18nParams>) -> String {
        self.language.t_dynamic(key, source, params)
    }

    pub fn plural(&self, key: &str, count: u64, params: Option<&UiI18nParams>) -> String {
        self.language.plural(key, count, params)
    }

    /// Formats `items` using the language's localized list separators and joins all parts into one string.
    pub fn list<S: AsRef<str>>(&self, items: &[S]) -> String {
        let refs: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
        let mut out = String::new();
        for part in self.language.list(&refs) {
            match part {
                RichPart::Text(text) => out.push_str(&text),
                RichPart::Value(item) => out.push_str(item),
            }
        }
        out
    }
}

/// Captures a [`SharedLanguage`] snapshot from a [`LanguageContext`].
pub fn shared_language(language: &LanguageContext) -> SharedLanguage {
    SharedLanguage {
        locale: language.locale(),
        intl: language.intl(),
        close: language.t("common.close", None),
        language: language.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageProviderProps;

    #[test]
    fn shared_language_captures_locale_intl_close_and_delegates_helpers() {
        let lang = LanguageContext::new(LanguageProviderProps {
            locale: Some("en"),
            ..LanguageProviderProps::default()
        });
        lang.insert_messages([
            ("common.close", "Close"),
            ("greeting.by", "Written by {{author}}"),
        ]);

        let shared = shared_language(&lang);
        assert_eq!(shared.locale, "en");
        assert_eq!(shared.intl, "en");
        assert_eq!(shared.close, "Close");
        assert_eq!(shared.t("common.requestFailed", None), "Request failed");
        assert_eq!(shared.t_dynamic("missing.key", "Fallback {{x}}", None), "Fallback {{x}}");
        assert_eq!(shared.plural("ui.common.fileCount", 1, None), "1 file");
        assert_eq!(shared.plural("ui.common.fileCount", 4, None), "4 files");
        assert_eq!(shared.list(&["Alice", "Bob", "Carol"]), "Alice, Bob, and Carol");

        let mut rich_params = BTreeMap::new();
        rich_params.insert("author".to_owned(), 7usize);
        assert_eq!(
            shared.rich("greeting.by", &rich_params),
            vec![
                RichPart::Text("Written by ".to_owned()),
                RichPart::Value(7usize),
            ]
        );
    }

    #[test]
    fn shared_language_falls_back_to_key_when_common_close_is_not_registered() {
        let lang = LanguageContext::default();
        let shared = shared_language(&lang);
        assert_eq!(shared.close, "common.close");
        assert_eq!(shared.list::<&str>(&[]), "");
        assert_eq!(shared.list(&["only"]), "only");
    }
}
