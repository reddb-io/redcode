//! 1:1 port of `packages/app/src/home/drilldown.ts`.
//!
//! Headless Home drilldown controller coordinating dashboard period resolution,
//! activity stats validation, live active/attention session queries, event-driven
//! cache invalidation, worktree ownership/filtering, and paginated model sessions
//! (Rule 6: no DOM/JSX).

use crate::home::model::HomeController;
use crate::runtime::server::client::{OpenCodeEvent, ServerConnectionStatus, UnsubscribeFn};
use crate::runtime::server::registry::{ServerConnection, ServerConnectionKey};
use crate::schema::model::Ref as ModelRef;
use crate::schema::session::Info as SessionInfo;
use crate::util::path::{get_filename, owning_worktree, same_directory};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ClockFn = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Filter active in the Home drilldown drawer (`"running" | "attention" | ModelRef`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HomeDrilldownFilter {
    Running,
    Attention,
    Model(ModelRef),
}

/// Named dashboard period presets matching `@reddb-io/design-system/data/dashboard-period`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardPeriodPreset {
    Last15min,
    Last1h,
    Last6h,
    Last24h,
    Last3d,
    Last7d,
    Last14d,
    Last30d,
    Last12m,
    Today,
    Yesterday,
    ThisWeek,
    ThisMonth,
    LastWeek,
    LastMonth,
    ThisQuarter,
    LastQuarter,
}

/// Dashboard period selection: preset, date range, or minute-bounded range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DashboardPeriod {
    Preset(DashboardPeriodPreset),
    DateRange {
        start: String,
        end: String,
    },
    MinuteRange {
        start: String,
        end: String,
        #[serde(rename = "startTime")]
        start_time: String,
        #[serde(rename = "endTime")]
        end_time: String,
    },
}

/// Resolved millisecond UTC bounds `[from_ms, to_ms)` returned by [`resolve_dashboard_period`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedPeriodBounds {
    pub from_ms: i64,
    pub to_ms: i64,
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Howard Hinnant civil-from-days conversion: days since Unix epoch (1970-01-01) -> `(year, month, day)`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

/// Howard Hinnant days-from-civil conversion: `(year, month, day)` -> days since Unix epoch.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Monday = 0, Tuesday = 1, ..., Sunday = 6 (1970-01-01 was Thursday = 3).
fn weekday_mon0(days_since_epoch: i64) -> i64 {
    (days_since_epoch + 3).rem_euclid(7)
}

fn subtract_months(year: i32, month: u32, day: u32, months: i32) -> (i32, u32, u32) {
    let total = year * 12 + (month as i32 - 1) - months;
    let next_year = total.div_euclid(12);
    let next_month = (total.rem_euclid(12) + 1) as u32;
    let next_day = day.min(days_in_month(next_year, next_month));
    (next_year, next_month, next_day)
}

fn parse_iso_date(input: &str) -> Result<(i32, u32, u32), String> {
    let parts: Vec<&str> = input.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("Invalid date: {input}"));
    }
    let year: i32 = parts[0]
        .parse()
        .map_err(|_| format!("Invalid date: {input}"))?;
    let month: u32 = parts[1]
        .parse()
        .map_err(|_| format!("Invalid date: {input}"))?;
    let day: u32 = parts[2]
        .parse()
        .map_err(|_| format!("Invalid date: {input}"))?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return Err(format!("Invalid date: {input}"));
    }
    Ok((year, month, day))
}

fn parse_hhmm(input: &str) -> Result<(u32, u32), String> {
    let b = input.as_bytes();
    if b.len() != 5 || b[2] != b':' || !b[0].is_ascii_digit() || !b[1].is_ascii_digit()
        || !b[3].is_ascii_digit()
        || !b[4].is_ascii_digit()
    {
        return Err("Enter a time in HH:MM format".to_owned());
    }
    let hour: u32 = input[..2].parse().unwrap_or(99);
    let minute: u32 = input[3..].parse().unwrap_or(99);
    if hour > 23 || minute > 59 {
        return Err("Enter a time in HH:MM format".to_owned());
    }
    Ok((hour, minute))
}

