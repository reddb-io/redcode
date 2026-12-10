//! 1:1 port of `packages/app/src/runtime/i18n/desktop-native.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const DESKTOP_NATIVE_LOCALES: [&str; 63] = [
    "en", "zh", "zht", "ko", "de", "es", "fr", "da", "ja", "pl", "ru", "uk", "bs", "ar", "he",
    "no", "br", "th", "tr", "hi", "nl", "id", "vi", "it", "ur", "pa", "az", "fi", "sv", "am",
    "bg", "bn", "ca", "cs", "dv", "dz", "el", "et", "fa", "fo", "hr", "hu", "hy", "is", "ka",
    "km", "lo", "lt", "lv", "mk", "mn", "ms", "my", "ne", "ro", "si", "sk", "sl", "sq", "sr",
    "tg", "tk", "uz",
];

pub const DESKTOP_NATIVE_LABELS: [(&str, &str); 63] = [
    ("en", "English"),
    ("zh", "简体中文"),
    ("zht", "繁體中文"),
    ("ko", "한국어"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("da", "Dansk"),
    ("ja", "日本語"),
    ("pl", "Polski"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("bs", "Bosanski"),
    ("ar", "العربية"),
    ("he", "עברית"),
    ("no", "Norsk"),
    ("br", "Português (Brasil)"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("hi", "हिन्दी"),
    ("nl", "Nederlands"),
    ("id", "Bahasa Indonesia"),
    ("vi", "Tiếng Việt"),
    ("it", "Italiano"),
    ("ur", "اردو"),
    ("pa", "پنجابی"),
    ("az", "Azərbaycanca"),
    ("fi", "Suomi"),
    ("sv", "Svenska"),
    ("am", "አማርኛ"),
    ("bg", "Български"),
    ("bn", "বাংলা"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("dv", "ދިވެހި"),
    ("dz", "རྫོང་ཁ"),
    ("el", "Ελληνικά"),
    ("et", "Eesti"),
    ("fa", "فارسی"),
    ("fo", "Føroyskt"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("hy", "Հայերեն"),
    ("is", "Íslenska"),
    ("ka", "ქართული"),
    ("km", "ខ្មែរ"),
    ("lo", "ລາວ"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("mk", "Македонски"),
    ("mn", "Монгол"),
    ("ms", "Bahasa Melayu"),
    ("my", "မြန်မာ"),
    ("ne", "नेपाली"),
    ("ro", "Română"),
    ("si", "සිංහල"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sq", "Shqip"),
    ("sr", "Српски"),
    ("tg", "Тоҷикӣ"),
    ("tk", "Türkmençe"),
    ("uz", "Oʻzbekcha"),
];

pub const DESKTOP_NATIVE_LOCALE_TAGS: [(&str, &str); 63] = [
    ("en", "en"),
    ("zh", "zh-Hans"),
    ("zht", "zh-Hant"),
    ("ko", "ko"),
    ("de", "de"),
    ("es", "es"),
    ("fr", "fr"),
    ("da", "da"),
    ("ja", "ja"),
    ("pl", "pl"),
    ("ru", "ru"),
    ("uk", "uk"),
    ("bs", "bs"),
    ("ar", "ar"),
    ("he", "he-IL"),
    ("no", "nb-NO"),
    ("br", "pt-BR"),
    ("th", "th"),
    ("tr", "tr"),
    ("hi", "hi-IN"),
    ("nl", "nl-NL"),
    ("id", "id-ID"),
    ("vi", "vi-VN"),
    ("it", "it-IT"),
    ("ur", "ur-PK"),
    ("pa", "pa-Arab-PK"),
    ("az", "az-Latn-AZ"),
    ("fi", "fi-FI"),
    ("sv", "sv-SE"),
    ("am", "am-ET"),
    ("bg", "bg-BG"),
    ("bn", "bn-BD"),
    ("ca", "ca-AD"),
    ("cs", "cs-CZ"),
    ("dv", "dv-MV"),
    ("dz", "dz-BT"),
    ("el", "el-GR"),
    ("et", "et-EE"),
    ("fa", "fa-IR"),
    ("fo", "fo-FO"),
    ("hr", "hr-HR"),
    ("hu", "hu-HU"),
    ("hy", "hy-AM"),
    ("is", "is-IS"),
    ("ka", "ka-GE"),
    ("km", "km-KH"),
    ("lo", "lo-LA"),
    ("lt", "lt-LT"),
    ("lv", "lv-LV"),
    ("mk", "mk-MK"),
    ("mn", "mn-MN"),
    ("ms", "ms-MY"),
    ("my", "my-MM"),
    ("ne", "ne-NP"),
    ("ro", "ro-RO"),
    ("si", "si-LK"),
    ("sk", "sk-SK"),
    ("sl", "sl-SI"),
    ("sq", "sq-AL"),
    ("sr", "sr-Cyrl-RS"),
    ("tg", "tg-Cyrl-TJ"),
    ("tk", "tk-Latn-TM"),
    ("uz", "uz-Latn-UZ"),
];

pub const DESKTOP_NATIVE_ENGLISH: [(&str, &str); 77] = [
    ("desktop.menu.app", "Redcode"),
    ("desktop.menu.file", "File"),
    ("desktop.menu.edit", "Edit"),
    ("desktop.menu.view", "View"),
    ("desktop.menu.go", "Go"),
    ("desktop.menu.window", "Window"),
    ("desktop.menu.help", "Help"),
    ("desktop.menu.installCli", "Install CLI…"),
    ("desktop.menu.settings", "Settings"),
    ("desktop.menu.reloadWebview", "Reload Webview"),
    ("desktop.menu.restart", "Restart"),
    ("desktop.menu.exportLogs", "Export Logs…"),
    ("desktop.menu.newSession", "New Session"),
    ("desktop.menu.openProject", "Open Project…"),
    ("desktop.menu.newWindow", "New Window"),
    ("desktop.menu.closeWindow", "Close Window"),
    ("desktop.menu.undo", "Undo"),
    ("desktop.menu.redo", "Redo"),
    ("desktop.menu.cut", "Cut"),
    ("desktop.menu.copy", "Copy"),
    ("desktop.menu.paste", "Paste"),
    ("desktop.menu.delete", "Delete"),
    ("desktop.menu.selectAll", "Select All"),
    ("desktop.menu.toggleSidebar", "Toggle Sidebar"),
    ("desktop.menu.toggleTerminal", "Toggle Terminal"),
    ("desktop.menu.toggleFileTree", "Toggle File Tree"),
    ("desktop.menu.reload", "Reload"),
    ("desktop.menu.toggleDeveloperTools", "Toggle Developer Tools"),
    ("desktop.menu.actualSize", "Actual Size"),
    ("desktop.menu.zoomIn", "Zoom In"),
    ("desktop.menu.zoomOut", "Zoom Out"),
    ("desktop.menu.toggleFullScreen", "Toggle Full Screen"),
    ("desktop.menu.back", "Back"),
    ("desktop.menu.forward", "Forward"),
    ("desktop.menu.previousSession", "Previous Session"),
    ("desktop.menu.nextSession", "Next Session"),
    ("desktop.menu.previousProject", "Previous Project"),
    ("desktop.menu.nextProject", "Next Project"),
    ("desktop.menu.minimize", "Minimize"),
    ("desktop.menu.maximize", "Maximize"),
    ("desktop.menu.documentation", "Redcode Documentation"),
    ("desktop.menu.supportForum", "Support Forum"),
    ("desktop.menu.shareFeedback", "Share Feedback"),
    ("desktop.menu.reportBug", "Report a Bug"),
    ("desktop.menu.ariaLabel", "Redcode menu"),
    ("desktop.cli.installed.title", "CLI Installed"),
    (
        "desktop.cli.installed.message",
        "CLI installed to {{path}}\n\nRestart your terminal to use the 'opencode' command.",
    ),
    ("desktop.cli.failed.title", "Installation Failed"),
    ("desktop.cli.failed.message", "Failed to install CLI: {{error}}"),
    ("desktop.recovery.action.relaunch", "Relaunch"),
    ("desktop.recovery.action.exportLogs", "Export Logs"),
    ("desktop.recovery.action.keepWaiting", "Keep Waiting"),
    ("desktop.recovery.action.quit", "Quit"),
    ("desktop.quit.title", "Quit Redcode"),
    (
        "desktop.quit.local",
        "The local Redcode server stays running when you quit the desktop app.",
    ),
    (
        "desktop.quit.external",
        "The server you connected to runs separately from this desktop app.",
    ),
    (
        "desktop.quit.ownedDetail",
        "You can keep sessions and automations running, or stop the local server this app started.",
    ),
    (
        "desktop.quit.sharedDetail",
        "Sessions, automations, and other clients can continue to use the server after this window closes.",
    ),
    ("desktop.quit.stop", "Quit and stop server"),
    ("desktop.quit.cancel", "Cancel"),
    (
        "desktop.quit.stopFailedTitle",
        "The local server could not be stopped",
    ),
    (
        "desktop.quit.stopFailedDetail",
        "Redcode Desktop is still open. Review the quit options to try again or leave the server running.",
    ),
    ("desktop.recovery.loadFailed", "Redcode failed to load"),
    (
        "desktop.recovery.terminated",
        "Redcode window terminated unexpectedly",
    ),
    ("desktop.recovery.unresponsive", "Redcode is not responding"),
    (
        "desktop.recovery.unresponsive.detail",
        "You can relaunch the app, open the logs, or keep waiting.",
    ),
    (
        "desktop.recovery.loadFailed.detail",
        "Window: {{window}}\nURL: {{url}}\nError: {{code}} {{description}}",
    ),
    (
        "desktop.recovery.terminated.detail",
        "Window: {{window}}\nReason: {{reason}}\nCode: {{code}}",
    ),
    ("desktop.recovery.unknown", "<unknown>"),
    ("desktop.dialog.chooseFolder", "Choose a folder"),
    ("desktop.dialog.chooseFile", "Choose a file"),
    ("desktop.dialog.saveFile", "Save file"),
    ("desktop.dialog.files", "Files"),
    ("desktop.server.local", "Local Server"),
    ("desktop.onboarding.defaultProject", "Default Project"),
    (
        "desktop.picker.error.notSelected",
        "File was not selected by the picker",
    ),
    (
        "desktop.picker.error.sizeLimit",
        "Selected attachments exceed the {{limit}} MB limit",
    ),
];

pub const DESKTOP_NATIVE_MAX_PAYLOAD_BYTES: usize = 64 * 1024;

pub type DesktopNativeLocale = &'static str;
pub type DesktopNativeKey = &'static str;
pub type DesktopNativeMessages = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopNativeBundle {
    pub locale: String,
    pub messages: DesktopNativeMessages,
}

pub fn desktop_native_keys() -> Vec<&'static str> {
    DESKTOP_NATIVE_ENGLISH.iter().map(|(k, _)| *k).collect()
}

pub fn desktop_native_locale_tag(locale: &str) -> Option<&'static str> {
    DESKTOP_NATIVE_LOCALE_TAGS
        .iter()
        .find(|(k, _)| *k == locale)
        .map(|(_, tag)| *tag)
}

pub fn desktop_native_plural_categories(locale: &str) -> &'static [&'static str] {
    match locale {
        "zh" | "zht" | "ko" | "ja" | "th" | "id" | "vi" | "km" | "lo" | "ms" | "my" | "dz" => {
            &["other"]
        }
        "ar" => &["zero", "one", "two", "few", "many", "other"],
        "pl" | "ru" | "uk" | "cs" | "sk" | "hr" | "bs" | "sr" | "lt" | "sl" => {
            &["one", "few", "many", "other"]
        }
        _ => &["one", "other"],
    }
}

fn parse_bcp47_lang_script(raw: &str) -> Option<(String, Option<String>)> {
    if raw.is_empty() || raw.contains('_') {
        return None;
    }
    let parts: Vec<&str> = raw.split('-').collect();
    let lang = parts.first()?.to_ascii_lowercase();
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut script: Option<String> = None;
    let mut region: Option<String> = None;
    for part in parts.iter().skip(1) {
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) && script.is_none() {
            let mut chars = part.chars();
            let norm = match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_ascii_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => String::new(),
            };
            script = Some(if norm == "Aran" {
                "Arab".to_owned()
            } else {
                norm
            });
        } else if part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()) && region.is_none()
        {
            region = Some(part.to_ascii_uppercase());
        }
    }
    // Unicode CLDR likely-subtags resolution for multi-script languages tested in desktop-native.test.ts.
    let resolved_script = script.or_else(|| {
        let inferred = match (lang.as_str(), region.as_deref()) {
            ("zh", Some("TW" | "HK" | "MO")) => "Hant",
            ("zh", _) => "Hans",
            ("pa", Some("PK")) => "Arab",
            ("pa", Some("IN")) => "Guru",
            ("pa", _) => "Guru",
            ("az", _) => "Latn",
            ("sr", _) => "Cyrl",
            ("uz", _) => "Latn",
            ("tg", _) => "Cyrl",
            ("tk", _) => "Latn",
            _ => return None,
        };
        Some(inferred.to_owned())
    });
    Some((lang, resolved_script))
}

pub fn detect_desktop_native_locale(languages: &[&str]) -> &'static str {
    for &language in languages {
        let Some((src_lang, src_script)) = parse_bcp47_lang_script(language) else {
            continue;
        };
        if matches!(src_lang.as_str(), "no" | "nb" | "nn") {
            return "no";
        }
        for &(candidate, tag) in &DESKTOP_NATIVE_LOCALE_TAGS {
            if let Some((tgt_lang, tgt_script)) = parse_bcp47_lang_script(tag)
                && tgt_lang == src_lang
                && tgt_script == src_script
            {
                return candidate;
            }
        }
    }
    "en"
}

