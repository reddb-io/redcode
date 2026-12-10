//! Types-first declarations from `packages/ui/src/context/i18n.tsx`.

use std::collections::BTreeMap;

pub type UiI18nPluralKey = &'static str;

pub trait UiI18n {
    fn t(&self, key: &str, params: &BTreeMap<&str, String>) -> String;
    fn locale(&self) -> &str;
}
