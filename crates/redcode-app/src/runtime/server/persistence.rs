//! 1:1 port of `packages/app/src/runtime/server/persistence.ts`.

use crate::runtime::persistence::schema::{array, fallback, record_optional};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServerKey(pub String);

impl ServerKey {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerHttpBase {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerHttp {
    #[serde(rename = "type")]
    pub kind: String,
    pub http: ServerHttpBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

fn decode_stored_server(value: &Value) -> Option<ServerHttp> {
    if let Some(url) = value.as_str() {
        return Some(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: url.to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        });
    }
    let obj = value.as_object()?;
    if obj.get("type").and_then(Value::as_str) == Some("http")
        && let Some(http_obj) = obj.get("http").and_then(Value::as_object)
    {
        let url = http_obj.get("url")?.as_str()?.to_string();
        let password = http_obj
            .get("password")
            .and_then(Value::as_str)
            .map(str::to_string);
        let display_name = obj
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::to_string);
        let label = obj.get("label").and_then(Value::as_str).map(str::to_string);
        return Some(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase { url, password },
            display_name,
            label,
        });
    }
    if obj.contains_key("http") {
        return None;
    }
    let url = obj.get("url")?.as_str()?.to_string();
    let password = obj
        .get("password")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(ServerHttp {
        kind: "http".to_string(),
        http: ServerHttpBase { url, password },
        display_name: None,
        label: None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectEntry {
    pub worktree: String,
    pub expanded: bool,
}

fn decode_project_entry(value: &Value) -> Option<ProjectEntry> {
    let obj = value.as_object()?;
    let worktree = obj.get("worktree")?.as_str()?.to_string();
    let expanded = fallback(obj.get("expanded"), Value::as_bool, || true);
    Some(ProjectEntry { worktree, expanded })
}

impl<'de> Deserialize<'de> for ProjectEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        decode_project_entry(&value).ok_or_else(|| de::Error::custom("invalid project entry"))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerState {
    pub list: Vec<ServerHttp>,
    pub hidden: BTreeMap<String, bool>,
    pub projects: BTreeMap<String, Vec<ProjectEntry>>,
    pub last_project: BTreeMap<String, String>,
    pub recently_closed: BTreeMap<String, Vec<String>>,
}

/// Decodes persisted server state, optionally merging a canonical local server bucket into `"local"`.
pub fn server_state(
    raw: &Value,
    canonical_local_server: impl Fn() -> Option<String>,
) -> ServerState {
    let Some(obj) = raw.as_object() else {
        return ServerState::default();
    };

    let list = array(obj.get("list"), decode_stored_server);
    let hidden = record_optional(obj.get("hidden"), Value::as_bool);

    let mut projects = match obj.get("projects").and_then(Value::as_object) {
        Some(map) => map
            .iter()
            .map(|(k, v)| (k.clone(), array(Some(v), decode_project_entry)))
            .collect::<BTreeMap<_, _>>(),
        None => BTreeMap::new(),
    };

    let mut last_project = record_optional(obj.get("lastProject"), |v| {
        v.as_str().map(str::to_string)
    });

    let recently_closed = match obj.get("recentlyClosed").and_then(Value::as_object) {
        Some(map) => map
            .iter()
            .map(|(k, v)| (k.clone(), array(Some(v), |s| s.as_str().map(str::to_string))))
            .collect::<BTreeMap<_, _>>(),
        None => BTreeMap::new(),
    };

    if let Some(canonical) = canonical_local_server()
        && canonical != "local"
    {
        if let Some(previous) = projects.remove(&canonical) {
            let local = projects.entry("local".to_string()).or_default();
            let mut worktrees: HashSet<String> =
                local.iter().map(|p| p.worktree.clone()).collect();
            for project in previous {
                if worktrees.insert(project.worktree.clone()) {
                    local.push(project);
                }
            }
        }
        if let Some(last) = last_project.remove(&canonical) {
            last_project.entry("local".to_string()).or_insert(last);
        }
    }

    ServerState {
        list,
        hidden,
        projects,
        last_project,
        recently_closed,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelVisibility {
    Show,
    Hide,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserModelEntry {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    pub visibility: ModelVisibility,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRefEntry {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ModelState {
    pub user: Vec<UserModelEntry>,
    pub recent: Vec<ModelRefEntry>,
    /// Ordered like the TUI's model.json favorites: the newest favorite first.
    pub favorite: Vec<ModelRefEntry>,
    pub variant: BTreeMap<String, String>,
}

impl ModelState {
    pub fn decode_persisted(raw: &Value) -> Self {
        let Some(obj) = raw.as_object() else {
            return Self::default();
        };
        let user = array(obj.get("user"), |v| {
            serde_json::from_value::<UserModelEntry>(v.clone()).ok()
        });
        let recent = array(obj.get("recent"), |v| {
            serde_json::from_value::<ModelRefEntry>(v.clone()).ok()
        });
        let favorite = array(obj.get("favorite"), |v| {
            serde_json::from_value::<ModelRefEntry>(v.clone()).ok()
        });
        let variant = record_optional(obj.get("variant"), |v| v.as_str().map(str::to_string));
        Self {
            user,
            recent,
            favorite,
            variant,
        }
    }
}

impl<'de> Deserialize<'de> for ModelState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(Self::decode_persisted(&value))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcsBranchInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcsState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<VcsBranchInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectIconMeta {
    #[serde(rename = "override", skip_serializing_if = "Option::is_none")]
    pub override_icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectCommandsMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIconMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<ProjectCommandsMeta>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<ProjectMeta>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    #[test]
    fn migrates_legacy_auth_fields_and_writes_only_current_server_objects() {
        let input = json!({
            "list": [
                "http://localhost:4096",
                { "url": "https://flat.example", "username": "legacy", "password": "first" },
                {
                    "type": "http",
                    "displayName": "Remote",
                    "label": "Production",
                    "authToken": true,
                    "http": { "url": "https://nested.example", "username": "legacy", "password": "second" }
                }
            ],
            "projects": { "local": [{ "worktree": "/project", "expanded": true }] }
        });

        let state = server_state(&input, || None);
        assert_eq!(
            serde_json::to_value(&state).unwrap(),
            json!({
                "list": [
                    { "type": "http", "http": { "url": "http://localhost:4096" } },
                    { "type": "http", "http": { "url": "https://flat.example", "password": "first" } },
                    {
                        "type": "http",
                        "displayName": "Remote",
                        "label": "Production",
                        "http": { "url": "https://nested.example", "password": "second" }
                    }
                ],
                "hidden": {},
                "projects": { "local": [{ "worktree": "/project", "expanded": true }] },
                "lastProject": {},
                "recentlyClosed": {}
            })
        );
        let encoded = serde_json::to_value(&state).unwrap();
        assert_eq!(server_state(&encoded, || None), state);
    }

    #[test]
    fn defaults_missing_or_malformed_fields_and_drops_invalid_entries_independently() {
        assert_eq!(server_state(&json!({}), || None), ServerState::default());
        assert_eq!(
            server_state(
                &json!({ "list": null, "hidden": [], "projects": false, "lastProject": 1, "recentlyClosed": "bad" }),
                || None
            ),
            ServerState::default()
        );

        let state = server_state(
            &json!({
                "list": [null, 1, {}, { "type": "http", "http": { "url": 12 } }, "https://valid.example"],
                "projects": { "local": [null, {}, { "worktree": 1 }, { "worktree": "/project" }], "remote": false },
                "recentlyClosed": { "local": [null, 1, "/closed"], "remote": null }
            }),
            || None,
        );
        assert_eq!(state.list.len(), 1);
        assert_eq!(state.list[0].http.url, "https://valid.example");
        assert_eq!(
            state.projects.get("local").unwrap(),
            &vec![ProjectEntry {
                worktree: "/project".to_string(),
                expanded: true
            }]
        );
        assert!(state.projects.get("remote").unwrap().is_empty());
        assert_eq!(
            state.recently_closed.get("local").unwrap(),
            &vec!["/closed".to_string()]
        );
        assert!(state.recently_closed.get("remote").unwrap().is_empty());
    }

    #[test]
    fn moves_canonical_project_buckets_without_changing_server_keys_or_unrelated_scopes() {
        let state = server_state(
            &json!({
                "list": ["https://opencode.example.com"],
                "hidden": { "https://opencode.example.com": true },
                "projects": {
                    "local": [{ "worktree": "/local", "expanded": false }],
                    "https://opencode.example.com": [
                        { "worktree": "/local", "expanded": true },
                        { "worktree": "/remote", "expanded": true },
                        { "worktree": "/remote", "expanded": false }
                    ],
                    "other": [{ "worktree": "/other", "expanded": true }]
                },
                "lastProject": { "local": "/local", "https://opencode.example.com": "/remote", "other": "/other" },
                "recentlyClosed": { "local": ["/closed"], "https://opencode.example.com": ["/old-closed"] }
            }),
            || Some("https://opencode.example.com".to_string()),
        );

        assert_eq!(
            state.projects.get("local").unwrap(),
            &vec![
                ProjectEntry {
                    worktree: "/local".to_string(),
                    expanded: false
                },
                ProjectEntry {
                    worktree: "/remote".to_string(),
                    expanded: true
                },
            ]
        );
        assert!(!state.projects.contains_key("https://opencode.example.com"));
        assert_eq!(state.last_project.get("local").map(String::as_str), Some("/local"));
        assert_eq!(state.last_project.get("other").map(String::as_str), Some("/other"));
        assert_eq!(state.list[0].http.url, "https://opencode.example.com");
        assert_eq!(state.hidden.get("https://opencode.example.com"), Some(&true));
        assert_eq!(
            state.recently_closed.get("https://opencode.example.com").unwrap(),
            &vec!["/old-closed".to_string()]
        );
    }

    #[test]
    fn reads_latest_canonical_local_prop_on_each_decode() {
        let canonical = RefCell::new(None::<String>);
        let decode = |v: &Value| server_state(v, || canonical.borrow().clone());
        let input = json!({
            "projects": { "remote": [{ "worktree": "/project", "expanded": true }] },
            "lastProject": { "remote": "/project" }
        });

        assert!(decode(&input).projects.contains_key("remote"));
        *canonical.borrow_mut() = Some("remote".to_string());
        let migrated = decode(&input);
        assert!(migrated.projects.contains_key("local"));
        assert_eq!(migrated.last_project.get("local").map(String::as_str), Some("/project"));

        *canonical.borrow_mut() = Some("local".to_string());
        assert!(decode(&input).projects.contains_key("remote"));

        *canonical.borrow_mut() = Some("remote".to_string());
        let last_only = decode(&json!({ "lastProject": { "remote": "/project" } }));
        assert_eq!(last_only.last_project.get("local").map(String::as_str), Some("/project"));
    }

    #[test]
    fn model_state_defaults_missing_and_keeps_valid_entries_beside_malformed() {
        assert_eq!(ModelState::decode_persisted(&json!({})), ModelState::default());
        assert_eq!(
            ModelState::decode_persisted(&json!({ "user": null, "recent": 1, "favorite": "x", "variant": [] })),
            ModelState::default()
        );

        let state = ModelState::decode_persisted(&json!({
            "user": [
                null,
                { "providerID": "provider", "modelID": "model", "visibility": "show", "favorite": true },
                { "providerID": "provider", "modelID": "invalid", "visibility": "invalid" },
                { "providerID": "provider", "modelID": "hidden", "visibility": "hide" }
            ],
            "recent": [false, { "providerID": "provider", "modelID": "model" }, { "providerID": "missing-model" }],
            "favorite": [{ "providerID": "provider", "modelID": "hidden" }, { "modelID": "missing-provider" }],
            "variant": { "model": "high" }
        }));

        assert_eq!(state.user.len(), 2);
        assert_eq!(state.user[0].favorite, Some(true));
        assert_eq!(state.user[1].visibility, ModelVisibility::Hide);
        assert_eq!(state.recent.len(), 1);
        assert_eq!(state.favorite.len(), 1);
        assert_eq!(state.variant.get("model").map(String::as_str), Some("high"));
    }
}
