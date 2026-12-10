//! 1:1 port of `packages/app/src/shell/tabs/schema.ts`.

pub use crate::runtime::server::persistence::ServerKey;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub server: ServerKey,
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_parent_id: Option<String>,
}

impl Session {
    /// A tab keeps its route only when it differs from the session, and the route's parent only with the route.
    pub fn normalize(mut self) -> Self {
        match self.route_session_id.as_deref() {
            Some(route) if !route.is_empty() && route != self.session_id => {}
            _ => {
                self.route_session_id = None;
                self.route_parent_id = None;
            }
        }
        self
    }

    pub fn decode_lenient(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        if obj.get("type").and_then(Value::as_str) != Some("session") {
            return None;
        }
        let server = obj.get("server").and_then(Value::as_str)?;
        let session_id = obj.get("sessionId").and_then(Value::as_str)?;
        let route_session_id = obj
            .get("routeSessionId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let route_parent_id = obj
            .get("routeParentId")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Some(
            Self {
                server: ServerKey::make(server),
                session_id: session_id.to_owned(),
                route_session_id,
                route_parent_id,
            }
            .normalize(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftMcp {
    pub target: String,
    pub states: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    #[serde(rename = "draftID")]
    pub draft_id: String,
    pub server: ServerKey,
    pub directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<DraftMcp>,
}

impl Draft {
    pub fn decode_lenient(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        if obj.get("type").and_then(Value::as_str) != Some("draft") {
            return None;
        }
        let draft_id = obj.get("draftID").and_then(Value::as_str)?;
        let server = obj.get("server").and_then(Value::as_str)?;
        let directory = obj.get("directory").and_then(Value::as_str)?;
        let worktree = obj.get("worktree").and_then(Value::as_str).map(str::to_owned);
        let branch = obj.get("branch").and_then(Value::as_str).map(str::to_owned);
        let mcp = obj.get("mcp").and_then(|v| {
            let m = v.as_object()?;
            let target = m.get("target").and_then(Value::as_str)?.to_owned();
            let mut states = BTreeMap::new();
            if let Some(s) = m.get("states").and_then(Value::as_object) {
                for (k, val) in s {
                    if let Some(b) = val.as_bool() {
                        states.insert(k.clone(), b);
                    }
                }
            }
            Some(DraftMcp { target, states })
        });
        Some(Self {
            draft_id: draft_id.to_owned(),
            server: ServerKey::make(server),
            directory: directory.to_owned(),
            worktree,
            branch,
            mcp,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Tab {
    Session(Session),
    Draft(Draft),
}

impl Tab {
    pub fn decode_lenient(value: &Value) -> Option<Self> {
        Session::decode_lenient(value)
            .map(Self::Session)
            .or_else(|| Draft::decode_lenient(value).map(Self::Draft))
    }
}

pub type Tabs = Vec<Tab>;

pub fn decode_tabs(value: &Value) -> Tabs {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items.iter().filter_map(Tab::decode_lenient).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Recent {
    pub fn decode_with_initial(value: &Value, initial: Self) -> Self {
        let Some(obj) = value.as_object() else {
            return initial;
        };
        let key = match obj.get("key") {
            Some(Value::String(s)) => Some(s.clone()),
            _ => initial.key,
        };
        Self { key }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompted: Option<bool>,
}

impl Info {
    pub fn decode_lenient(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        Some(Self {
            title: obj.get("title").and_then(Value::as_str).map(str::to_owned),
            directory: obj
                .get("directory")
                .and_then(Value::as_str)
                .map(str::to_owned),
            prompted: obj.get("prompted").and_then(Value::as_bool),
        })
    }
}

pub type Infos = BTreeMap<String, Info>;

/// The dock and side regions keep the names they were stored under before extensions
/// (`terminal` / `review` / `terminalHeight` on the wire).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RegionState {
    #[serde(rename = "terminal", skip_serializing_if = "Option::is_none")]
    pub dock: Option<bool>,
    #[serde(rename = "review", skip_serializing_if = "Option::is_none")]
    pub side: Option<bool>,
    #[serde(rename = "terminalHeight", skip_serializing_if = "Option::is_none")]
    pub dock_height: Option<f64>,
    #[serde(rename = "sessionWidth", skip_serializing_if = "Option::is_none")]
    pub session_width: Option<f64>,
}

pub type Regions = BTreeMap<String, RegionState>;

pub fn decode_regions(value: &Value) -> Result<Regions> {
    let Some(obj) = value.as_object() else {
        bail!("Regions must be an object");
    };
    let mut out = BTreeMap::new();
    for (k, v) in obj {
        let region: RegionState = serde_json::from_value(v.clone())?;
        if region.dock_height.is_some_and(|n| !n.is_finite())
            || region.session_width.is_some_and(|n| !n.is_finite())
        {
            bail!("Region dimensions must be finite");
        }
        out.insert(k.clone(), region);
    }
    Ok(out)
}

pub fn encode_regions(regions: &Regions) -> Value {
    let mut map = Map::new();
    for (k, v) in regions {
        map.insert(k.clone(), serde_json::to_value(v).unwrap_or(Value::Null));
    }
    Value::Object(map)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedTab {
    pub tab: Session,
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<Info>,
}

impl ClosedTab {
    pub fn decode_lenient(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let tab = Session::decode_lenient(obj.get("tab")?)?;
        let idx = obj.get("index")?.as_i64()?;
        if idx < 0 {
            return None;
        }
        let info = obj.get("info").and_then(Info::decode_lenient);
        Some(Self {
            tab,
            index: idx as usize,
            info,
        })
    }
}

pub type Closed = Vec<ClosedTab>;

pub fn decode_closed(value: &Value) -> Closed {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items.iter().filter_map(ClosedTab::decode_lenient).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn server() -> ServerKey {
        ServerKey::make("local\nhttp://localhost:4096")
    }

    fn session_tab(id: &str) -> Tab {
        Tab::Session(Session {
            server: server(),
            session_id: id.to_owned(),
            route_session_id: None,
            route_parent_id: None,
        })
    }

    #[test]
    fn round_trips_draft_mcp_choices_without_changing_older_drafts() {
        let legacy = Tab::Draft(Draft {
            draft_id: "legacy-draft".to_owned(),
            server: server(),
            directory: "/project".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        });
        let draft = Tab::Draft(Draft {
            draft_id: "mcp-draft".to_owned(),
            server: server(),
            directory: "/project".to_owned(),
            worktree: Some("create".to_owned()),
            branch: None,
            mcp: Some(DraftMcp {
                target: "new-worktree".to_owned(),
                states: BTreeMap::from([("first".to_owned(), true), ("second".to_owned(), false)]),
            }),
        });
        let encoded = serde_json::to_value(vec![legacy.clone(), draft.clone()]).unwrap();
        let restored = decode_tabs(&encoded);
        assert_eq!(restored, vec![legacy, draft]);
    }

    #[test]
    fn drops_malformed_tabs_and_invalid_top_level_data() {
        let s = server();
        assert_eq!(
            decode_tabs(&json!([
                null,
                { "type": "session", "server": s, "sessionId": "a" },
                { "type": "session", "server": s },
                { "type": "unknown", "server": s },
                "invalid"
            ])),
            vec![session_tab("a")]
        );
        assert_eq!(
            decode_tabs(&json!([{ "type": "session", "sessionId": "a" }])),
            vec![]
        );
        assert_eq!(decode_tabs(&json!(null)), vec![]);
        assert_eq!(decode_tabs(&json!({})), vec![]);
    }

    #[test]
    fn preserves_active_child_route_and_drops_invalid_one() {
        let s = server();
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "root",
                "routeSessionId": "child",
                "routeParentId": "parent"
            }])),
            vec![Tab::Session(Session {
                server: s.clone(),
                session_id: "root".to_owned(),
                route_session_id: Some("child".to_owned()),
                route_parent_id: Some("parent".to_owned()),
            })]
        );
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "parent",
                "routeSessionId": 1
            }])),
            vec![session_tab("parent")]
        );
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "parent",
                "routeSessionId": "child",
                "routeParentId": 1
            }])),
            vec![Tab::Session(Session {
                server: s,
                session_id: "parent".to_owned(),
                route_session_id: Some("child".to_owned()),
                route_parent_id: None,
            })]
        );
    }

    #[test]
    fn encodes_only_canonical_tabs_and_preserves_drafts() {
        let s = server();
        let draft = Tab::Draft(Draft {
            draft_id: "draft".to_owned(),
            server: s.clone(),
            directory: "/project".to_owned(),
            worktree: None,
            branch: Some("main".to_owned()),
            mcp: None,
        });
        let tabs = decode_tabs(&json!([
            {
                "type": "session",
                "server": s,
                "sessionId": "root",
                "routeSessionId": "root",
                "routeParentId": "stale",
                "legacy": true
            },
            draft
        ]));
        assert_eq!(tabs, vec![session_tab("root"), draft]);
    }

    #[test]
    fn salvages_valid_closed_session_tabs() {
        let s = server();
        assert_eq!(
            decode_closed(&json!([
                { "tab": { "type": "session", "server": s, "sessionId": "a" }, "index": 1 },
                { "tab": { "type": "session", "server": s, "sessionId": "b" }, "index": -1 },
                { "tab": { "type": "draft", "server": s, "draftID": "d", "directory": "/project" }, "index": 0 },
                null
            ])),
            vec![ClosedTab {
                tab: Session {
                    server: s,
                    session_id: "a".to_owned(),
                    route_session_id: None,
                    route_parent_id: None,
                },
                index: 1,
                info: None,
            }]
        );
    }

    #[test]
    fn validates_auxiliary_tab_state() {
        assert_eq!(
            Recent::decode_with_initial(&json!({ "key": 1 }), Recent { key: None }),
            Recent { key: None }
        );
        assert_eq!(decode_regions(&json!({})).unwrap(), BTreeMap::new());
        let regions =
            decode_regions(&json!({ "tab": { "terminal": true, "terminalHeight": 300 } })).unwrap();
        assert_eq!(regions["tab"].dock, Some(true));
        assert_eq!(regions["tab"].dock_height, Some(300.0));
        assert_eq!(
            encode_regions(&regions),
            json!({ "tab": { "terminal": true, "terminalHeight": 300.0 } })
        );
        assert!(decode_regions(&json!({ "tab": { "terminal": "yes" } })).is_err());
    }
}
