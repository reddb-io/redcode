//! 1:1 port of `packages/gui-extensions/src/file/apps.ts`.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::str::FromStr;

/// External application identifiers supported by the "Open in App" action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenApp {
    Vscode,
    Cursor,
    Zed,
    Textmate,
    Antigravity,
    Finder,
    Terminal,
    Iterm2,
    Ghostty,
    Warp,
    Xcode,
    AndroidStudio,
    Powershell,
    SublimeText,
}

/// Complete ordered list of supported `OpenApp` variants matching TS `OPEN_APPS`.
pub const OPEN_APPS: [OpenApp; 14] = [
    OpenApp::Vscode,
    OpenApp::Cursor,
    OpenApp::Zed,
    OpenApp::Textmate,
    OpenApp::Antigravity,
    OpenApp::Finder,
    OpenApp::Terminal,
    OpenApp::Iterm2,
    OpenApp::Ghostty,
    OpenApp::Warp,
    OpenApp::Xcode,
    OpenApp::AndroidStudio,
    OpenApp::Powershell,
    OpenApp::SublimeText,
];

impl OpenApp {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vscode => "vscode",
            Self::Cursor => "cursor",
            Self::Zed => "zed",
            Self::Textmate => "textmate",
            Self::Antigravity => "antigravity",
            Self::Finder => "finder",
            Self::Terminal => "terminal",
            Self::Iterm2 => "iterm2",
            Self::Ghostty => "ghostty",
            Self::Warp => "warp",
            Self::Xcode => "xcode",
            Self::AndroidStudio => "android-studio",
            Self::Powershell => "powershell",
            Self::SublimeText => "sublime-text",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "vscode" => Some(Self::Vscode),
            "cursor" => Some(Self::Cursor),
            "zed" => Some(Self::Zed),
            "textmate" => Some(Self::Textmate),
            "antigravity" => Some(Self::Antigravity),
            "finder" => Some(Self::Finder),
            "terminal" => Some(Self::Terminal),
            "iterm2" => Some(Self::Iterm2),
            "ghostty" => Some(Self::Ghostty),
            "warp" => Some(Self::Warp),
            "xcode" => Some(Self::Xcode),
            "android-studio" => Some(Self::AndroidStudio),
            "powershell" => Some(Self::Powershell),
            "sublime-text" => Some(Self::SublimeText),
            _ => None,
        }
    }
}

impl fmt::Display for OpenApp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OpenApp {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| format!("unknown OpenApp: {s:?}"))
    }
}

/// Persisted user preference schema for the default external application.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpenAppPreferences {
    pub app: OpenApp,
}

impl OpenAppPreferences {
    pub fn decode(raw: &Value) -> Result<Self> {
        Ok(serde_json::from_value(raw.clone())?)
    }

    pub fn encode(&self) -> Value {
        serde_json::to_value(self).expect("OpenAppPreferences serialization is infallible")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_every_open_app_literal() {
        let expected = [
            "vscode",
            "cursor",
            "zed",
            "textmate",
            "antigravity",
            "finder",
            "terminal",
            "iterm2",
            "ghostty",
            "warp",
            "xcode",
            "android-studio",
            "powershell",
            "sublime-text",
        ];

        assert_eq!(OPEN_APPS.len(), expected.len());
        for (app, literal) in OPEN_APPS.into_iter().zip(expected) {
            assert_eq!(app.as_str(), literal);
            assert_eq!(app.to_string(), literal);
            assert_eq!(OpenApp::parse(literal), Some(app));
            assert_eq!(literal.parse::<OpenApp>().unwrap(), app);

            let prefs = OpenAppPreferences { app };
            let encoded = prefs.encode();
            assert_eq!(encoded, json!({ "app": literal }));
            assert_eq!(OpenAppPreferences::decode(&encoded).unwrap(), prefs);
        }
    }

    #[test]
    fn rejects_unknown_apps_and_missing_fields() {
        assert_eq!(OpenApp::parse("notepad"), None);
        assert!("notepad".parse::<OpenApp>().is_err());
        assert!(OpenAppPreferences::decode(&json!({})).is_err());
        assert!(OpenAppPreferences::decode(&json!({ "app": "unknown" })).is_err());
        assert!(OpenAppPreferences::decode(&json!({ "app": 123 })).is_err());
    }
}
