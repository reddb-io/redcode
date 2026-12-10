//! 1:1 port of `packages/gui-extensions/src/terminal/state.ts`.

use crate::gui_extensions::terminal::title::title_number;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const MAX_TERMINAL_SESSIONS: usize = 20;

pub fn number_from_title(title: &str) -> Option<usize> {
    title_number(title, MAX_TERMINAL_SESSIONS)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPty {
    pub id: String,
    pub title: String,
    pub title_number: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cols: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buffer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistent: Option<bool>,
}

fn finite_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|n| n.is_finite())
}

impl LocalPty {
    pub fn decode(raw: &Value) -> Option<Self> {
        let obj = raw.as_object()?;
        let id = obj.get("id")?.as_str()?;
        if id.is_empty() {
            return None;
        }
        let title = obj
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title_number = finite_f64(obj.get("titleNumber")).unwrap_or(0.0);
        let rows = finite_f64(obj.get("rows"));
        let cols = finite_f64(obj.get("cols"));
        let buffer = obj
            .get("buffer")
            .and_then(Value::as_str)
            .map(str::to_string);
        let scroll_y = finite_f64(obj.get("scrollY"));
        let cursor = finite_f64(obj.get("cursor"));
        let persistent = obj.get("persistent").and_then(Value::as_bool);

        Some(Self {
            id: id.to_string(),
            title,
            title_number,
            rows,
            cols,
            buffer,
            scroll_y,
            cursor,
            persistent,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TerminalState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    pub all: Vec<LocalPty>,
}

impl TerminalState {
    pub fn decode(raw: &Value) -> Self {
        let Some(obj) = raw.as_object() else {
            return Self::default();
        };

        let raw_active = obj
            .get("active")
            .and_then(Value::as_str)
            .map(str::to_string);

        let raw_all = obj
            .get("all")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(LocalPty::decode).collect::<Vec<_>>())
            .unwrap_or_default();

        let mut seen = HashSet::new();
        let mut all = Vec::new();
        for mut pty in raw_all {
            if !seen.insert(pty.id.clone()) {
                continue;
            }
            if pty.title_number <= 0.0 || !pty.title_number.is_finite() {
                pty.title_number = number_from_title(&pty.title).unwrap_or(0) as f64;
            }
            all.push(pty);
        }

        let active = match raw_active {
            Some(ref id) if !id.is_empty() && seen.contains(id) => Some(id.clone()),
            _ => all.first().map(|p| p.id.clone()),
        };

        Self { active, all }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn drops_invalid_terminals_and_restores_a_valid_active_terminal() {
        let decoded = TerminalState::decode(&json!({
            "active": "missing",
            "all": [
                null,
                { "id": "one", "title": "Terminal 2" },
                { "id": "one", "title": "duplicate", "titleNumber": 9 },
                { "id": "two", "title": "logs", "titleNumber": 4, "rows": 24, "cols": 80, "buffer": "output", "cursor": 12, "scrollY": 3 },
                { "title": "no-id" },
            ],
        }));

        assert_eq!(
            decoded,
            TerminalState {
                active: Some("one".to_string()),
                all: vec![
                    LocalPty {
                        id: "one".to_string(),
                        title: "Terminal 2".to_string(),
                        title_number: 2.0,
                        rows: None,
                        cols: None,
                        buffer: None,
                        scroll_y: None,
                        cursor: None,
                        persistent: None,
                    },
                    LocalPty {
                        id: "two".to_string(),
                        title: "logs".to_string(),
                        title_number: 4.0,
                        rows: Some(24.0),
                        cols: Some(80.0),
                        buffer: Some("output".to_string()),
                        scroll_y: Some(3.0),
                        cursor: Some(12.0),
                        persistent: None,
                    },
                ],
            }
        );

        let mut with_two_active = decoded;
        with_two_active.active = Some("two".to_string());
        let encoded = serde_json::to_value(&with_two_active).unwrap();
        let active = TerminalState::decode(&encoded);
        assert_eq!(active.active.as_deref(), Some("two"));
        assert_eq!(
            TerminalState::decode(&serde_json::to_value(&active).unwrap()),
            active
        );
    }

    #[test]
    fn defaults_missing_and_malformed_fields_without_dropping_usable_terminals() {
        assert_eq!(TerminalState::decode(&json!({})), TerminalState::default());
        assert_eq!(
            TerminalState::decode(&json!({ "active": 2, "all": "invalid" })),
            TerminalState::default()
        );
        assert_eq!(
            TerminalState::decode(&json!({ "all": [null, {}, { "id": "" }, { "id": 2 }] })),
            TerminalState::default()
        );
        assert_eq!(
            TerminalState::decode(&json!({
                "all": [
                    {
                        "id": "one",
                        "title": "Terminal 3",
                        "titleNumber": null,
                        "rows": "24",
                        "cols": 80,
                        "buffer": false,
                        "cursor": null,
                        "scrollY": 0,
                    },
                    { "id": "two", "title": null, "titleNumber": -1, "buffer": "saved", "cursor": 0 },
                ],
            })),
            TerminalState {
                active: Some("one".to_string()),
                all: vec![
                    LocalPty {
                        id: "one".to_string(),
                        title: "Terminal 3".to_string(),
                        title_number: 3.0,
                        rows: None,
                        cols: Some(80.0),
                        buffer: None,
                        scroll_y: Some(0.0),
                        cursor: None,
                        persistent: None,
                    },
                    LocalPty {
                        id: "two".to_string(),
                        title: String::new(),
                        title_number: 0.0,
                        rows: None,
                        cols: None,
                        buffer: Some("saved".to_string()),
                        scroll_y: None,
                        cursor: Some(0.0),
                        persistent: None,
                    },
                ],
            }
        );
    }
}
