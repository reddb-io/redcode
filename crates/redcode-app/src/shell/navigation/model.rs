//! 1:1 port of `packages/app/src/shell/navigation/model.ts`.

use crate::home::sessions::records::{HomeProjectLike, home_project_for_session};
use crate::schema::session;
use crate::session::title::session_label;
use crate::shell::layout::helpers::compare_session_time;
use crate::ui::data_display::project_avatar::data::display_name;
use crate::workspaces::path_key::path_key;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Sessions a collapsed-by-default project shows before "Show more".
pub const NAVIGATION_PROJECT_LIMIT: usize = 5;
/// Sessions the flat Recents section shows.
pub const NAVIGATION_RECENT_LIMIT: usize = 8;
pub const NAVIGATION_MIN_WIDTH: f64 = 220.0;
pub const NAVIGATION_MAX_WIDTH: f64 = 420.0;
pub const NAVIGATION_DEFAULT_WIDTH: f64 = 272.0;

pub const NAVIGATION_PANEL_ID: &str = "navigation-sidemenu";
pub const NAVIGATION_BROWSE_ID: &str = "navigation-browse";

pub trait NavigationProjectLike: HomeProjectLike + Clone {
    fn name(&self) -> Option<&str>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationGrouping {
    Attention,
    Projects,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityGroupId {
    Attention,
    Working,
    Other,
}

/// A session's one status, most urgent first: a pending permission, a pending question, a live
/// execution, inbox work waiting, a last turn that failed, then a finished turn this client has not
/// viewed. A session with none of these shows nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Approval,
    Input,
    Working,
    Queued,
    Failed,
    Done,
}

pub const SESSION_STATUSES: [SessionStatus; 6] = [
    SessionStatus::Approval,
    SessionStatus::Input,
    SessionStatus::Working,
    SessionStatus::Queued,
    SessionStatus::Failed,
    SessionStatus::Done,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionStatusSignals {
    pub approval: bool,
    pub input: bool,
    pub working: bool,
    pub queued: bool,
    pub failed: bool,
    pub done: bool,
}

impl SessionStatusSignals {
    fn get(&self, status: SessionStatus) -> bool {
        match status {
            SessionStatus::Approval => self.approval,
            SessionStatus::Input => self.input,
            SessionStatus::Working => self.working,
            SessionStatus::Queued => self.queued,
            SessionStatus::Failed => self.failed,
            SessionStatus::Done => self.done,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationSession<P> {
    pub session: session::Info,
    pub project: Option<P>,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationProject<P> {
    pub key: String,
    pub project: P,
    pub name: String,
    pub expanded: bool,
    pub sessions: Vec<NavigationSession<P>>,
    /// Sessions held back behind "Show more".
    pub hidden: usize,
    pub total: usize,
    /// The most urgent status among all of this project's sessions, so a collapsed row still signals it.
    pub status: Option<SessionStatus>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationActivityGroup<P> {
    pub id: ActivityGroupId,
    pub items: Vec<NavigationSession<P>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationTree<P> {
    pub grouping: NavigationGrouping,
    pub activity: Vec<NavigationActivityGroup<P>>,
    pub pinned: Vec<NavigationSession<P>>,
    pub projects: Vec<NavigationProject<P>>,
    pub recents: Vec<NavigationSession<P>>,
    pub filtered: bool,
}

pub type ExpandedPredicate<'a> = Box<dyn Fn(&str) -> bool + 'a>;
pub type ShowAllPredicate<'a> = Box<dyn Fn(&str) -> bool + 'a>;
pub type StatusLookup<'a> = Box<dyn Fn(&str) -> Option<SessionStatus> + 'a>;

pub struct NavigationInput<'a, P> {
    pub grouping: Option<NavigationGrouping>,
    pub projects: &'a [P],
    pub sessions: &'a [session::Info],
    /// Pinned session IDs, in pin order.
    pub pinned: &'a [&'a str],
    pub query: Option<&'a str>,
    pub expanded: Option<ExpandedPredicate<'a>>,
    pub show_all: Option<ShowAllPredicate<'a>>,
    /// Sessions hidden locally on this client; keyed by session ID, scoped to a project key.
    pub hidden: Option<&'a HashSet<String>>,
    /// Sessions with a status stay visible past the project limit.
    pub status: Option<StatusLookup<'a>>,
    pub limit: Option<usize>,
    pub recent_limit: Option<usize>,
}

impl<'a, P> NavigationInput<'a, P> {
    pub fn new(projects: &'a [P], sessions: &'a [session::Info], pinned: &'a [&'a str]) -> Self {
        Self {
            grouping: None,
            projects,
            sessions,
            pinned,
            query: None,
            expanded: None,
            show_all: None,
            hidden: None,
            status: None,
            limit: None,
            recent_limit: None,
        }
    }
}

pub fn navigation_project_key(worktree: &str) -> String {
    path_key(worktree)
}

/// Builds the sidemenu's attention groups and project tree, keeping pinned roots separate.
/// A filter keeps a project whose name matches with all of its sessions, and otherwise only
/// the sessions whose title matches.
pub fn build_navigation_tree<P: NavigationProjectLike>(
    input: NavigationInput<'_, P>,
) -> NavigationTree<P> {
    let query = input.query.map(str::trim).unwrap_or("").to_lowercase();
    let filtered = !query.is_empty();
    let limit = input.limit.unwrap_or(NAVIGATION_PROJECT_LIMIT);
    let recent_limit = input.recent_limit.unwrap_or(NAVIGATION_RECENT_LIMIT);
    let pinned_ids: HashSet<&str> = input.pinned.iter().copied().collect();

    // Deduplicate sessions by ID (preserving last occurrence like `new Map(...)`), keep root non-archived, sort.
    let mut order: Vec<String> = Vec::new();
    let mut by_id_raw: HashMap<String, session::Info> = HashMap::new();
    for s in input.sessions {
        let id = s.id.as_str().to_owned();
        if !by_id_raw.contains_key(&id) {
            order.push(id.clone());
        }
        by_id_raw.insert(id, s.clone());
    }
    let mut sessions: Vec<session::Info> = order
        .into_iter()
        .filter_map(|id| by_id_raw.remove(&id))
        .filter(|s| s.parent_id.is_none() && s.time.archived.is_none())
        .collect();
    sessions.sort_by(compare_session_time);

    let entry = |s: &session::Info| -> NavigationSession<P> {
        NavigationSession {
            session: s.clone(),
            project: home_project_for_session(s, input.projects).cloned(),
            pinned: pinned_ids.contains(s.id.as_str()),
        }
    };

    let matches = |item: &NavigationSession<P>| -> bool {
        if !filtered {
            return true;
        }
        let label = session_label(
            item.session.title.as_deref(),
            item.session.parent_id.as_ref().map(|p| p.as_str()),
        );
        if label.to_lowercase().contains(&query) {
            return true;
        }
        item.project
            .as_ref()
            .is_some_and(|p| display_name(p.name(), p.worktree()).to_lowercase().contains(&query))
    };

    let by_id: HashMap<&str, &session::Info> =
        sessions.iter().map(|s| (s.id.as_str(), s)).collect();
    let shown = |s: &session::Info| -> bool {
        filtered || input.hidden.is_none_or(|h| !h.contains(s.id.as_str()))
    };

    let pinned: Vec<NavigationSession<P>> = input
        .pinned
        .iter()
        .filter_map(|id| by_id.get(id).copied())
        .filter(|s| shown(s))
        .map(entry)
        .filter(&matches)
        .collect();

    let unpinned: Vec<NavigationSession<P>> = sessions
        .iter()
        .filter(|s| !pinned_ids.contains(s.id.as_str()))
        .map(entry)
        .collect();

    let mut grouped: HashMap<String, Vec<NavigationSession<P>>> = HashMap::new();
    for item in &unpinned {
        let key = item
            .project
            .as_ref()
            .map(|p| navigation_project_key(p.worktree()))
            .unwrap_or_default();
        grouped.entry(key).or_default().push(item.clone());
    }

    let lookup_status = |id: &str| -> Option<SessionStatus> {
        input.status.as_ref().and_then(|f| f(id))
    };

    let projects: Vec<NavigationProject<P>> = input
        .projects
        .iter()
        .filter_map(|project| {
            let key = navigation_project_key(project.worktree());
            let name = display_name(project.name(), project.worktree());
            let all = grouped.get(&key).map(Vec::as_slice).unwrap_or(&[]);
            let named = filtered && name.to_lowercase().contains(&query);
            let candidates: Vec<NavigationSession<P>> = all
                .iter()
                .filter(|item| named || matches(item))
                .filter(|item| shown(&item.session))
                .cloned()
                .collect();
            if filtered && !named && candidates.is_empty() {
                return None;
            }
            let show_all = filtered || input.show_all.as_ref().is_some_and(|f| f(&key));
            let visible: Vec<NavigationSession<P>> = if show_all {
                candidates.clone()
            } else {
                candidates
                    .iter()
                    .enumerate()
                    .filter(|(index, item)| {
                        *index < limit || lookup_status(item.session.id.as_str()).is_some()
                    })
                    .map(|(_, item)| item.clone())
                    .collect()
            };
            let hidden_count = candidates.len() - visible.len();
            let statuses: Vec<Option<SessionStatus>> = all
                .iter()
                .map(|item| lookup_status(item.session.id.as_str()))
                .collect();
            Some(NavigationProject {
                expanded: filtered || input.expanded.as_ref().map(|f| f(&key)).unwrap_or(true),
                hidden: hidden_count,
                total: all.len(),
                status: rollup_session_status(&statuses),
                key,
                project: project.clone(),
                name,
                sessions: visible,
            })
        })
        .collect();

    let activity: Vec<NavigationActivityGroup<P>> = [
        ActivityGroupId::Attention,
        ActivityGroupId::Working,
        ActivityGroupId::Other,
    ]
    .into_iter()
    .filter_map(|id| {
        let mut items: Vec<NavigationSession<P>> = unpinned
            .iter()
            .filter(|item| matches(item) && shown(&item.session))
            .filter(|item| {
                let status = lookup_status(item.session.id.as_str());
                match id {
                    ActivityGroupId::Attention => session_awaits_user(status),
                    ActivityGroupId::Working => {
                        matches!(status, Some(SessionStatus::Working | SessionStatus::Queued))
                    }
                    ActivityGroupId::Other => status.is_none(),
                }
            })
            .cloned()
            .collect();
        if items.is_empty() {
            return None;
        }
        if id == ActivityGroupId::Other && !filtered {
            items.truncate(recent_limit);
        }
        Some(NavigationActivityGroup { id, items })
    })
    .collect();

    let recents: Vec<NavigationSession<P>> = unpinned
        .iter()
        .filter(|item| matches(item) && shown(&item.session))
        .take(recent_limit)
        .cloned()
        .collect();

    NavigationTree {
        grouping: input.grouping.unwrap_or(NavigationGrouping::Projects),
        activity,
        pinned,
        projects,
        recents,
        filtered,
    }
}

/// Session IDs in the order the sidemenu shows them, for previous/next navigation.
pub fn navigation_session_order<P>(tree: &NavigationTree<P>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |id: &str| {
        if seen.insert(id.to_owned()) {
            out.push(id.to_owned());
        }
    };
    for item in &tree.pinned {
        push(item.session.id.as_str());
    }
    match tree.grouping {
        NavigationGrouping::Attention => {
            for group in &tree.activity {
                for item in &group.items {
                    push(item.session.id.as_str());
                }
            }
        }
        NavigationGrouping::Projects => {
            for project in &tree.projects {
                if project.expanded {
                    for item in &project.sessions {
                        push(item.session.id.as_str());
                    }
                }
            }
        }
    }
    out
}

/// Steps through a cyclic list; an unknown current item starts at the first (or last) entry.
pub fn step_navigation<'a, T: PartialEq>(
    items: &'a [T],
    current: Option<&T>,
    delta: i32,
) -> Option<&'a T> {
    if items.is_empty() {
        return None;
    }
    let index = current.and_then(|c| items.iter().position(|item| item == c));
    let Some(index) = index else {
        return if delta == 1 {
            items.first()
        } else {
            items.last()
        };
    };
    let len = items.len() as isize;
    let next = ((index as isize + delta as isize) % len + len) % len;
    items.get(next as usize)
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentSessionRow {
    pub session: session::Info,
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentSessionTree {
    pub root: session::Info,
    pub rows: Vec<AgentSessionRow>,
}

/// Session families with explicit depth; each session appears once, even with an unavailable parent.
pub fn agent_session_trees(sessions: &[session::Info]) -> Vec<AgentSessionTree> {
    let by_id: HashMap<&str, &session::Info> =
        sessions.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut children: HashMap<&str, Vec<&session::Info>> = HashMap::new();
    for s in sessions {
        if let Some(ref parent_id) = s.parent_id {
            children.entry(parent_id.as_str()).or_default().push(s);
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    fn visit(
        session: &session::Info,
        depth: usize,
        children: &HashMap<&str, Vec<&session::Info>>,
        seen: &mut HashSet<String>,
        out: &mut Vec<AgentSessionRow>,
    ) {
        if !seen.insert(session.id.as_str().to_owned()) {
            return;
        }
        out.push(AgentSessionRow {
            session: session.clone(),
            depth,
        });
        if let Some(kids) = children.get(session.id.as_str()) {
            for child in kids {
                visit(child, depth + 1, children, seen, out);
            }
        }
    }

    let roots = sessions.iter().filter(|s| {
        s.parent_id
            .as_ref()
            .is_none_or(|p| !by_id.contains_key(p.as_str()))
    });

    let mut result = Vec::new();
    for root in roots.chain(sessions.iter()) {
        if seen.contains(root.id.as_str()) {
            continue;
        }
        let mut rows = Vec::new();
        visit(root, 0, &children, &mut seen, &mut rows);
        result.push(AgentSessionTree {
            root: root.clone(),
            rows,
        });
    }
    result
}

pub fn session_status(signals: SessionStatusSignals) -> Option<SessionStatus> {
    SESSION_STATUSES
        .into_iter()
        .find(|&status| signals.get(status))
}

/// The most urgent of several statuses: what a project row shows for its sessions.
pub fn rollup_session_status(statuses: &[Option<SessionStatus>]) -> Option<SessionStatus> {
    SESSION_STATUSES
        .into_iter()
        .find(|status| statuses.contains(&Some(*status)))
}

/// Statuses that wait on the user rather than on the agent; their rows never recede.
pub const fn session_awaits_user(status: Option<SessionStatus>) -> bool {
    matches!(
        status,
        Some(
            SessionStatus::Approval
                | SessionStatus::Input
                | SessionStatus::Failed
                | SessionStatus::Done
        )
    )
}

/// The next session waiting on the user after `current`: most urgent first, then sidemenu order.
pub fn next_session_awaiting_user<P, F>(
    tree: &NavigationTree<P>,
    status: F,
    current: Option<&str>,
) -> Option<String>
where
    F: Fn(&str) -> Option<SessionStatus>,
{
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    let mut push = |id: &str| {
        if seen.insert(id.to_owned()) {
            candidates.push(id.to_owned());
        }
    };
    for item in &tree.pinned {
        push(item.session.id.as_str());
    }
    for project in &tree.projects {
        for item in &project.sessions {
            push(item.session.id.as_str());
        }
    }
    for item in &tree.recents {
        push(item.session.id.as_str());
    }
    for group in &tree.activity {
        for item in &group.items {
            push(item.session.id.as_str());
        }
    }

    let rank = |id: &str| -> usize {
        let s = status(id);
        SESSION_STATUSES
            .iter()
            .position(|item| Some(*item) == s)
            .unwrap_or(usize::MAX)
    };
    let mut waiting: Vec<String> = candidates
        .into_iter()
        .filter(|id| session_awaits_user(status(id)))
        .collect();
    waiting.sort_by_key(|id| rank(id));

    let current_owned = current.map(str::to_owned);
    step_navigation(&waiting, current_owned.as_ref(), 1).cloned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationElapsed {
    Second { seconds: u64 },
    Minute { minutes: u64 },
    Hour { hours: u64, minutes: u64 },
}

/// A live execution's compact elapsed time: "42s", "3m", "1h 5m".
pub fn navigation_elapsed(elapsed: f64) -> NavigationElapsed {
    let seconds = (elapsed / 1000.0).floor().max(0.0) as u64;
    if seconds < 60 {
        return NavigationElapsed::Second { seconds };
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return NavigationElapsed::Minute { minutes };
    }
    NavigationElapsed::Hour {
        hours: minutes / 60,
        minutes: minutes % 60,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationDay {
    Today,
    Yesterday,
    Week,
    Older,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationDayGroup<T> {
    pub id: NavigationDay,
    pub items: Vec<T>,
}

/// Groups items by calendar day relative to `now_ms` (shifted by `tz_offset_ms`, 0 for UTC),
/// newest groups first, empty groups dropped.
pub fn group_by_day_with_offset<T: Clone, F>(
    items: &[T],
    time: F,
    now_ms: i64,
    tz_offset_ms: i64,
) -> Vec<NavigationDayGroup<T>>
where
    F: Fn(&T) -> i64,
{
    let day_of = |ms: i64| (ms + tz_offset_ms).div_euclid(86_400_000);
    let today = day_of(now_ms);
    let yesterday = today - 1;
    let week = today - 7;

    let mut groups: HashMap<NavigationDay, Vec<T>> = HashMap::new();
    for item in items {
        let day = day_of(time(item));
        let bucket = if day >= today {
            NavigationDay::Today
        } else if day == yesterday {
            NavigationDay::Yesterday
        } else if day >= week {
            NavigationDay::Week
        } else {
            NavigationDay::Older
        };
        groups.entry(bucket).or_default().push(item.clone());
    }

    [
        NavigationDay::Today,
        NavigationDay::Yesterday,
        NavigationDay::Week,
        NavigationDay::Older,
    ]
    .into_iter()
    .filter_map(|id| groups.remove(&id).map(|items| NavigationDayGroup { id, items }))
    .collect()
}

pub fn group_by_day<T: Clone, F>(items: &[T], time: F, now_ms: i64) -> Vec<NavigationDayGroup<T>>
where
    F: Fn(&T) -> i64,
{
    group_by_day_with_offset(items, time, now_ms, 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationAgeUnit {
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationAge {
    pub value: u64,
    pub unit: NavigationAgeUnit,
}

/// The compact age a row shows ("4m", "2h", "3d"); None under a minute, which reads as "now".
pub fn navigation_age(elapsed: f64) -> Option<NavigationAge> {
    let minutes = (elapsed / 60_000.0).floor();
    if minutes < 1.0 {
        return None;
    }
    let minutes = minutes as u64;
    if minutes < 60 {
        return Some(NavigationAge {
            value: minutes,
            unit: NavigationAgeUnit::Minute,
        });
    }
    let hours = minutes / 60;
    if hours < 24 {
        return Some(NavigationAge {
            value: hours,
            unit: NavigationAgeUnit::Hour,
        });
    }
    let days = hours / 24;
    if days < 7 {
        return Some(NavigationAge {
            value: days,
            unit: NavigationAgeUnit::Day,
        });
    }
    if days < 30 {
        return Some(NavigationAge {
            value: days / 7,
            unit: NavigationAgeUnit::Week,
        });
    }
    if days < 365 {
        return Some(NavigationAge {
            value: days / 30,
            unit: NavigationAgeUnit::Month,
        });
    }
    Some(NavigationAge {
        value: days / 365,
        unit: NavigationAgeUnit::Year,
    })
}

pub fn clamp_navigation_width(width: f64) -> f64 {
    width.clamp(NAVIGATION_MIN_WIDTH, NAVIGATION_MAX_WIDTH).round()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PinnedSession {
    pub server: String,
    pub session: String,
}

/// Pins at the top of the list, or removes an existing pin.
pub fn toggle_pinned(list: &[PinnedSession], entry: PinnedSession) -> Vec<PinnedSession> {
    let pinned = list
        .iter()
        .any(|item| item.server == entry.server && item.session == entry.session);
    if pinned {
        return list
            .iter()
            .filter(|item| item.server != entry.server || item.session != entry.session)
            .cloned()
            .collect();
    }
    let mut next = Vec::with_capacity(list.len() + 1);
    next.push(entry);
    next.extend_from_slice(list);
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;

    fn test_session_id(id: &str) -> SessionID {
        serde_json::from_value(serde_json::Value::String(id.to_owned())).unwrap()
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestProject {
        id: Option<String>,
        name: Option<String>,
        worktree: String,
        sandboxes: Vec<String>,
    }

    impl HomeProjectLike for TestProject {
        fn id(&self) -> Option<&str> {
            self.id.as_deref()
        }
        fn worktree(&self) -> &str {
            &self.worktree
        }
        fn sandboxes(&self) -> &[String] {
            &self.sandboxes
        }
    }

    impl NavigationProjectLike for TestProject {
        fn name(&self) -> Option<&str> {
            self.name.as_deref()
        }
    }

    fn make_session(id: &str, directory: &str, updated: i64) -> session::Info {
        session::Info {
            id: test_session_id(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new(format!("project:{directory}")),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: session::Time {
                created: DateTimeUtcFromMillis(updated),
                updated: DateTimeUtcFromMillis(updated),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(format!("Session {id}")),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    fn alpha() -> TestProject {
        TestProject {
            id: Some("project:/repo/alpha".to_owned()),
            name: None,
            worktree: "/repo/alpha".to_owned(),
            sandboxes: vec![],
        }
    }

    fn beta() -> TestProject {
        TestProject {
            id: Some("project:/repo/beta".to_owned()),
            name: Some("Beta app".to_owned()),
            worktree: "/repo/beta".to_owned(),
            sandboxes: vec![],
        }
    }

    fn ids<P>(items: &[NavigationSession<P>]) -> Vec<&str> {
        items.iter().map(|item| item.session.id.as_str()).collect()
    }

    #[test]
    fn attention_grouping_keeps_actionable_roots_visible_and_navigation_follows_groups() {
        let statuses: HashMap<&str, SessionStatus> = HashMap::from([
            ("question", SessionStatus::Input),
            ("running", SessionStatus::Working),
            ("queued", SessionStatus::Queued),
        ]);
        let projects = [alpha()];
        let sessions = vec![
            make_session("running", &projects[0].worktree, 4),
            make_session("question", "/repo/outside", 2),
            make_session("queued", &projects[0].worktree, 3),
            make_session("older", &projects[0].worktree, 1),
            make_session("oldest", &projects[0].worktree, 0),
        ];
        let mut input = NavigationInput::new(&projects, &sessions, &["running"]);
        input.grouping = Some(NavigationGrouping::Attention);
        input.recent_limit = Some(1);
        input.status = Some(Box::new(|id| statuses.get(id).copied()));
        let tree = build_navigation_tree(input);

        let activity_summary: Vec<(ActivityGroupId, Vec<&str>)> = tree
            .activity
            .iter()
            .map(|g| (g.id, ids(&g.items)))
            .collect();
        assert_eq!(
            activity_summary,
            vec![
                (ActivityGroupId::Attention, vec!["question"]),
                (ActivityGroupId::Working, vec!["queued"]),
                (ActivityGroupId::Other, vec!["older"]),
            ]
        );
        assert_eq!(
            navigation_session_order(&tree),
            vec!["running", "question", "queued", "older"]
        );
        assert_eq!(
            next_session_awaiting_user(&tree, |id| statuses.get(id).copied(), None).as_deref(),
            Some("question")
        );

        let oldest = [make_session("oldest", &projects[0].worktree, 0)];
        let mut q_input = NavigationInput::new(&projects, &oldest, &[]);
        q_input.query = Some("oldest");
        q_input.recent_limit = Some(0);
        let q_tree = build_navigation_tree(q_input);
        assert_eq!(q_tree.activity[0].items[0].session.id.as_str(), "oldest");
    }

    #[test]
    fn agent_families_retain_nested_depth_and_unavailable_parent() {
        let mut grandchild = make_session("grandchild", "/repo/alpha/tree", 3);
        grandchild.parent_id = Some(test_session_id("child"));
        let parent = make_session("parent", "/repo/alpha", 1);
        let mut child = make_session("child", "/repo/alpha/tree", 2);
        child.parent_id = Some(test_session_id("parent"));
        let mut orphan = make_session("orphan", "/repo/beta", 4);
        orphan.parent_id = Some(test_session_id("missing"));

        let trees = agent_session_trees(&[grandchild, parent, child, orphan]);
        let summary: Vec<(&str, Vec<(&str, usize)>)> = trees
            .iter()
            .map(|t| {
                (
                    t.root.id.as_str(),
                    t.rows
                        .iter()
                        .map(|r| (r.session.id.as_str(), r.depth))
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("parent", vec![("parent", 0), ("child", 1), ("grandchild", 2)]),
                ("orphan", vec![("orphan", 0)]),
            ]
        );
    }

    #[test]
    fn nests_root_sessions_under_project_newest_first_in_project_order() {
        let projects = [alpha(), beta()];
        let mut child = make_session("child", "/repo/alpha", 40);
        child.parent_id = Some(test_session_id("a1"));
        let mut gone = make_session("gone", "/repo/alpha", 50);
        gone.time.archived = Some(DateTimeUtcFromMillis(60));
        let sessions = vec![
            make_session("a1", "/repo/alpha", 10),
            make_session("b1", "/repo/beta", 30),
            make_session("a2", "/repo/alpha", 20),
            child,
            gone,
        ];
        let tree = build_navigation_tree(NavigationInput::new(&projects, &sessions, &[]));
        let project_rows: Vec<(&str, &str, Vec<&str>)> = tree
            .projects
            .iter()
            .map(|p| (p.key.as_str(), p.name.as_str(), ids(&p.sessions)))
            .collect();
        assert_eq!(
            project_rows,
            vec![
                ("/repo/alpha", "alpha", vec!["a2", "a1"]),
                ("/repo/beta", "Beta app", vec!["b1"]),
            ]
        );
        assert_eq!(ids(&tree.recents), vec!["b1", "a2", "a1"]);
    }

    #[test]
    fn moves_pinned_sessions_out_of_project_into_pinned_list_in_pin_order() {
        let projects = [alpha()];
        let sessions = vec![
            make_session("a1", "/repo/alpha", 10),
            make_session("a2", "/repo/alpha", 20),
            make_session("a3", "/repo/alpha", 30),
        ];
        let tree = build_navigation_tree(NavigationInput::new(
            &projects,
            &sessions,
            &["a1", "missing", "a3"],
        ));
        assert_eq!(ids(&tree.pinned), vec!["a1", "a3"]);
        assert!(tree.pinned.iter().all(|item| item.pinned));
        assert_eq!(ids(&tree.projects[0].sessions), vec!["a2"]);
        assert_eq!(ids(&tree.recents), vec!["a2"]);
    }

    #[test]
    fn shows_latest_five_keeps_sessions_with_status_and_counts_rest_hidden() {
        let projects = [alpha()];
        let sessions: Vec<session::Info> = (0..8)
            .map(|index| make_session(&format!("s{index}"), "/repo/alpha", 100 - index))
            .collect();
        let statuses = HashMap::from([
            ("s1", SessionStatus::Done),
            ("s6", SessionStatus::Working),
            ("s7", SessionStatus::Approval),
        ]);
        let mut input = NavigationInput::new(&projects, &sessions, &[]);
        input.status = Some(Box::new(|id| statuses.get(id).copied()));
        let tree = build_navigation_tree(input);
        let project = &tree.projects[0];
        assert_eq!(
            ids(&project.sessions),
            vec!["s0", "s1", "s2", "s3", "s4", "s6", "s7"]
        );
        assert_eq!(project.hidden, 1);
        assert_eq!(project.total, 8);
        assert_eq!(project.status, Some(SessionStatus::Approval));

        let plain = build_navigation_tree(NavigationInput::new(&projects, &sessions, &[]));
        assert_eq!(plain.projects[0].status, None);

        let mut exp_input = NavigationInput::new(&projects, &sessions, &[]);
        exp_input.show_all = Some(Box::new(|_| true));
        let expanded = build_navigation_tree(exp_input);
        assert_eq!(expanded.projects[0].sessions.len(), 8);
        assert_eq!(expanded.projects[0].hidden, 0);
    }

    #[test]
    fn keeps_empty_projects_and_reads_persisted_expanded_state() {
        let projects = [alpha(), beta()];
        let sessions = [make_session("a1", "/repo/alpha", 10)];
        let mut input = NavigationInput::new(&projects, &sessions, &[]);
        input.expanded = Some(Box::new(|key| key != "/repo/alpha"));
        let tree = build_navigation_tree(input);
        let summary: Vec<(&str, bool, usize)> = tree
            .projects
            .iter()
            .map(|p| (p.key.as_str(), p.expanded, p.total))
            .collect();
        assert_eq!(
            summary,
            vec![("/repo/alpha", false, 1), ("/repo/beta", true, 0)]
        );
    }

    #[test]
    fn hides_session_locally_until_search_or_unhide_reveals_it() {
        let projects = [alpha()];
        let sessions = [
            make_session("a1", "/repo/alpha", 10),
            make_session("a2", "/repo/alpha", 20),
        ];
        let hidden = HashSet::from(["a2".to_owned()]);
        let mut input = NavigationInput::new(&projects, &sessions, &[]);
        input.hidden = Some(&hidden);
        let tree = build_navigation_tree(input);
        assert_eq!(ids(&tree.projects[0].sessions), vec!["a1"]);
        assert_eq!(tree.projects[0].total, 2);
        assert_eq!(ids(&tree.recents), vec!["a1"]);

        let mut search_input = NavigationInput::new(&projects, &sessions, &[]);
        search_input.hidden = Some(&hidden);
        search_input.query = Some("a2");
        let searched = build_navigation_tree(search_input);
        assert_eq!(ids(&searched.projects[0].sessions), vec!["a2"]);
    }

    #[test]
    fn filters_by_session_title_or_project_name_and_expands_every_match() {
        let projects = [alpha(), beta()];
        let mut a1 = make_session("a1", "/repo/alpha", 10);
        a1.title = Some("Fix login".to_owned());
        let mut a2 = make_session("a2", "/repo/alpha", 20);
        a2.title = Some("Refactor cache".to_owned());
        let mut b1 = make_session("b1", "/repo/beta", 30);
        b1.title = Some("Write docs".to_owned());
        let mut p1 = make_session("p1", "/repo/alpha", 40);
        p1.title = Some("Login screen".to_owned());
        let sessions = [a1, a2, b1, p1];

        let mut input = NavigationInput::new(&projects, &sessions, &["p1"]);
        input.query = Some(" LOGIN ");
        input.expanded = Some(Box::new(|_| false));
        let tree = build_navigation_tree(input);
        assert!(tree.filtered);
        assert_eq!(ids(&tree.pinned), vec!["p1"]);
        let rows: Vec<(&str, bool, Vec<&str>)> = tree
            .projects
            .iter()
            .map(|p| (p.key.as_str(), p.expanded, ids(&p.sessions)))
            .collect();
        assert_eq!(rows, vec![("/repo/alpha", true, vec!["a1"])]);

        let mut by_name_input = NavigationInput::new(&projects, &sessions, &[]);
        by_name_input.query = Some("beta");
        let by_name = build_navigation_tree(by_name_input);
        let rows: Vec<(&str, Vec<&str>)> = by_name
            .projects
            .iter()
            .map(|p| (p.key.as_str(), ids(&p.sessions)))
            .collect();
        assert_eq!(rows, vec![("/repo/beta", vec!["b1"])]);
    }

    #[test]
    fn resolves_worktree_sessions_through_projects_sandboxes() {
        let mut a = alpha();
        a.sandboxes = vec!["/repo/alpha-feature".to_owned()];
        let projects = [a];
        let mut w1 = make_session("w1", "/repo/alpha-feature", 10);
        w1.project_id = project::ID::new("other");
        let sessions = [w1];
        let tree = build_navigation_tree(NavigationInput::new(&projects, &sessions, &[]));
        assert_eq!(ids(&tree.projects[0].sessions), vec!["w1"]);
    }

    #[test]
    fn navigation_order_lists_pinned_then_expanded_projects_visible_sessions() {
        let projects = [alpha(), beta()];
        let sessions = [
            make_session("a1", "/repo/alpha", 10),
            make_session("b1", "/repo/beta", 20),
            make_session("b2", "/repo/beta", 30),
        ];
        let mut input = NavigationInput::new(&projects, &sessions, &["b2"]);
        input.expanded = Some(Box::new(|key| key == "/repo/beta"));
        let tree = build_navigation_tree(input);
        assert_eq!(navigation_session_order(&tree), vec!["b2", "b1"]);
    }

    #[test]
    fn step_navigation_steps_cyclically_and_starts_from_either_end_for_unknown() {
        let items = ["a", "b", "c"];
        assert_eq!(step_navigation(&items, Some(&"c"), 1), Some(&"a"));
        assert_eq!(step_navigation(&items, Some(&"a"), -1), Some(&"c"));
        assert_eq!(step_navigation(&items, None, 1), Some(&"a"));
        assert_eq!(step_navigation(&items, Some(&"x"), -1), Some(&"c"));
        assert_eq!(step_navigation::<&str>(&[], Some(&"a"), 1), None);
    }

    #[test]
    fn session_status_picks_one_by_fixed_priority() {
        let none = SessionStatusSignals::default();
        assert_eq!(session_status(none), None);

        let order: Vec<Option<SessionStatus>> = (0..SESSION_STATUSES.len())
            .map(|index| {
                let mut sig = none;
                for &s in &SESSION_STATUSES[index..] {
                    match s {
                        SessionStatus::Approval => sig.approval = true,
                        SessionStatus::Input => sig.input = true,
                        SessionStatus::Working => sig.working = true,
                        SessionStatus::Queued => sig.queued = true,
                        SessionStatus::Failed => sig.failed = true,
                        SessionStatus::Done => sig.done = true,
                    }
                }
                session_status(sig)
            })
            .collect();
        assert_eq!(
            order,
            SESSION_STATUSES.into_iter().map(Some).collect::<Vec<_>>()
        );
        assert_eq!(
            session_status(SessionStatusSignals {
                done: true,
                failed: true,
                working: true,
                ..none
            }),
            Some(SessionStatus::Working)
        );
    }

    #[test]
    fn rollup_session_status_picks_most_urgent() {
        assert_eq!(rollup_session_status(&[]), None);
        assert_eq!(
            rollup_session_status(&[None, Some(SessionStatus::Done), None]),
            Some(SessionStatus::Done)
        );
        assert_eq!(
            rollup_session_status(&[
                Some(SessionStatus::Done),
                Some(SessionStatus::Working),
                Some(SessionStatus::Failed),
                Some(SessionStatus::Input),
            ]),
            Some(SessionStatus::Input)
        );
    }

    #[test]
    fn jumps_to_next_session_awaiting_user_most_urgent_first() {
        let projects = [alpha(), beta()];
        let sessions = [
            make_session("a1", "/repo/alpha", 10),
            make_session("a2", "/repo/alpha", 20),
            make_session("b1", "/repo/beta", 30),
            make_session("b2", "/repo/beta", 40),
            make_session("p1", "/repo/beta", 50),
        ];
        let mut input = NavigationInput::new(&projects, &sessions, &["p1"]);
        input.expanded = Some(Box::new(|_| false));
        let tree = build_navigation_tree(input);
        let statuses = HashMap::from([
            ("a1", SessionStatus::Done),
            ("a2", SessionStatus::Working),
            ("b1", SessionStatus::Input),
            ("b2", SessionStatus::Queued),
            ("p1", SessionStatus::Failed),
        ]);
        let status = |id: &str| statuses.get(id).copied();
        assert_eq!(
            next_session_awaiting_user(&tree, status, None).as_deref(),
            Some("b1")
        );
        assert_eq!(
            next_session_awaiting_user(&tree, status, Some("b1")).as_deref(),
            Some("p1")
        );
        assert_eq!(
            next_session_awaiting_user(&tree, status, Some("p1")).as_deref(),
            Some("a1")
        );
        assert_eq!(
            next_session_awaiting_user(&tree, status, Some("a1")).as_deref(),
            Some("b1")
        );
        assert_eq!(
            next_session_awaiting_user(&tree, status, Some("a2")).as_deref(),
            Some("b1")
        );
        assert_eq!(
            next_session_awaiting_user(&tree, |_| Some(SessionStatus::Working), None),
            None
        );
    }

    #[test]
    fn formats_live_execution_elapsed_time_compactly() {
        assert_eq!(
            navigation_elapsed(-5.0),
            NavigationElapsed::Second { seconds: 0 }
        );
        assert_eq!(
            navigation_elapsed(42_900.0),
            NavigationElapsed::Second { seconds: 42 }
        );
        assert_eq!(
            navigation_elapsed(3.0 * 60_000.0 + 59_000.0),
            NavigationElapsed::Minute { minutes: 3 }
        );
        assert_eq!(
            navigation_elapsed(65.0 * 60_000.0),
            NavigationElapsed::Hour {
                hours: 1,
                minutes: 5
            }
        );
    }

    #[test]
    fn group_by_day_buckets_by_calendar_day_and_drops_empty_groups() {
        // 2026-10-09T12:00:00Z
        let day_ms: i64 = 86_400_000;
        let now: i64 = 20_735 * day_ms + 12 * 3_600_000;
        let at = |days: i64| (20_735 - days) * day_ms + 9 * 3_600_000;
        let items = [at(0), at(1), at(3), at(30), at(0)];
        let groups = group_by_day(&items, |&t| t, now);
        let summary: Vec<(NavigationDay, usize)> =
            groups.iter().map(|g| (g.id, g.items.len())).collect();
        assert_eq!(
            summary,
            vec![
                (NavigationDay::Today, 2),
                (NavigationDay::Yesterday, 1),
                (NavigationDay::Week, 1),
                (NavigationDay::Older, 1),
            ]
        );
        let older_ids: Vec<NavigationDay> = group_by_day(&[at(40)], |&t| t, now)
            .into_iter()
            .map(|g| g.id)
            .collect();
        assert_eq!(older_ids, vec![NavigationDay::Older]);
    }

    #[test]
    fn navigation_age_picks_largest_whole_unit() {
        assert_eq!(navigation_age(30_000.0), None);
        assert_eq!(
            navigation_age(4.0 * 60_000.0),
            Some(NavigationAge {
                value: 4,
                unit: NavigationAgeUnit::Minute
            })
        );
        assert_eq!(
            navigation_age(2.0 * 3_600_000.0 + 5.0),
            Some(NavigationAge {
                value: 2,
                unit: NavigationAgeUnit::Hour
            })
        );
        assert_eq!(
            navigation_age(3.0 * 86_400_000.0),
            Some(NavigationAge {
                value: 3,
                unit: NavigationAgeUnit::Day
            })
        );
        assert_eq!(
            navigation_age(15.0 * 86_400_000.0),
            Some(NavigationAge {
                value: 2,
                unit: NavigationAgeUnit::Week
            })
        );
        assert_eq!(
            navigation_age(90.0 * 86_400_000.0),
            Some(NavigationAge {
                value: 3,
                unit: NavigationAgeUnit::Month
            })
        );
        assert_eq!(
            navigation_age(800.0 * 86_400_000.0),
            Some(NavigationAge {
                value: 2,
                unit: NavigationAgeUnit::Year
            })
        );
    }

    #[test]
    fn pins_at_top_and_unpins_existing_entry() {
        let one = toggle_pinned(
            &[],
            PinnedSession {
                server: "s".to_owned(),
                session: "a".to_owned(),
            },
        );
        let two = toggle_pinned(
            &one,
            PinnedSession {
                server: "s".to_owned(),
                session: "b".to_owned(),
            },
        );
        assert_eq!(
            two,
            vec![
                PinnedSession {
                    server: "s".to_owned(),
                    session: "b".to_owned(),
                },
                PinnedSession {
                    server: "s".to_owned(),
                    session: "a".to_owned(),
                },
            ]
        );
        assert_eq!(
            toggle_pinned(
                &two,
                PinnedSession {
                    server: "s".to_owned(),
                    session: "a".to_owned(),
                }
            ),
            vec![PinnedSession {
                server: "s".to_owned(),
                session: "b".to_owned(),
            }]
        );
        assert_eq!(
            toggle_pinned(
                &two,
                PinnedSession {
                    server: "other".to_owned(),
                    session: "a".to_owned(),
                }
            )
            .len(),
            3
        );
    }

    #[test]
    fn clamps_sidemenu_width() {
        assert_eq!(clamp_navigation_width(100.0), 220.0);
        assert_eq!(clamp_navigation_width(300.4), 300.0);
        assert_eq!(clamp_navigation_width(900.0), 420.0);
    }
}