/// Resolves a [`DashboardPeriod`] relative to `now_ms` (UTC epoch milliseconds) and fixed
/// `tz_offset_minutes` (0 for UTC), matching `resolveDashboardPeriod` from the design system.
pub fn resolve_dashboard_period(
    period: &DashboardPeriod,
    now_ms: i64,
    tz_offset_minutes: i32,
) -> Result<ResolvedPeriodBounds, String> {
    const MINUTE_MS: i64 = 60_000;
    const HOUR_MS: i64 = 3_600_000;
    const DAY_MS: i64 = 86_400_000;
    let tz_ms = i64::from(tz_offset_minutes) * MINUTE_MS;

    let day_start_ms = |days: i64| days * DAY_MS - tz_ms;

    match period {
        DashboardPeriod::DateRange { start, end } => {
            let (sy, sm, sd) = parse_iso_date(start)?;
            let (ey, em, ed) = parse_iso_date(end)?;
            let s_days = days_from_civil(sy, sm, sd);
            let e_days = days_from_civil(ey, em, ed);
            if s_days > e_days {
                return Err("Period ends before its start".to_owned());
            }
            Ok(ResolvedPeriodBounds {
                from_ms: day_start_ms(s_days),
                to_ms: day_start_ms(e_days + 1),
            })
        }
        DashboardPeriod::MinuteRange {
            start,
            end,
            start_time,
            end_time,
        } => {
            let (sy, sm, sd) = parse_iso_date(start)?;
            let (ey, em, ed) = parse_iso_date(end)?;
            let (sh, smin) = parse_hhmm(start_time)?;
            let (eh, emin) = parse_hhmm(end_time)?;
            let start_ms = day_start_ms(days_from_civil(sy, sm, sd))
                + i64::from(sh) * HOUR_MS
                + i64::from(smin) * MINUTE_MS;
            let end_ms = day_start_ms(days_from_civil(ey, em, ed))
                + i64::from(eh) * HOUR_MS
                + i64::from(emin) * MINUTE_MS;
            if end_ms < start_ms {
                return Err("End time must follow start time".to_owned());
            }
            Ok(ResolvedPeriodBounds {
                from_ms: start_ms,
                to_ms: end_ms + MINUTE_MS,
            })
        }
        DashboardPeriod::Preset(preset) => {
            let local_ms = now_ms + tz_ms;
            let local_days = local_ms.div_euclid(DAY_MS);
            let local_rem_ms = local_ms.rem_euclid(DAY_MS);
            let (year, month, day) = civil_from_days(local_days);
            let monday_days = local_days - weekday_mon0(local_days);
            let quarter_month = 1 + 3 * ((month - 1) / 3);
            let quarter_days = days_from_civil(year, quarter_month, 1);

            let (from_ms, to_ms) = match preset {
                DashboardPeriodPreset::Last15min => (now_ms - 15 * MINUTE_MS, now_ms),
                DashboardPeriodPreset::Last1h => (now_ms - HOUR_MS, now_ms),
                DashboardPeriodPreset::Last6h => (now_ms - 6 * HOUR_MS, now_ms),
                DashboardPeriodPreset::Last24h => (now_ms - 24 * HOUR_MS, now_ms),
                DashboardPeriodPreset::Last3d => (now_ms - 3 * DAY_MS, now_ms),
                DashboardPeriodPreset::Last7d => (now_ms - 7 * DAY_MS, now_ms),
                DashboardPeriodPreset::Last14d => (now_ms - 14 * DAY_MS, now_ms),
                DashboardPeriodPreset::Last30d => (now_ms - 30 * DAY_MS, now_ms),
                DashboardPeriodPreset::Last12m => {
                    let (py, pm, pd) = subtract_months(year, month, day, 12);
                    let from = day_start_ms(days_from_civil(py, pm, pd)) + local_rem_ms;
                    (from, now_ms)
                }
                DashboardPeriodPreset::Today => (day_start_ms(local_days), now_ms),
                DashboardPeriodPreset::Yesterday => {
                    (day_start_ms(local_days - 1), day_start_ms(local_days))
                }
                DashboardPeriodPreset::ThisWeek => (day_start_ms(monday_days), now_ms),
                DashboardPeriodPreset::LastWeek => {
                    (day_start_ms(monday_days - 7), day_start_ms(monday_days))
                }
                DashboardPeriodPreset::ThisMonth => {
                    (day_start_ms(days_from_civil(year, month, 1)), now_ms)
                }
                DashboardPeriodPreset::LastMonth => {
                    let (py, pm, _) = subtract_months(year, month, 1, 1);
                    (
                        day_start_ms(days_from_civil(py, pm, 1)),
                        day_start_ms(days_from_civil(year, month, 1)),
                    )
                }
                DashboardPeriodPreset::ThisQuarter => (day_start_ms(quarter_days), now_ms),
                DashboardPeriodPreset::LastQuarter => {
                    let (py, pm, _) = subtract_months(year, quarter_month, 1, 3);
                    (
                        day_start_ms(days_from_civil(py, pm, 1)),
                        day_start_ms(quarter_days),
                    )
                }
            };
            Ok(ResolvedPeriodBounds { from_ms, to_ms })
        }
    }
}

/// Request payload sent to `sdk.api.session.stats(...)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatsParams {
    pub from: Option<i64>,
    pub to: i64,
    pub project: Option<String>,
    pub scope_directory: Option<String>,
    pub worktree: Option<String>,
    pub timezone: String,
    pub tools: String,
}

/// Range metadata returned by `sdk.api.session.stats(...)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatsRange {
    pub from: i64,
    pub to: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_directory: Option<String>,
}

/// Activity stats report returned by `sdk.api.session.stats(...)`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionStatsReport {
    pub range: SessionStatsRange,
    #[serde(default)]
    pub data: Value,
}

/// One entry in `sdk.api.server.attention(...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct AttentionEntry {
    pub session: SessionInfo,
    pub checkout: Option<String>,
    pub permissions: Vec<Value>,
    pub forms: Vec<Value>,
}

/// Payload returned by `sdk.api.server.attention(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttentionResponse {
    pub data: Vec<AttentionEntry>,
    pub unavailable: Vec<String>,
}

/// Request payload sent to `sdk.api.session.modelSessions(...)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSessionsParams {
    pub from: i64,
    pub to: i64,
    pub project: Option<String>,
    pub scope_directory: Option<String>,
    pub worktree: Option<String>,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    pub variant: Option<String>,
    pub before: Option<String>,
}

/// One page returned by `sdk.api.session.modelSessions(...)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelSessionsPage {
    pub data: Vec<SessionInfo>,
    pub next: Option<String>,
}

/// Worktree filter chip projection returned by [`HomeDrilldown::worktrees`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeDrilldownWorktree {
    pub directory: String,
    pub name: String,
    pub attention: Option<usize>,
}

/// Query status snapshot mirroring TanStack Query flags (`isPending`, `isError`, `data`).
#[derive(Clone, Debug, PartialEq)]
pub struct QueryState<T> {
    pub data: Option<T>,
    pub is_pending: bool,
    pub is_error: bool,
    pub error: Option<String>,
    pub stale: bool,
}

impl<T> Default for QueryState<T> {
    fn default() -> Self {
        Self {
            data: None,
            is_pending: true,
            is_error: false,
            error: None,
            stale: true,
        }
    }
}

/// Infinite query status snapshot for paginated model sessions.
#[derive(Clone, Debug, PartialEq)]
pub struct InfiniteQueryState<T> {
    pub pages: Vec<T>,
    pub next_cursor: Option<String>,
    pub is_pending: bool,
    pub is_fetching_next_page: bool,
    pub is_error: bool,
    pub error: Option<String>,
}

impl<T> Default for InfiniteQueryState<T> {
    fn default() -> Self {
        Self {
            pages: Vec::new(),
            next_cursor: None,
            is_pending: true,
            is_fetching_next_page: false,
            is_error: false,
            error: None,
        }
    }
}

