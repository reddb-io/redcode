//! 1:1 port of `packages/app/src/session/requests/session-request-tree.ts`.

use crate::schema::form::Info as FormInfo;
use crate::schema::permission::Request as PermissionRequest;
use crate::schema::session::Info as SessionInfo;
use crate::schema::vault;
use std::collections::{HashMap, HashSet};

fn session_tree_request<'a, T, F, P>(
    sessions: &[SessionInfo],
    mut lookup: F,
    session_id: Option<&str>,
    mut include: P,
) -> Option<&'a T>
where
    F: FnMut(&str) -> Option<&'a [T]>,
    P: FnMut(&T) -> bool,
{
    let ids = session_tree_ids(sessions, session_id);
    if ids.is_empty() {
        return None;
    }
    for id in &ids {
        if let Some(items) = lookup(id)
            && let Some(found) = items.iter().find(|item| include(item))
        {
            return Some(found);
        }
    }
    None
}

pub fn session_tree_ids(sessions: &[SessionInfo], session_id: Option<&str>) -> Vec<String> {
    let Some(root) = session_id.filter(|s| !s.is_empty()) else {
        return Vec::new();
    };

    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for item in sessions {
        if let Some(parent) = item.parent_id.as_ref() {
            children
                .entry(parent.as_str())
                .or_default()
                .push(item.id.as_str());
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(root.to_string());
    let mut ids: Vec<String> = vec![root.to_string()];

    let mut cursor = 0;
    while cursor < ids.len() {
        let current = ids[cursor].clone();
        cursor += 1;
        if let Some(list) = children.get(current.as_str()) {
            for &child in list {
                if seen.insert(child.to_string()) {
                    ids.push(child.to_string());
                }
            }
        }
    }

    ids
}

pub fn session_permission_request<'a, F, P>(
    sessions: &[SessionInfo],
    lookup: F,
    session_id: Option<&str>,
    include: P,
) -> Option<&'a PermissionRequest>
where
    F: FnMut(&str) -> Option<&'a [PermissionRequest]>,
    P: FnMut(&PermissionRequest) -> bool,
{
    session_tree_request(sessions, lookup, session_id, include)
}

pub fn session_form_request<'a, F>(
    sessions: &[SessionInfo],
    lookup: F,
    session_id: Option<&str>,
) -> Option<&'a FormInfo>
where
    F: FnMut(&str) -> Option<&'a [FormInfo]>,
{
    session_tree_request(sessions, lookup, session_id, is_session_form)
}

/// A form the session dock asks the user to answer, as opposed to other form kinds.
pub fn is_session_form(item: &FormInfo) -> bool {
    let kind = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.get("kind"))
        .and_then(serde_json::Value::as_str);
    matches!(
        kind,
        Some("question") | Some("mcp-elicitation") | Some("websearch.provider")
    ) || kind == Some(vault::FORM_KIND)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::form;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{self, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use serde_json::{Map, Value, json};

    fn sid(s: &str) -> SessionID {
        serde_json::from_value(Value::String(s.to_string())).unwrap()
    }

    fn make_session(id: &str, parent: Option<&str>) -> SessionInfo {
        session::Info {
            id: sid(id),
            parent_id: parent.map(sid),
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD(0.0),
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(0),
                updated: DateTimeUtcFromMillis(0),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new("/repo"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn make_form(id: &str, session_id: &str, kind: &str) -> FormInfo {
        let mut meta = Map::new();
        meta.insert("kind".into(), json!(kind));
        FormInfo {
            id: form::ID::parse(id).unwrap(),
            session_id: session_id.into(),
            title: "Form".into(),
            metadata: Some(meta),
            fields: Vec::new(),
        }
    }

    #[test]
    fn collects_session_tree_ids_breadth_first_and_finds_session_forms() {
        let sessions = vec![
            make_session("ses_root", None),
            make_session("ses_child", Some("ses_root")),
            make_session("ses_grand", Some("ses_child")),
        ];
        assert_eq!(
            session_tree_ids(&sessions, Some("ses_root")),
            vec!["ses_root", "ses_child", "ses_grand"]
        );

        let forms: HashMap<&str, Vec<FormInfo>> = HashMap::from([
            ("ses_root", vec![make_form("frm_other", "ses_root", "custom")]),
            ("ses_grand", vec![make_form("frm_q", "ses_grand", "question")]),
        ]);
        let found = session_form_request(&sessions, |id| forms.get(id).map(Vec::as_slice), Some("ses_root"));
        assert_eq!(found.map(|f| f.id.as_str()), Some("frm_q"));
        assert!(is_session_form(&make_form("frm_v", "ses_root", vault::FORM_KIND)));
    }
}
