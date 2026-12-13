//! 1:1 port of `packages/app/src/runtime/i18n/desktop-native.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const DESKTOP_NATIVE_LOCALES: [&str; 1] = ["en"];
pub const DESKTOP_NATIVE_LABELS: [(&str, &str); 1] = [("en", "English")];
pub const DESKTOP_NATIVE_LOCALE_TAGS: [(&str, &str); 1] = [("en", "en")];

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

pub fn desktop_native_plural_categories(_locale: &str) -> &'static [&'static str] {
    &["one", "other"]
}

pub fn detect_desktop_native_locale(_languages: &[&str]) -> &'static str {
    "en"
}

pub fn create_desktop_native_bundle(
    _locale: &str,
    translate: impl Fn(&'static str) -> String,
) -> DesktopNativeBundle {
    let mut messages = BTreeMap::new();
    for &(key, _) in &DESKTOP_NATIVE_ENGLISH {
        messages.insert(key.to_owned(), translate(key));
    }
    DesktopNativeBundle {
        locale: "en".to_owned(),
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
    fn only_accepts_english_regardless_of_system_preferences() {
        assert_eq!(detect_desktop_native_locale(&["fr-FR", "de-DE"]), "en");
        let mut value = serde_json::to_value(english_bundle()).unwrap();
        value["locale"] = serde_json::json!("fr");
        assert!(parse_desktop_native_bundle(&value).is_none());
    }
}