/// Server API and local session/VCS read surface consumed by [`create_home_drilldown`].
pub trait HomeDrilldownApi: Send + Sync {
    fn session_stats(
        &self,
        params: SessionStatsParams,
    ) -> BoxFuture<Result<SessionStatsReport, String>>;
    fn session_active(&self) -> BoxFuture<Result<BTreeMap<String, Value>, String>>;
    fn server_attention(&self) -> BoxFuture<Result<AttentionResponse, String>>;
    fn session_get(&self, session_id: &str) -> BoxFuture<Result<SessionInfo, String>>;
    fn session_model_sessions(
        &self,
        params: ModelSessionsParams,
    ) -> BoxFuture<Result<ModelSessionsPage, String>>;
    fn cached_session(&self, session_id: &str) -> Option<SessionInfo>;
    fn vcs_branch(&self, directory: &str) -> Option<String>;
}

/// Dependencies for [`create_home_drilldown`].
pub struct CreateHomeDrilldownInput {
    pub home: HomeController,
    pub api: Arc<dyn HomeDrilldownApi>,
    pub timezone: Option<String>,
    pub tz_offset_minutes: Option<i32>,
    pub now: Option<ClockFn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WorktreeChoice {
    server: Option<ServerConnectionKey>,
    project: Option<String>,
    root: String,
}

struct HomeDrilldownState {
    choice: Option<WorktreeChoice>,
    filter: Option<HomeDrilldownFilter>,
    period: Option<DashboardPeriod>,
    stats: QueryState<SessionStatsReport>,
    active: QueryState<BTreeMap<String, Value>>,
    attention: QueryState<AttentionResponse>,
    headers: QueryState<Vec<SessionInfo>>,
    header_cache: HashMap<(Option<ServerConnectionKey>, String), SessionInfo>,
    model: InfiniteQueryState<ModelSessionsPage>,
    invalidated_active: u64,
    invalidated_attention: u64,
    unsubscribe: Option<UnsubscribeFn>,
}

impl Default for HomeDrilldownState {
    fn default() -> Self {
        Self {
            choice: None,
            filter: None,
            period: Some(DashboardPeriod::Preset(DashboardPeriodPreset::Last7d)),
            stats: QueryState::default(),
            active: QueryState::default(),
            attention: QueryState::default(),
            headers: QueryState::default(),
            header_cache: HashMap::new(),
            model: InfiniteQueryState::default(),
            invalidated_active: 0,
            invalidated_attention: 0,
            unsubscribe: None,
        }
    }
}

fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Headless Home drilldown controller matching `HomeDrilldown` in `home/drilldown.ts`.
#[derive(Clone)]
pub struct HomeDrilldown {
    home: HomeController,
    api: Arc<dyn HomeDrilldownApi>,
    timezone: String,
    tz_offset_minutes: i32,
    now: ClockFn,
    state: Arc<Mutex<HomeDrilldownState>>,
}

impl HomeDrilldown {
    pub fn host(&self) -> Option<ServerConnectionKey> {
        self.home
            .focused_server()
            .map(|conn| ServerConnection::key(&conn))
    }

    pub fn project(&self) -> Option<String> {
        self.home.selected_project().and_then(|p| p.id)
    }

    /// Opened folders can share the `"global"` project ID, or have no Git project ID at all.
    pub fn folder(&self) -> Option<String> {
        let proj = self.project();
        if proj.is_none() || proj.as_deref() == Some("global") {
            self.home.selection_value().directory
        } else {
            None
        }
    }

    pub fn roots(&self) -> Vec<String> {
        let Some(selected) = self.home.selected_project() else {
            return Vec::new();
        };
        let Some(ref project_id) = selected.id else {
            return Vec::new();
        };
        if project_id == "global" {
            return Vec::new();
        }
        let canonical = self.home.focused_server_ctx().and_then(|ctx| {
            ctx.sync()
                .data()
                .project
                .into_iter()
                .find(|item| item.id == *project_id)
                .map(|item| item.worktree)
        });
        let primary = canonical.unwrap_or_else(|| selected.worktree.clone());
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for dir in std::iter::once(primary).chain(selected.sandboxes) {
            if seen.insert(dir.clone()) {
                out.push(dir);
            }
        }
        out
    }

    pub fn worktree(&self) -> Option<String> {
        let roots = self.roots();
        if roots.len() <= 1 {
            return None;
        }
        let current = self.state.lock().unwrap().choice.clone()?;
        if current.server == self.host()
            && current.project == self.project()
            && roots.contains(&current.root)
        {
            Some(current.root)
        } else {
            None
        }
    }

    pub fn choose_worktree(&self, root: Option<String>) {
        let choice = root.map(|r| WorktreeChoice {
            server: self.host(),
            project: self.project(),
            root: r,
        });
        self.state.lock().unwrap().choice = choice;
    }

    pub fn connected(&self) -> bool {
        self.home
            .focused_server_ctx()
            .is_some_and(|ctx| ctx.sdk().connection().status == ServerConnectionStatus::Connected)
    }

    pub fn filter(&self) -> Option<HomeDrilldownFilter> {
        self.state.lock().unwrap().filter.clone()
    }

    pub fn select(&self, filter: Option<HomeDrilldownFilter>) {
        let mut state = self.state.lock().unwrap();
        state.filter = filter;
        state.model = InfiniteQueryState::default();
    }

    pub fn period(&self) -> Option<DashboardPeriod> {
        self.state.lock().unwrap().period.clone()
    }

    pub fn set_period(&self, period: Option<DashboardPeriod>) {
        self.state.lock().unwrap().period = period;
    }

    pub fn timezone(&self) -> &str {
        &self.timezone
    }

    pub fn stats_state(&self) -> QueryState<SessionStatsReport> {
        self.state.lock().unwrap().stats.clone()
    }

    pub fn active_query_key(&self) -> (String, String) {
        let host = self
            .host()
            .map(|k| k.to_string())
            .unwrap_or_else(|| "undefined".to_owned());
        ("session-active".to_owned(), format!("{host}:"))
    }

    pub fn attention_query_key(&self) -> (String, Option<ServerConnectionKey>) {
        ("agents-attention".to_owned(), self.host())
    }

