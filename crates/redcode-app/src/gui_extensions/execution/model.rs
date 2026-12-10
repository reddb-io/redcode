//! 1:1 port of `packages/gui-extensions/src/execution/model.ts`.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionNodeKind {
    Session,
    Job,
    Shell,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionGraphNode {
    pub id: String,
    pub kind: ExecutionNodeKind,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    #[serde(rename = "jobID", skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_type: Option<String>,
    #[serde(rename = "ptyID", skip_serializing_if = "Option::is_none")]
    pub pty_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionGraphEdge {
    pub from: String,
    pub to: String,
    pub relation: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionGraphTruncated {
    pub shells: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionGraphInfo {
    #[serde(rename = "rootSessionID")]
    pub root_session_id: String,
    pub generated_at: i64,
    pub truncated: ExecutionGraphTruncated,
    pub nodes: Vec<ExecutionGraphNode>,
    pub edges: Vec<ExecutionGraphEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionRow {
    pub node: ExecutionGraphNode,
    pub depth: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionGraphCounts {
    pub sessions: usize,
    pub active: usize,
    pub jobs: usize,
    pub terminals: usize,
}

pub fn is_live(node: &ExecutionGraphNode) -> bool {
    matches!(
        node.status.as_str(),
        "pending" | "running" | "waiting" | "suspended"
    )
}

pub fn graph_counts(graph: &ExecutionGraphInfo) -> ExecutionGraphCounts {
    ExecutionGraphCounts {
        sessions: graph
            .nodes
            .iter()
            .filter(|n| n.kind == ExecutionNodeKind::Session)
            .count(),
        active: graph.nodes.iter().filter(|n| is_live(n)).count(),
        jobs: graph
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, ExecutionNodeKind::Job | ExecutionNodeKind::Shell))
            .count(),
        terminals: graph
            .nodes
            .iter()
            .filter(|n| n.kind == ExecutionNodeKind::Terminal)
            .count(),
    }
}

fn kind_rank(kind: ExecutionNodeKind) -> isize {
    match kind {
        ExecutionNodeKind::Job => 0,
        ExecutionNodeKind::Shell => 1,
        ExecutionNodeKind::Terminal => 2,
        ExecutionNodeKind::Session => -1,
    }
}

fn compare_work_nodes(a: &ExecutionGraphNode, b: &ExecutionGraphNode) -> std::cmp::Ordering {
    is_live(b)
        .cmp(&is_live(a))
        .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
        .then_with(|| b.started.unwrap_or(0).cmp(&a.started.unwrap_or(0)))
}

/// A stable, compact projection: work owned by a session, followed by its delegated child sessions.
pub fn graph_rows(graph: &ExecutionGraphInfo) -> Vec<ExecutionRow> {
    let mut session_order: Vec<String> = Vec::new();
    let mut sessions: HashMap<&str, &ExecutionGraphNode> = HashMap::new();
    let mut work: HashMap<&str, Vec<&ExecutionGraphNode>> = HashMap::new();

    for node in &graph.nodes {
        if node.kind == ExecutionNodeKind::Session {
            if !sessions.contains_key(node.session_id.as_str()) {
                session_order.push(node.session_id.clone());
            }
            sessions.insert(node.session_id.as_str(), node);
        } else {
            work.entry(node.session_id.as_str()).or_default().push(node);
        }
    }

    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for edge in &graph.edges {
        if edge.relation != "delegates" {
            continue;
        }
        let parent = graph.nodes.iter().find(|node| node.id == edge.from);
        let child = graph.nodes.iter().find(|node| node.id == edge.to);
        if let (Some(p), Some(c)) = (parent, child)
            && p.kind == ExecutionNodeKind::Session
            && c.kind == ExecutionNodeKind::Session
        {
            children
                .entry(p.session_id.as_str())
                .or_default()
                .push(c.session_id.as_str());
        }
    }

    let mut rows: Vec<ExecutionRow> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();

    #[allow(clippy::too_many_arguments)]
    fn visit<'a>(
        session_id: &'a str,
        depth: usize,
        sessions: &HashMap<&'a str, &'a ExecutionGraphNode>,
        work: &HashMap<&'a str, Vec<&'a ExecutionGraphNode>>,
        children: &HashMap<&'a str, Vec<&'a str>>,
        seen: &mut HashSet<&'a str>,
        rows: &mut Vec<ExecutionRow>,
    ) {
        if !seen.insert(session_id) {
            return;
        }
        if let Some(session) = sessions.get(session_id) {
            rows.push(ExecutionRow {
                node: (*session).clone(),
                depth,
            });
        }
        if let Some(list) = work.get(session_id) {
            let mut sorted = list.clone();
            sorted.sort_by(|a, b| compare_work_nodes(a, b));
            for node in sorted {
                rows.push(ExecutionRow {
                    node: node.clone(),
                    depth: depth + 1,
                });
            }
        }
        if let Some(kids) = children.get(session_id) {
            for &child in kids {
                visit(child, depth + 1, sessions, work, children, seen, rows);
            }
        }
    }

    visit(
        graph.root_session_id.as_str(),
        0,
        &sessions,
        &work,
        &children,
        &mut seen,
        &mut rows,
    );
    for session_id in &session_order {
        visit(
            session_id.as_str(),
            0,
            &sessions,
            &work,
            &children,
            &mut seen,
            &mut rows,
        );
    }

    rows
}

/// Events that can change the server-side execution projection.
pub fn invalidates_execution_graph(event_type: &str) -> bool {
    event_type.starts_with("session.")
        || event_type.starts_with("message.")
        || event_type.starts_with("part.")
        || event_type.starts_with("persistent-pty.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_graph() -> ExecutionGraphInfo {
        ExecutionGraphInfo {
            root_session_id: "ses_root".to_string(),
            generated_at: 1,
            truncated: ExecutionGraphTruncated { shells: false },
            nodes: vec![
                ExecutionGraphNode {
                    id: "session:ses_root".to_string(),
                    kind: ExecutionNodeKind::Session,
                    session_id: "ses_root".to_string(),
                    status: "running".to_string(),
                    started: Some(1),
                    updated: Some(2),
                    job_id: None,
                    job_type: None,
                    pty_id: None,
                    title: None,
                    pid: None,
                },
                ExecutionGraphNode {
                    id: "session:ses_child".to_string(),
                    kind: ExecutionNodeKind::Session,
                    session_id: "ses_child".to_string(),
                    status: "waiting".to_string(),
                    started: Some(2),
                    updated: Some(3),
                    job_id: None,
                    job_type: None,
                    pty_id: None,
                    title: None,
                    pid: None,
                },
                ExecutionGraphNode {
                    id: "job:job_1".to_string(),
                    kind: ExecutionNodeKind::Job,
                    session_id: "ses_root".to_string(),
                    status: "running".to_string(),
                    started: Some(2),
                    updated: None,
                    job_id: Some("job_1".to_string()),
                    job_type: Some("subagent".to_string()),
                    pty_id: None,
                    title: None,
                    pid: None,
                },
                ExecutionGraphNode {
                    id: "terminal:pty_1".to_string(),
                    kind: ExecutionNodeKind::Terminal,
                    session_id: "ses_child".to_string(),
                    status: "running".to_string(),
                    started: None,
                    updated: None,
                    job_id: None,
                    job_type: None,
                    pty_id: Some("pty_1".to_string()),
                    title: Some("Terminal".to_string()),
                    pid: Some(42),
                },
            ],
            edges: vec![ExecutionGraphEdge {
                from: "session:ses_root".to_string(),
                to: "session:ses_child".to_string(),
                relation: "delegates".to_string(),
            }],
        }
    }

    #[test]
    fn groups_work_under_owning_session_and_nests_delegated_sessions() {
        let rows = graph_rows(&sample_graph());
        let summary: Vec<(&str, usize)> = rows.iter().map(|r| (r.node.id.as_str(), r.depth)).collect();
        assert_eq!(
            summary,
            vec![
                ("session:ses_root", 0),
                ("job:job_1", 1),
                ("session:ses_child", 1),
                ("terminal:pty_1", 2),
            ]
        );
    }

    #[test]
    fn summarizes_live_work() {
        assert_eq!(
            graph_counts(&sample_graph()),
            ExecutionGraphCounts {
                sessions: 2,
                active: 4,
                jobs: 1,
                terminals: 1,
            }
        );
    }
}
