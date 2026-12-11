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
    use crate::schema::form::{self, Field, StringField};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::permission;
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

    fn make_permission(id: &str, session_id: &str) -> PermissionRequest {
        PermissionRequest {
            id: permission::ID::parse(id).unwrap(),
            created: None,
            session_id: sid(session_id),
            action: "bash".to_string(),
            resources: Vec::new(),
            save: None,
            metadata: None,
            source: None,
            message: None,
        }
    }

    fn make_form(id: &str, session_id: &str, kind: &str) -> FormInfo {
        let mut meta = Map::new();
        meta.insert("kind".into(), json!(kind));
        FormInfo {
            id: form::ID::parse(id).unwrap(),
            session_id: session_id.into(),
            title: "Questions".into(),
            metadata: Some(meta),
            fields: vec![Field::String(StringField {
                key: "q0".into(),
                ..Default::default()
            })],
        }
    }

    fn question(id: &str, session_id: &str) -> FormInfo {
        make_form(id, session_id, "question")
    }

    fn search(id: &str, session_id: &str) -> FormInfo {
        make_form(id, session_id, "websearch.provider")
    }

    fn sample_tree() -> Vec<SessionInfo> {
        vec![
            make_session("root", None),
            make_session("child", Some("root")),
            make_session("grand", Some("child")),
            make_session("other", None),
        ]
    }

    #[test]
    fn returns_only_the_current_session_and_its_descendants() {
        let sessions = vec![
            make_session("root", None),
            make_session("child", Some("root")),
            make_session("grand", Some("child")),
            make_session("sibling", Some("root")),
            make_session("other", None),
        ];

        assert_eq!(
            session_tree_ids(&sessions, Some("child")),
            vec!["child", "grand"]
        );
        assert_eq!(
            session_tree_ids(&sessions, Some("root")),
            vec!["root", "child", "sibling", "grand"]
        );
        assert!(session_tree_ids(&sessions, None).is_empty());
    }

    #[test]
    fn prefers_the_current_session_permission() {
        let tree = sample_tree();
        let both: HashMap<&str, Vec<PermissionRequest>> = HashMap::from([
            ("root", vec![make_permission("perm-root", "root")]),
            ("child", vec![make_permission("perm-child", "child")]),
        ]);

        let found = session_permission_request(
            &tree,
            |id| both.get(id).map(Vec::as_slice),
            Some("root"),
            |_| true,
        );
        assert_eq!(found.map(|p| p.id.as_str()), Some("perm-root"));
    }

    #[test]
    fn returns_a_nested_child_permission() {
        let tree = sample_tree();
        let permissions: HashMap<&str, Vec<PermissionRequest>> = HashMap::from([
            ("grand", vec![make_permission("perm-grand", "grand")]),
            ("other", vec![make_permission("perm-other", "other")]),
        ]);

        let found = session_permission_request(
            &tree,
            |id| permissions.get(id).map(Vec::as_slice),
            Some("root"),
            |_| true,
        );
        assert_eq!(found.map(|p| p.id.as_str()), Some("perm-grand"));
    }

    #[test]
    fn returns_none_without_a_matching_tree_permission() {
        let tree = sample_tree();
        let permissions: HashMap<&str, Vec<PermissionRequest>> =
            HashMap::from([("other", vec![make_permission("perm-other", "other")])]);

        let found = session_permission_request(
            &tree,
            |id| permissions.get(id).map(Vec::as_slice),
            Some("root"),
            |_| true,
        );
        assert_eq!(found, None);
    }

    #[test]
    fn skips_filtered_permissions_in_the_current_tree() {
        let tree = sample_tree();
        let both: HashMap<&str, Vec<PermissionRequest>> = HashMap::from([
            ("root", vec![make_permission("perm-root", "root")]),
            ("child", vec![make_permission("perm-child", "child")]),
        ]);

        let found = session_permission_request(
            &tree,
            |id| both.get(id).map(Vec::as_slice),
            Some("root"),
            |item| item.id.as_str() != "perm-root",
        );
        assert_eq!(found.map(|p| p.id.as_str()), Some("perm-child"));
    }

    #[test]
    fn returns_none_when_all_tree_permissions_are_filtered_out() {
        let tree = sample_tree();
        let both: HashMap<&str, Vec<PermissionRequest>> = HashMap::from([
            ("root", vec![make_permission("perm-root", "root")]),
            ("child", vec![make_permission("perm-child", "child")]),
        ]);

        let found = session_permission_request(
            &tree,
            |id| both.get(id).map(Vec::as_slice),
            Some("root"),
            |_| false,
        );
        assert_eq!(found, None);
    }

    #[test]
    fn resolves_session_form_requests_across_the_tree() {
        let tree = sample_tree();

        type FormCase<'a> = (&'a str, HashMap<&'a str, Vec<FormInfo>>, Option<&'a str>);
        let cases: [FormCase<'_>; 7] = [
            (
                "prefers the current session question",
                HashMap::from([
                    ("root", vec![question("frm_q_root", "root")]),
                    ("child", vec![question("frm_q_child", "child")]),
                ]),
                Some("frm_q_root"),
            ),
            (
                "returns a nested child question",
                HashMap::from([("grand", vec![question("frm_q_grand", "grand")])]),
                Some("frm_q_grand"),
            ),
            (
                "skips unsupported forms",
                HashMap::from([(
                    "root",
                    vec![make_form("frm_integration", "root", "integration")],
                )]),
                None,
            ),
            (
                "finds web search consent in a nested child session",
                HashMap::from([("child", vec![search("frm_search", "child")])]),
                Some("frm_search"),
            ),
            (
                "keeps web search ahead of a later question",
                HashMap::from([(
                    "root",
                    vec![search("frm_search", "root"), question("frm_q", "root")],
                )]),
                Some("frm_search"),
            ),
            (
                "keeps a question ahead of a later web search",
                HashMap::from([(
                    "root",
                    vec![question("frm_q", "root"), search("frm_search", "root")],
                )]),
                Some("frm_q"),
            ),
            (
                "keeps the current session ahead of a child question",
                HashMap::from([
                    ("root", vec![search("frm_search", "root")]),
                    ("child", vec![question("frm_q", "child")]),
                ]),
                Some("frm_search"),
            ),
        ];

        for (label, forms, expected) in cases {
            let found =
                session_form_request(&tree, |id| forms.get(id).map(Vec::as_slice), Some("root"));
            assert_eq!(found.map(|f| f.id.as_str()), expected, "case: {label}");
        }
    }

    #[test]
    fn recognizes_all_session_form_kinds() {
        assert!(is_session_form(&make_form("frm_q", "root", "question")));
        assert!(is_session_form(&make_form(
            "frm_mcp",
            "root",
            "mcp-elicitation"
        )));
        assert!(is_session_form(&make_form(
            "frm_ws",
            "root",
            "websearch.provider"
        )));
        assert!(is_session_form(&make_form(
            "frm_v",
            "root",
            vault::FORM_KIND
        )));
        assert!(!is_session_form(&make_form(
            "frm_other",
            "root",
            "integration"
        )));
    }
}