    pub fn active_invalidations(&self) -> u64 {
        self.state.lock().unwrap().invalidated_active
    }

    pub fn attention_invalidations(&self) -> u64 {
        self.state.lock().unwrap().invalidated_attention
    }

    /// Attaches the focused server's event listener for live execution/attention invalidations.
    pub fn bind_events(&self) {
        let prev = self.state.lock().unwrap().unsubscribe.take();
        if let Some(unsub) = prev {
            unsub();
        }
        let Some(ctx) = self.home.focused_server_ctx() else {
            return;
        };
        let state = Arc::clone(&self.state);
        let unsub = ctx.sdk().event().listen(move |event: &Arc<OpenCodeEvent>| {
            let mut guard = state.lock().unwrap();
            match event.r#type.as_str() {
                "session.execution.started"
                | "session.execution.succeeded"
                | "session.execution.failed"
                | "session.execution.interrupted" => {
                    guard.active.stale = true;
                    guard.invalidated_active += 1;
                }
                "permission.asked"
                | "permission.replied"
                | "form.created"
                | "form.replied"
                | "form.cancelled" => {
                    guard.attention.stale = true;
                    guard.invalidated_attention += 1;
                }
                _ => {}
            }
        });
        self.state.lock().unwrap().unsubscribe = Some(unsub);
    }

    /// Fetches activity stats for the current scope/period and validates server-applied worktree
    /// and scopeDirectory echo bounds.
    pub async fn fetch_stats(&self) -> Result<SessionStatsReport, String> {
        if !self.connected() {
            return Err("Server is not connected".to_owned());
        }
        let selection = self.period();
        let scope = self.project();
        let scope_directory = self.folder();
        let tree = self.worktree();
        let now_ms = (self.now)();

        let range = match selection.as_ref() {
            Some(period) => Some(resolve_dashboard_period(
                period,
                now_ms,
                self.tz_offset_minutes,
            )?),
            None => None,
        };

        let params = SessionStatsParams {
            from: range.map(|r| r.from_ms),
            to: range.map(|r| r.to_ms).unwrap_or(now_ms),
            project: scope,
            scope_directory: scope_directory.clone(),
            worktree: tree.clone(),
            timezone: self.timezone.clone(),
            tools: "none".to_owned(),
        };

        let result = self.api.session_stats(params).await.and_then(|report| {
            if let Some(ref requested_tree) = tree
                && report.range.worktree.as_deref() != Some(requested_tree.as_str())
            {
                return Err("The server did not apply the requested worktree".to_owned());
            }
            if let Some(ref requested_dir) = scope_directory
                && report.range.scope_directory.as_deref() != Some(requested_dir.as_str())
            {
                return Err("The server did not apply the requested session directory".to_owned());
            }
            Ok(report)
        });

        let mut guard = self.state.lock().unwrap();
        match &result {
            Ok(report) => {
                guard.stats = QueryState {
                    data: Some(report.clone()),
                    is_pending: false,
                    is_error: false,
                    error: None,
                    stale: false,
                };
            }
            Err(err) => {
                guard.stats.is_pending = false;
                guard.stats.is_error = true;
                guard.stats.error = Some(err.clone());
                guard.stats.stale = false;
            }
        }
        result
    }

    pub async fn fetch_active(&self) -> Result<BTreeMap<String, Value>, String> {
        if !self.connected() {
            return Err("Server is not connected".to_owned());
        }
        let result = self.api.session_active().await;
        {
            let mut guard = self.state.lock().unwrap();
            match &result {
                Ok(data) => {
                    guard.active = QueryState {
                        data: Some(data.clone()),
                        is_pending: false,
                        is_error: false,
                        error: None,
                        stale: false,
                    };
                }
                Err(err) => {
                    guard.active.is_pending = false;
                    guard.active.is_error = true;
                    guard.active.error = Some(err.clone());
                    guard.active.stale = false;
                }
            }
        }
        if result.is_ok() {
            let _ = self.fetch_missing_headers().await;
        }
        result
    }

    pub async fn fetch_attention(&self) -> Result<AttentionResponse, String> {
        if !self.connected() {
            return Err("Server is not connected".to_owned());
        }
        let result = self.api.server_attention().await;
        let mut guard = self.state.lock().unwrap();
        match &result {
            Ok(data) => {
                guard.attention = QueryState {
                    data: Some(data.clone()),
                    is_pending: false,
                    is_error: false,
                    error: None,
                    stale: false,
                };
            }
            Err(err) => {
                guard.attention.is_pending = false;
                guard.attention.is_error = true;
                guard.attention.error = Some(err.clone());
                guard.attention.stale = false;
            }
        }
        result
    }