pub fn create_desktop_native_bundle(
    locale: &str,
    translate: impl Fn(&'static str) -> String,
) -> DesktopNativeBundle {
    let mut messages = BTreeMap::new();
    for &(key, _) in &DESKTOP_NATIVE_ENGLISH {
        messages.insert(key.to_owned(), translate(key));
    }
    DesktopNativeBundle {
        locale: locale.to_owned(),
        messages,
    }
}

pub fn parse_desktop_native_bundle(value: &Value) -> Option<DesktopNativeBundle> {
    let obj = value.as_object()?;
    let serialized = serde_json::to_string(value).ok()?;
    if serialized.len() > DESKTOP_NATIVE_MAX_PAYLOAD_BYTES {
        return None;
    }
    let locale = obj.get("locale")?.as_str()?;
    if !DESKTOP_NATIVE_LOCALE_TAGS.iter().any(|(k, _)| *k == locale) {
        return None;
    }
    let raw_messages = obj.get("messages")?.as_object()?;
    if raw_messages.len() != DESKTOP_NATIVE_ENGLISH.len() {
        return None;
    }
    let mut messages = BTreeMap::new();
    for &(key, _) in &DESKTOP_NATIVE_ENGLISH {
        let val = raw_messages.get(key)?.as_str()?;
        messages.insert(key.to_owned(), val.to_owned());
    }
    Some(DesktopNativeBundle {
        locale: locale.to_owned(),
        messages,
    })
}

pub fn format_desktop_native_message(
    message: &str,
    params: Option<&BTreeMap<String, String>>,
) -> String {
    let Some(params) = params else {
        return message.to_owned();
    };
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 2..];
        if let Some(close) = after_open.find("}}") {
            let key = &after_open[..close];
            if !key.contains('{')
                && !key.contains('}')
                && let Some(val) = params.get(key)
            {
                out.push_str(val);
            } else {
                out.push_str("{{");
                out.push_str(key);
                out.push_str("}}");
            }
            rest = &after_open[close + 2..];
        } else {
            out.push_str(&rest[open..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn english_bundle() -> DesktopNativeBundle {
        create_desktop_native_bundle("en", |key| {
            DESKTOP_NATIVE_ENGLISH
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
                .unwrap()
        })
    }

    #[test]
    fn accepts_the_exact_typed_bundle() {
        let bundle = english_bundle();
        let val = serde_json::to_value(&bundle).unwrap();
        assert_eq!(parse_desktop_native_bundle(&val), Some(bundle));
    }

    #[test]
    fn rejects_unsupported_locales_and_mismatched_key_sets() {
        let bundle = english_bundle();
        let mut bad_locale = serde_json::to_value(&bundle).unwrap();
        bad_locale["locale"] = json!("en-US");
        assert_eq!(parse_desktop_native_bundle(&bad_locale), None);

        let mut missing_key = serde_json::to_value(&bundle).unwrap();
        missing_key["messages"]
            .as_object_mut()
            .unwrap()
            .remove(DESKTOP_NATIVE_ENGLISH[0].0);
        assert_eq!(parse_desktop_native_bundle(&missing_key), None);

        let mut extra_key = serde_json::to_value(&bundle).unwrap();
        extra_key["messages"]
            .as_object_mut()
            .unwrap()
            .insert("extra".into(), json!("no"));
        assert_eq!(parse_desktop_native_bundle(&extra_key), None);

        let mut oversized = serde_json::to_value(&bundle).unwrap();
        oversized["messages"][DESKTOP_NATIVE_ENGLISH[0].0] =
            json!("x".repeat(DESKTOP_NATIVE_MAX_PAYLOAD_BYTES));
        assert_eq!(parse_desktop_native_bundle(&oversized), None);

        let mut bad_type = serde_json::to_value(&bundle).unwrap();
        bad_type["messages"][DESKTOP_NATIVE_ENGLISH[0].0] = json!(1);
        assert_eq!(parse_desktop_native_bundle(&bad_type), None);
    }

    #[test]
    fn interpolates_native_templates_without_changing_unknown_placeholders() {
        let mut params = BTreeMap::new();
        params.insert("known".into(), "yes".into());
        assert_eq!(
            format_desktop_native_message("{{known}} {{unknown}}", Some(&params)),
            "yes {{unknown}}"
        );
    }

    #[test]
    fn follows_preference_order_and_skips_invalid_or_unsupported_tags() {
        assert_eq!(detect_desktop_native_locale(&["not_a_locale", "fr-FR"]), "fr");
        assert_eq!(detect_desktop_native_locale(&["eo", "de-DE"]), "de");
    }

    #[test]
    fn uses_unicode_likely_subtags_to_map_locales() {
        let cases: &[(&[&str], &str)] = &[
            (&["zh-TW"], "zht"),
            (&["zh-SG"], "zh"),
            (&["pa-PK"], "pa"),
            (&["pa-IN", "fr"], "fr"),
            (&["az-Cyrl", "de"], "de"),
            (&["sr-Cyrl"], "sr"),
            (&["sr-Latn", "en"], "en"),
            (&["uz-Latn"], "uz"),
            (&["no"], "no"),
            (&["nb-NO"], "no"),
            (&["nn-NO"], "no"),
            (&["he"], "he"),
            (&["he-IL"], "he"),
        ];
        for &(tags, expected) in cases {
            assert_eq!(
                detect_desktop_native_locale(tags),
                expected,
                "tags={tags:?}"
            );
        }
    }
}