    pub fn active_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .state
            .lock()
            .unwrap()
            .active
            .data
            .as_ref()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        ids.sort();
        ids
    }

    pub fn missing_ids(&self) -> Vec<String> {
        self.active_ids()
            .into_iter()
            .filter(|id| self.api.cached_session(id).is_none())
            .collect()
    }

    pub async fn fetch_missing_headers(&self) -> Result<Vec<SessionInfo>, String> {
        if !self.connected() {
            return Err("Server is not connected".to_owned());
        }
        let entries = self.missing_ids();
        if entries.is_empty() {
            let mut guard = self.state.lock().unwrap();
            guard.headers = QueryState {
                data: Some(Vec::new()),
                is_pending: false,
                is_error: false,
                error: None,
                stale: false,
            };
            return Ok(Vec::new());
        }

        let server = self.host();
        let mut rows = Vec::with_capacity(entries.len());
        for id in entries {
            let cached = self
                .state
                .lock()
                .unwrap()
                .header_cache
                .get(&(server.clone(), id.clone()))
                .cloned();
            let session = match cached {
                Some(hit) => hit,
                None => match self.api.session_get(&id).await {
                    Ok(fetched) => {
                        self.state
                            .lock()
                            .unwrap()
                            .header_cache
                            .insert((server.clone(), id), fetched.clone());
                        fetched
                    }
                    Err(err) => {
                        let mut guard = self.state.lock().unwrap();
                        guard.headers.is_pending = false;
                        guard.headers.is_error = true;
                        guard.headers.error = Some(err.clone());
                        return Err(err);
                    }
                },
            };
            rows.push(session);
        }

        let mut guard = self.state.lock().unwrap();
        guard.headers = QueryState {
            data: Some(rows.clone()),
            is_pending: false,
            is_error: false,
            error: None,
            stale: false,
        };
        Ok(rows)
    }

    fn in_project(&self, session: &SessionInfo) -> bool {
        let proj = self.project();
        let folder = self.folder();
        proj.as_deref()
            .is_none_or(|p| session.project_id.0 == p)
            && folder
                .as_deref()
                .is_none_or(|f| same_directory(f, session.location.directory.as_str()))
    }

    fn pending_checkouts(&self) -> HashMap<String, String> {
        let guard = self.state.lock().unwrap();
        guard
            .attention
            .data
            .as_ref()
            .map(|res| {
                res.data
                    .iter()
                    .filter_map(|entry| {
                        entry
                            .checkout
                            .as_ref()
                            .map(|c| (entry.session.id.as_str().to_owned(), c.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn owner(&self, session: &SessionInfo, roots: &[String]) -> Option<String> {
        if let Some(found) = owning_worktree(session.location.directory.as_str(), roots) {
            return Some(found.to_owned());
        }
        let checkouts = self.pending_checkouts();
        let checkout = checkouts.get(session.id.as_str())?;
        roots
            .iter()
            .find(|root| same_directory(root, checkout))
            .cloned()
    }

    pub fn matches(&self, session: &SessionInfo) -> bool {
        if !self.in_project(session) {
            return false;
        }
        let Some(selected_tree) = self.worktree() else {
            return true;
        };
        let roots = self.roots();
        self.owner(session, &roots).as_deref() == Some(selected_tree.as_str())
    }

    fn running_sessions(&self) -> Vec<SessionInfo> {
        let known: HashMap<String, SessionInfo> = self
            .state
            .lock()
            .unwrap()
            .headers
            .data
            .as_ref()
            .map(|rows| {
                rows.iter()
                    .map(|s| (s.id.as_str().to_owned(), s.clone()))
                    .collect()
            })
            .unwrap_or_default();

        self.active_ids()
            .into_iter()
            .filter_map(|id| {
                let session = self
                    .api
                    .cached_session(&id)
                    .or_else(|| known.get(&id).cloned())?;
                self.matches(&session).then_some(session)
            })
            .collect()
    }

    fn needs_me(&self) -> Vec<SessionInfo> {
        let entries = self
            .state
            .lock()
            .unwrap()
            .attention
            .data
            .as_ref()
            .map(|res| res.data.clone())
            .unwrap_or_default();

        entries
            .into_iter()
            .filter(|entry| {
                (!entry.permissions.is_empty() || !entry.forms.is_empty())
                    && self.in_project(&entry.session)
            })
            .map(|entry| entry.session)
            .collect()
    }

    fn pending_by_tree(&self) -> HashMap<String, usize> {
        let roots = self.roots();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for session in self.needs_me() {
            if let Some(root) = self.owner(&session, &roots) {
                *counts.entry(root).or_insert(0) += 1;
            }
        }
        counts
    }

    fn waiting_sessions(&self) -> Vec<SessionInfo> {
        self.needs_me()
            .into_iter()
            .filter(|s| self.matches(s))
            .collect()
    }

    fn running_pending(&self) -> bool {
        let guard = self.state.lock().unwrap();
        let missing_any = !self.missing_ids_with(&guard).is_empty();
        guard.active.is_pending || (missing_any && guard.headers.is_pending)
    }

    fn running_error(&self) -> bool {
        let guard = self.state.lock().unwrap();
        let missing_any = !self.missing_ids_with(&guard).is_empty();
        guard.active.is_error || (missing_any && guard.headers.is_error)
    }

    fn missing_ids_with(&self, guard: &HomeDrilldownState) -> Vec<String> {
        guard
            .active
            .data
            .as_ref()
            .map(|m| {
                m.keys()
                    .filter(|id| self.api.cached_session(id).is_none())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn is_partial_attention(&self) -> bool {
        self.state
            .lock()
            .unwrap()
            .attention
            .data
            .as_ref()
            .is_some_and(|res| !res.unavailable.is_empty())
    }

    pub fn worktrees(&self) -> Vec<HomeDrilldownWorktree> {
        let roots = self.roots();
        let connected = self.connected();
        let (att_pending, att_error, partial) = {
            let guard = self.state.lock().unwrap();
            (
                guard.attention.is_pending,
                guard.attention.is_error,
                guard
                    .attention
                    .data
                    .as_ref()
                    .is_some_and(|res| !res.unavailable.is_empty()),
            )
        };
        let counts = if connected && !att_pending && !att_error && !partial {
            Some(self.pending_by_tree())
        } else {
            None
        };

        roots
            .into_iter()
            .map(|directory| {
                let branch = self
                    .api
                    .vcs_branch(&directory)
                    .filter(|b| !b.is_empty());
                let name = branch.unwrap_or_else(|| {
                    let filename = get_filename(Some(&directory));
                    if filename.is_empty() {
                        directory.clone()
                    } else {
                        filename
                    }
                });
                let attention = counts
                    .as_ref()
                    .map(|map| map.get(&directory).copied().unwrap_or(0));
                HomeDrilldownWorktree {
                    directory,
                    name,
                    attention,
                }
            })
            .collect()
    }

    pub fn running_count(&self) -> Option<usize> {
        if self.connected() && !self.running_pending() && !self.running_error() {
            Some(self.running_sessions().len())
        } else {
            None
        }
    }

    pub fn attention_count(&self) -> Option<usize> {
        let (pending, error, partial) = {
            let guard = self.state.lock().unwrap();
            (
                guard.attention.is_pending,
                guard.attention.is_error,
                guard
                    .attention
                    .data
                    .as_ref()
                    .is_some_and(|res| !res.unavailable.is_empty()),
            )
        };
        if self.connected() && !pending && !error && !partial {
            Some(self.waiting_sessions().len())
        } else {
            None
        }
    }

    pub fn sessions(&self) -> Vec<SessionInfo> {
        if !self.connected() {
            return Vec::new();
        }
        match self.filter() {
            Some(HomeDrilldownFilter::Running) => self.running_sessions(),
            Some(HomeDrilldownFilter::Attention) => self.waiting_sessions(),
            _ => self
                .state
                .lock()
                .unwrap()
                .model
                .pages
                .iter()
                .flat_map(|page| page.data.iter().cloned())
                .collect(),
        }
    }

    pub fn pending(&self) -> bool {
        if !self.connected() {
            return false;
        }
        match self.filter() {
            Some(HomeDrilldownFilter::Running) => self.running_pending(),
            Some(HomeDrilldownFilter::Attention) => self.state.lock().unwrap().attention.is_pending,
            _ => {
                let guard = self.state.lock().unwrap();
                guard.stats.is_pending || (!guard.stats.is_error && guard.model.is_pending)
            }
        }
    }

    pub fn error(&self) -> bool {
        if !self.connected() {
            return true;
        }
        match self.filter() {
            Some(HomeDrilldownFilter::Running) => self.running_error(),
            Some(HomeDrilldownFilter::Attention) => self.state.lock().unwrap().attention.is_error,
            _ => {
                let guard = self.state.lock().unwrap();
                guard.stats.is_error || guard.model.is_error
            }
        }
    }

    pub fn partial(&self) -> bool {
        self.filter() == Some(HomeDrilldownFilter::Attention) && self.is_partial_attention()
    }

    pub fn more(&self) -> bool {
        matches!(self.filter(), Some(HomeDrilldownFilter::Model(_)))
            && self.state.lock().unwrap().model.next_cursor.is_some()
    }

    pub fn loading_more(&self) -> bool {
        self.state.lock().unwrap().model.is_fetching_next_page
    }

    /// Loads the first page of model sessions (when `filter` is `Model` and stats range is ready).
    pub async fn fetch_model_sessions(&self) -> Result<ModelSessionsPage, String> {
        self.fetch_model_page(None, false).await
    }

    /// Loads the next page of model sessions using the stored `next` cursor (`next()` in TS).
    pub async fn next(&self) -> Result<Option<ModelSessionsPage>, String> {
        let cursor = self.state.lock().unwrap().model.next_cursor.clone();
        let Some(before) = cursor else {
            return Ok(None);
        };
        self.fetch_model_page(Some(before), true).await.map(Some)
    }

    async fn fetch_model_page(
        &self,
        before: Option<String>,
        append: bool,
    ) -> Result<ModelSessionsPage, String> {
        if !self.connected() {
            return Err("Server is not connected".to_owned());
        }
        let Some(HomeDrilldownFilter::Model(model_ref)) = self.filter() else {
            return Err("No model filter selected".to_owned());
        };
        let (range, stats_errored) = {
            let guard = self.state.lock().unwrap();
            (
                guard.stats.data.as_ref().map(|r| r.range.clone()),
                guard.stats.is_error,
            )
        };
        let Some(range) = range.filter(|_| !stats_errored) else {
            return Err("Stats range is not ready".to_owned());
        };

        if append {
            self.state.lock().unwrap().model.is_fetching_next_page = true;
        }

        let params = ModelSessionsParams {
            from: range.from,
            to: range.to,
            project: self.project(),
            scope_directory: self.folder(),
            worktree: self.worktree(),
            provider_id: model_ref.provider_id.as_str().to_owned(),
            model_id: model_ref.id.as_str().to_owned(),
            variant: model_ref.variant.map(|v| v.as_str().to_owned()),
            before,
        };

        let result = self.api.session_model_sessions(params).await;
        let mut guard = self.state.lock().unwrap();
        guard.model.is_fetching_next_page = false;
        guard.model.is_pending = false;
        match &result {
            Ok(page) => {
                if !append {
                    guard.model.pages.clear();
                }
                guard.model.pages.push(page.clone());
                guard.model.next_cursor = page.next.clone();
                guard.model.is_error = false;
                guard.model.error = None;
            }
            Err(err) => {
                guard.model.is_error = true;
                guard.model.error = Some(err.clone());
            }
        }
        result
    }

    /// Retries the currently failing query matching the active filter (`retry()` in TS).
    pub async fn retry(&self) {
        match self.filter() {
            Some(HomeDrilldownFilter::Attention) => {
                let _ = self.fetch_attention().await;
            }
            Some(HomeDrilldownFilter::Running) => {
                let _ = self.fetch_active().await;
                if !self.missing_ids().is_empty() {
                    let _ = self.fetch_missing_headers().await;
                }
            }
            _ => {
                let stats_errored = self.state.lock().unwrap().stats.is_error;
                if stats_errored {
                    let _ = self.fetch_stats().await;
                } else {
                    let _ = self.fetch_model_sessions().await;
                }
            }
        }
    }

    pub fn dispose(&self) {
        if let Some(unsub) = self.state.lock().unwrap().unsubscribe.take() {
            unsub();
        }
    }
}

/// Builds a [`HomeDrilldown`] controller mirroring `createHomeDrilldown`.
pub fn create_home_drilldown(input: CreateHomeDrilldownInput) -> HomeDrilldown {
    let drilldown = HomeDrilldown {
        home: input.home,
        api: input.api,
        timezone: input.timezone.unwrap_or_else(|| "UTC".to_owned()),
        tz_offset_minutes: input.tz_offset_minutes.unwrap_or(0),
        now: input.now.unwrap_or_else(|| Arc::new(system_now_ms)),
        state: Arc::new(Mutex::new(HomeDrilldownState::default())),
    };
    drilldown.bind_events();
    drilldown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::model::{CreateHomeControllerInput, HomeSessionEffects, create_home_controller};
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::platform::platform::PlatformKind;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{
        ServerConnectionAny, ServersRegistryOptions, create_servers_registry,
    };
    use crate::runtime::server::runtime::{GlobalRuntime, GlobalRuntimeConfig};
    use crate::runtime::server::types::Project;
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::state::layout::{HomeProjectSelection, LayoutController, initial_layout};
    use crate::shell::tabs::tabs::TabsController;
    use serde_json::json;

    fn http_server(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn make_session(id: &str, project_id: &str, dir: &str) -> SessionInfo {
        let sid: SessionID = serde_json::from_value(Value::String(id.to_owned())).unwrap();
        SessionInfo {
            id: sid,
            parent_id: None,
            fork: None,
            project_id: project::ID::new(project_id),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(10),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(id.to_owned()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(dir),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    #[derive(Default)]
    struct MockDrilldownApi {
        stats_override: Mutex<Option<Result<SessionStatsReport, String>>>,
        active_map: Mutex<BTreeMap<String, Value>>,
        attention_resp: Mutex<AttentionResponse>,
        cached_sessions: Mutex<HashMap<String, SessionInfo>>,
        fetched_sessions: Mutex<HashMap<String, SessionInfo>>,
        model_pages: Mutex<HashMap<Option<String>, ModelSessionsPage>>,
        branches: Mutex<HashMap<String, String>>,
        header_fetch_count: Mutex<usize>,
    }

    impl HomeDrilldownApi for MockDrilldownApi {
        fn session_stats(
            &self,
            params: SessionStatsParams,
        ) -> BoxFuture<Result<SessionStatsReport, String>> {
            let override_res = self.stats_override.lock().unwrap().clone();
            Box::pin(async move {
                if let Some(res) = override_res {
                    return res;
                }
                Ok(SessionStatsReport {
                    range: SessionStatsRange {
                        from: params.from.unwrap_or(0),
                        to: params.to,
                        worktree: params.worktree,
                        scope_directory: params.scope_directory,
                    },
                    data: json!({}),
                })
            })
        }

        fn session_active(&self) -> BoxFuture<Result<BTreeMap<String, Value>, String>> {
            let data = self.active_map.lock().unwrap().clone();
            Box::pin(async move { Ok(data) })
        }

        fn server_attention(&self) -> BoxFuture<Result<AttentionResponse, String>> {
            let data = self.attention_resp.lock().unwrap().clone();
            Box::pin(async move { Ok(data) })
        }

        fn session_get(&self, session_id: &str) -> BoxFuture<Result<SessionInfo, String>> {
            *self.header_fetch_count.lock().unwrap() += 1;
            let found = self.fetched_sessions.lock().unwrap().get(session_id).cloned();
            Box::pin(async move { found.ok_or_else(|| "not found".to_owned()) })
        }

        fn session_model_sessions(
            &self,
            params: ModelSessionsParams,
        ) -> BoxFuture<Result<ModelSessionsPage, String>> {
            let page = self
                .model_pages
                .lock()
                .unwrap()
                .get(&params.before)
                .cloned()
                .unwrap_or_default();
            Box::pin(async move { Ok(page) })
        }

        fn cached_session(&self, session_id: &str) -> Option<SessionInfo> {
            self.cached_sessions.lock().unwrap().get(session_id).cloned()
        }

        fn vcs_branch(&self, directory: &str) -> Option<String> {
            self.branches.lock().unwrap().get(directory).cloned()
        }
    }

    #[test]
    fn resolves_dashboard_period_presets_and_custom_ranges() {
        // 2026-04-15T12:00:00Z (Wednesday)
        let now_ms = days_from_civil(2026, 4, 15) * 86_400_000 + 12 * 3_600_000;

        let last_7d = resolve_dashboard_period(
            &DashboardPeriod::Preset(DashboardPeriodPreset::Last7d),
            now_ms,
            0,
        )
        .unwrap();
        assert_eq!(last_7d.to_ms - last_7d.from_ms, 7 * 86_400_000);

        let this_week = resolve_dashboard_period(
            &DashboardPeriod::Preset(DashboardPeriodPreset::ThisWeek),
            now_ms,
            0,
        )
        .unwrap();
        assert_eq!(this_week.from_ms, days_from_civil(2026, 4, 13) * 86_400_000);
        assert_eq!(this_week.to_ms, now_ms);

        let date_range = resolve_dashboard_period(
            &DashboardPeriod::DateRange {
                start: "2026-04-01".to_owned(),
                end: "2026-04-02".to_owned(),
            },
            now_ms,
            0,
        )
        .unwrap();
        assert_eq!(date_range.from_ms, days_from_civil(2026, 4, 1) * 86_400_000);
        assert_eq!(date_range.to_ms, days_from_civil(2026, 4, 3) * 86_400_000);

        assert!(
            resolve_dashboard_period(
                &DashboardPeriod::DateRange {
                    start: "2026-04-05".to_owned(),
                    end: "2026-04-02".to_owned(),
                },
                now_ms,
                0,
            )
            .is_err()
        );

        let minute_range = resolve_dashboard_period(
            &DashboardPeriod::MinuteRange {
                start: "2026-04-10".to_owned(),
                end: "2026-04-10".to_owned(),
                start_time: "09:30".to_owned(),
                end_time: "10:00".to_owned(),
            },
            now_ms,
            0,
        )
        .unwrap();
        assert_eq!(minute_range.to_ms - minute_range.from_ms, 31 * 60_000);
    }

    #[tokio::test]
    async fn manages_worktree_scoping_active_attention_counts_events_and_model_pagination() {
        let srv = http_server("http://127.0.0.1:4096");
        let key = ServerConnection::key(&srv);
        let servers = Arc::new(create_servers_registry(ServersRegistryOptions {
            canonical_local_server: None,
            servers: vec![srv.clone()],
            initial_state: Default::default(),
            hydrated: true,
        }));
        let global = GlobalRuntime::new(GlobalRuntimeConfig {
            owner_id: Some(1),
            servers: Arc::clone(&servers),
            language: LanguageContext::default(),
            timeline_detail: None,
            platform_kind: PlatformKind::Desktop,
            window_id: None,
            version: None,
            storage: None,
            fetch: None,
            initial_models: None,
            on_toast: None,
            api_factory: None,
            data_factory: None,
            persist_factory: None,
            now: None,
        })
        .unwrap();

        let ctx = global.ensure_server_ctx(&srv);
        ctx.sync().set(|store| {
            store.project.push(Project {
                id: "prj_1".to_owned(),
                worktree: "/repo/main".to_owned(),
                sandboxes: vec!["/repo/trees/feat".to_owned()],
                ..Project::default()
            });
        });
        ctx.projects().open("/repo/main");
        ctx.sdk()
            .set_connection_state(ServerConnectionStatus::Connected, 0, None);

        let mut layout_state = initial_layout(Some(key.clone()));
        layout_state.home.selection = HomeProjectSelection {
            server: Some(key),
            directory: Some("/repo/main".to_owned()),
        };
        let home = create_home_controller(CreateHomeControllerInput {
            layout: Arc::new(Mutex::new(LayoutController::new(layout_state))),
            global,
            servers,
            tabs: Arc::new(Mutex::new(TabsController::new())),
            effects: HomeSessionEffects::default(),
        });

        let ses_main = make_session("ses_main", "prj_1", "/repo/main/src");
        let ses_feat = make_session("ses_feat", "prj_1", "/repo/trees/feat/pkg");
        let ses_other = make_session("ses_other", "prj_2", "/other");

        let api = Arc::new(MockDrilldownApi::default());
        api.branches
            .lock()
            .unwrap()
            .insert("/repo/main".to_owned(), "main".to_owned());
        api.cached_sessions
            .lock()
            .unwrap()
            .insert("ses_main".to_owned(), ses_main.clone());
        api.fetched_sessions
            .lock()
            .unwrap()
            .insert("ses_feat".to_owned(), ses_feat.clone());
        api.active_map
            .lock()
            .unwrap()
            .insert("ses_main".to_owned(), json!(true));
        api.active_map
            .lock()
            .unwrap()
            .insert("ses_feat".to_owned(), json!(true));
        *api.attention_resp.lock().unwrap() = AttentionResponse {
            data: vec![
                AttentionEntry {
                    session: ses_feat.clone(),
                    checkout: Some("/repo/trees/feat".to_owned()),
                    permissions: vec![json!({"id": "p1"})],
                    forms: Vec::new(),
                },
                AttentionEntry {
                    session: ses_other,
                    checkout: None,
                    permissions: vec![json!({"id": "p2"})],
                    forms: Vec::new(),
                },
            ],
            unavailable: Vec::new(),
        };
        api.model_pages.lock().unwrap().insert(
            None,
            ModelSessionsPage {
                data: vec![ses_main.clone()],
                next: Some("cursor-2".to_owned()),
            },
        );
        api.model_pages.lock().unwrap().insert(
            Some("cursor-2".to_owned()),
            ModelSessionsPage {
                data: vec![ses_feat.clone()],
                next: None,
            },
        );

        let drilldown = create_home_drilldown(CreateHomeDrilldownInput {
            home,
            api: api.clone(),
            timezone: Some("UTC".to_owned()),
            tz_offset_minutes: Some(0),
            now: Some(Arc::new(|| 1_776_254_400_000)),
        });

        assert!(drilldown.connected());
        assert_eq!(drilldown.roots(), vec!["/repo/main", "/repo/trees/feat"]);

        // Fetch active (fetches only missing ses_feat header) and attention.
        drilldown.fetch_active().await.unwrap();
        drilldown.fetch_attention().await.unwrap();
        assert_eq!(*api.header_fetch_count.lock().unwrap(), 1);
        assert_eq!(drilldown.running_count(), Some(2));
        assert_eq!(drilldown.attention_count(), Some(1));

        let trees = drilldown.worktrees();
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].name, "main");
        assert_eq!(trees[0].attention, Some(0));
        assert_eq!(trees[1].name, "feat");
        assert_eq!(trees[1].attention, Some(1));

        // Choosing the feature worktree filters running and attention lists.
        drilldown.choose_worktree(Some("/repo/trees/feat".to_owned()));
        assert_eq!(drilldown.worktree().as_deref(), Some("/repo/trees/feat"));
        assert_eq!(drilldown.running_count(), Some(1));
        assert_eq!(drilldown.attention_count(), Some(1));

        drilldown.select(Some(HomeDrilldownFilter::Running));
        assert_eq!(drilldown.sessions().len(), 1);
        assert_eq!(drilldown.sessions()[0].id.as_str(), "ses_feat");

        // Stats validates that the server echoed back the requested worktree.
        drilldown.fetch_stats().await.unwrap();
        *api.stats_override.lock().unwrap() = Some(Ok(SessionStatsReport {
            range: SessionStatsRange {
                from: 0,
                to: 100,
                worktree: Some("/wrong".to_owned()),
                scope_directory: None,
            },
            data: json!({}),
        }));
        assert!(drilldown.fetch_stats().await.is_err());
        *api.stats_override.lock().unwrap() = None;
        drilldown.fetch_stats().await.unwrap();

        // Model filter paginates via `next()`.
        drilldown.select(Some(HomeDrilldownFilter::Model(
            ModelRef::parse("anthropic/claude-4").unwrap(),
        )));
        drilldown.fetch_model_sessions().await.unwrap();
        assert!(drilldown.more());
        assert_eq!(drilldown.sessions().len(), 1);
        drilldown.next().await.unwrap();
        assert!(!drilldown.more());
        assert_eq!(drilldown.sessions().len(), 2);

        // Server events invalidate active and attention queries respectively.
        ctx.sdk().publish_event(Arc::new(OpenCodeEvent {
            id: "ev-1".to_owned(),
            created: None,
            r#type: "session.execution.started".to_owned(),
            location: None,
            data: json!({}),
        }));
        ctx.sdk().publish_event(Arc::new(OpenCodeEvent {
            id: "ev-2".to_owned(),
            created: None,
            r#type: "permission.asked".to_owned(),
            location: None,
            data: json!({}),
        }));
        assert_eq!(drilldown.active_invalidations(), 1);
        assert_eq!(drilldown.attention_invalidations(), 1);

        drilldown.dispose();
    }
}
