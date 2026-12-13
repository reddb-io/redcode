//! 1:1 port of `packages/gui-extensions/src/wsl/model.ts`.

use super::contract::{
    WslInstalledDistro, WslJob, WslOnlineDistro, WslOpencodeCheck, WslServersState,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::future::Future;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddServerText {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<BTreeMap<String, String>>,
}

impl AddServerText {
    pub fn key(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            params: None,
        }
    }

    pub fn with_param(
        key: impl Into<String>,
        param_key: impl Into<String>,
        param_value: impl Into<String>,
    ) -> Self {
        let mut params = BTreeMap::new();
        params.insert(param_key.into(), param_value.into());
        Self {
            key: key.into(),
            params: Some(params),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DistroStatusTone {
    Success,
    Warning,
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistroStatus {
    pub label: AddServerText,
    pub tone: DistroStatusTone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AddServerPrimaryButtonVariant {
    Neutral,
    Contrast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddServerPrimaryButtonAction {
    InstallOpencode,
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddServerPrimaryButton {
    pub variant: AddServerPrimaryButtonVariant,
    pub label: AddServerText,
    pub disabled: bool,
    pub action: Option<AddServerPrimaryButtonAction>,
    pub loading: bool,
    pub width: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AddServerRuntimeState {
    Loading,
    PendingRestart,
    Checking,
    Unavailable,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddableProbePlan {
    pub key: String,
    pub distros: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoProbePlan {
    Runtime,
    Distros,
}

impl AutoProbePlan {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Distros => "distros",
        }
    }

    pub const fn action(self) -> &'static str {
        match self {
            Self::Runtime => "probeRuntime",
            Self::Distros => "refreshDistros",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AddServerProbePlan {
    Auto { key: String, plan: AutoProbePlan },
    Addable { key: String, plan: AddableProbePlan },
}

impl AddServerProbePlan {
    pub fn key(&self) -> &str {
        match self {
            Self::Auto { key, .. } | Self::Addable { key, .. } => key,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WslAddServerView {
    Main,
    Catalog,
}

#[derive(Clone, Debug)]
pub struct AddServerViewModelInput<'a> {
    pub state: Option<&'a WslServersState>,
    pub view: WslAddServerView,
    pub selected_distro: Option<&'a str>,
    pub catalog_search: &'a str,
    pub catalog_target: Option<&'a str>,
    pub adding: bool,
    pub probing_addable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddServerViewModel {
    pub busy: bool,
    pub runtime_state: AddServerRuntimeState,
    pub visible_installed_distros: Vec<WslInstalledDistro>,
    pub visible_online_distros: Vec<WslOnlineDistro>,
    pub addable_installed_distros: Vec<WslInstalledDistro>,
    pub selected_distro: Option<String>,
    pub opencode_check: Option<WslOpencodeCheck>,
    pub wsl_ready: bool,
    pub distro_statuses: BTreeMap<String, DistroStatus>,
    pub primary_button: AddServerPrimaryButton,
    pub installable_distros: Vec<WslOnlineDistro>,
    pub filtered_installable_distros: Vec<WslOnlineDistro>,
    pub catalog_target: Option<String>,
    pub installing_catalog_distro: bool,
}

#[derive(Clone, Debug)]
pub struct AddableProbePlanInput<'a> {
    pub state: Option<&'a WslServersState>,
    pub view: WslAddServerView,
    pub adding: bool,
    pub selected_distro: Option<&'a str>,
    pub addable_installed_distros: &'a [WslInstalledDistro],
}

#[derive(Clone, Debug)]
pub struct AutoProbePlanInput<'a> {
    pub state: Option<&'a WslServersState>,
    pub busy: bool,
}

#[derive(Clone, Debug)]
pub struct AddServerProbePlanInput<'a> {
    pub state: Option<&'a WslServersState>,
    pub view: WslAddServerView,
    pub adding: bool,
    pub busy: bool,
    pub selected_distro: Option<&'a str>,
    pub addable_installed_distros: &'a [WslInstalledDistro],
}

pub(super) fn is_hidden_distro(name: &str) -> bool {
    name.eq_ignore_ascii_case("docker-desktop") || name.eq_ignore_ascii_case("docker-desktop-data")
}

pub fn wsl_opencode_action(check: Option<&WslOpencodeCheck>) -> Option<&'static str> {
    let check = check?;

    if check.resolved_path.as_deref().is_none_or(str::is_empty) {
        return Some("onboarding.installOpencode");
    }

    if check.matches_desktop == Some(false) {
        return Some("onboarding.updateOpencode");
    }

    None
}

pub fn wsl_distro_ready(state: Option<&WslServersState>, name: &str) -> bool {
    let Some(state) = state else {
        return false;
    };
    let Some(installed) = state.installed.iter().find(|item| item.name == name) else {
        return false;
    };
    let Some(probe) = state.distro_probes.get(name) else {
        return false;
    };

    if installed.version == Some(1) {
        return false;
    }

    probe.can_execute && probe.has_bash && probe.has_curl
}

pub fn add_server_view_model(input: &AddServerViewModelInput<'_>) -> AddServerViewModel {
    let state = input.state;
    let visible_installed_distros: Vec<WslInstalledDistro> = state
        .map(|s| {
            s.installed
                .iter()
                .filter(|item| !is_hidden_distro(&item.name))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let visible_online_distros: Vec<WslOnlineDistro> = state
        .map(|s| {
            s.online
                .iter()
                .filter(|item| !is_hidden_distro(&item.name))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let existing_server_distros: HashSet<&str> = state
        .map(|s| s.servers.iter().map(|item| item.config.distro.as_str()).collect())
        .unwrap_or_default();
    let addable_installed_distros: Vec<WslInstalledDistro> = visible_installed_distros
        .iter()
        .filter(|item| !existing_server_distros.contains(item.name.as_str()))
        .cloned()
        .collect();
    let selected_distro = add_server_selected_distro(
        input.selected_distro,
        &visible_installed_distros,
        &addable_installed_distros,
    );
    let opencode_check = selected_distro
        .as_deref()
        .and_then(|name| state.and_then(|s| s.opencode_checks.get(name)).cloned());
    let installable_distros =
        add_server_installable_distros(&visible_installed_distros, &visible_online_distros);
    let filtered_installable_distros =
        add_server_filtered_installable_distros(&installable_distros, input.catalog_search);
    let catalog_target =
        add_server_catalog_target(input.catalog_target, &filtered_installable_distros);
    let busy = state.is_some_and(|s| s.job.is_some()) || input.adding || input.probing_addable;

    let mut distro_statuses = BTreeMap::new();
    for item in &addable_installed_distros {
        if let Some(status) = add_server_distro_status(state, &item.name, input.probing_addable) {
            distro_statuses.insert(item.name.clone(), status);
        }
    }

    let primary_button = add_server_primary_button(
        state,
        selected_distro.as_deref(),
        opencode_check.as_ref(),
        input.adding,
        input.probing_addable,
    );

    AddServerViewModel {
        busy,
        runtime_state: add_server_runtime_state(state),
        visible_installed_distros,
        visible_online_distros,
        addable_installed_distros,
        selected_distro,
        opencode_check,
        wsl_ready: state
            .is_some_and(|s| s.runtime.as_ref().is_some_and(|r| r.available) && !s.pending_restart),
        distro_statuses,
        primary_button,
        installable_distros,
        filtered_installable_distros,
        catalog_target,
        installing_catalog_distro: matches!(
            state.and_then(|s| s.job.as_ref()),
            Some(WslJob::InstallDistro { .. })
        ),
    }
}

fn add_server_selected_distro(
    selected: Option<&str>,
    visible_installed_distros: &[WslInstalledDistro],
    addable_installed_distros: &[WslInstalledDistro],
) -> Option<String> {
    if let Some(selected) = selected.filter(|s| !s.is_empty())
        && addable_installed_distros
            .iter()
            .any(|item| item.name == selected && item.version != Some(1))
    {
        return Some(selected.to_owned());
    }

    if let Some(default_distro) = visible_installed_distros.iter().find(|item| item.is_default)
        && default_distro.version != Some(1)
        && addable_installed_distros
            .iter()
            .any(|item| item.name == default_distro.name)
    {
        return Some(default_distro.name.clone());
    }

    addable_installed_distros
        .iter()
        .find(|item| item.version != Some(1))
        .map(|item| item.name.clone())
}

fn add_server_runtime_state(state: Option<&WslServersState>) -> AddServerRuntimeState {
    let Some(state) = state else {
        return AddServerRuntimeState::Loading;
    };

    if state.pending_restart {
        return AddServerRuntimeState::PendingRestart;
    }

    let Some(runtime) = &state.runtime else {
        return AddServerRuntimeState::Checking;
    };

    if !runtime.available {
        return AddServerRuntimeState::Unavailable;
    }

    AddServerRuntimeState::Ready
}

fn is_job_probing_distro(job: Option<&WslJob>, name: &str) -> bool {
    matches!(
        job,
        Some(WslJob::ProbeAddable { distros, .. }) if distros.iter().any(|d| d == name)
    )
}

fn add_server_distro_status(
    state: Option<&WslServersState>,
    name: &str,
    probing_addable: bool,
) -> Option<DistroStatus> {
    let installed = state.and_then(|s| s.installed.iter().find(|item| item.name == name));

    if installed.is_some_and(|item| item.version == Some(1)) {
        return Some(DistroStatus {
            label: AddServerText::key("onboarding.distroStatus.unsupported"),
            tone: DistroStatusTone::Muted,
        });
    }

    let job = state.and_then(|s| s.job.as_ref());
    let probe = state.and_then(|s| s.distro_probes.get(name));

    let Some(probe) = probe else {
        if probing_addable || is_job_probing_distro(job, name) {
            return Some(checking_status());
        }
        return None;
    };

    if !probe.can_execute {
        if installed.is_none() {
            return Some(DistroStatus {
                label: AddServerText::with_param("onboarding.distroNotInstalled", "distro", name),
                tone: DistroStatusTone::Warning,
            });
        }
        return Some(DistroStatus {
            label: AddServerText::with_param("onboarding.openDistroOnce", "distro", name),
            tone: DistroStatusTone::Warning,
        });
    }

    if !probe.has_bash || !probe.has_curl {
        return Some(DistroStatus {
            label: AddServerText::key("onboarding.distroStatus.missingTools"),
            tone: DistroStatusTone::Warning,
        });
    }

    let Some(check) = state.and_then(|s| s.opencode_checks.get(name)) else {
        if probing_addable || is_job_probing_distro(job, name) {
            return Some(checking_status());
        }
        return None;
    };

    if check.matches_desktop == Some(false) {
        return Some(DistroStatus {
            label: AddServerText::key("onboarding.updateOpencode"),
            tone: DistroStatusTone::Warning,
        });
    }

    if check.resolved_path.as_deref().is_none_or(str::is_empty) {
        return Some(DistroStatus {
            label: AddServerText::key("onboarding.distroStatus.opencodeMissing"),
            tone: DistroStatusTone::Warning,
        });
    }

    if check.error.as_deref().is_some_and(|err| !err.is_empty()) {
        return Some(DistroStatus {
            label: AddServerText::key("onboarding.installOpencode"),
            tone: DistroStatusTone::Warning,
        });
    }

    Some(DistroStatus {
        label: AddServerText::key("onboarding.distroStatus.ready"),
        tone: DistroStatusTone::Success,
    })
}

fn checking_status() -> DistroStatus {
    DistroStatus {
        label: AddServerText::key("onboarding.distroStatus.checking"),
        tone: DistroStatusTone::Muted,
    }
}

fn add_server_primary_button(
    state: Option<&WslServersState>,
    selected_distro: Option<&str>,
    opencode_check: Option<&WslOpencodeCheck>,
    adding: bool,
    probing_addable: bool,
) -> AddServerPrimaryButton {
    let selected = selected_distro.filter(|s| !s.is_empty());
    let ready = selected.is_some_and(|name| wsl_distro_ready(state, name));
    let probing_selected =
        probing_addable && !add_server_selected_distro_settled(state, selected);

    let probing_opencode = probing_selected
        || (ready
            && (opencode_check.is_none()
                || selected.is_some_and(|name| {
                    is_job_probing_distro(state.and_then(|s| s.job.as_ref()), name)
                })));

    let installing_opencode = selected.is_some_and(|name| {
        matches!(
            state.and_then(|s| s.job.as_ref()),
            Some(WslJob::InstallOpencode { distro, .. }) if distro == name
        )
    });

    if !ready || probing_opencode {
        return AddServerPrimaryButton {
            variant: AddServerPrimaryButtonVariant::Contrast,
            label: if probing_selected {
                AddServerText::key("onboarding.distroStatus.checking")
            } else {
                AddServerText::key("server.add")
            },
            disabled: true,
            action: None,
            loading: probing_selected,
            width: None,
        };
    }

    if !add_server_opencode_ready(opencode_check) {
        let update = opencode_check.is_some_and(|check| {
            check.resolved_path.as_deref().is_some_and(|p| !p.is_empty())
                && check.matches_desktop == Some(false)
        });

        let label = if installing_opencode {
            AddServerText::key("onboarding.updatingOpencode")
        } else if update {
            AddServerText::key("onboarding.updateOpencode")
        } else {
            AddServerText::key("onboarding.installOpencode")
        };

        return AddServerPrimaryButton {
            variant: AddServerPrimaryButtonVariant::Neutral,
            label,
            disabled: state.is_some_and(|s| s.job.is_some()) || adding,
            action: Some(AddServerPrimaryButtonAction::InstallOpencode),
            loading: installing_opencode,
            width: Some(if update { "138px" } else { "129px" }.to_owned()),
        };
    }

    AddServerPrimaryButton {
        variant: AddServerPrimaryButtonVariant::Contrast,
        label: if adding {
            AddServerText::key("onboarding.adding")
        } else {
            AddServerText::key("server.add")
        },
        disabled: adding || state.is_some_and(|s| s.job.is_some()),
        action: Some(AddServerPrimaryButtonAction::Add),
        loading: adding,
        width: None,
    }
}

fn add_server_opencode_ready(check: Option<&WslOpencodeCheck>) -> bool {
    check.is_some_and(|c| {
        c.resolved_path.as_deref().is_some_and(|p| !p.is_empty())
            && c.matches_desktop != Some(false)
            && c.error.as_deref().is_none_or(str::is_empty)
    })
}

fn add_server_selected_distro_settled(
    state: Option<&WslServersState>,
    selected_distro: Option<&str>,
) -> bool {
    let Some(selected) = selected_distro.filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(state) = state else {
        return false;
    };
    let installed = state.installed.iter().find(|item| item.name == selected);

    if installed.is_some_and(|item| item.version == Some(1)) {
        return false;
    }

    if !state.distro_probes.contains_key(selected) {
        return false;
    }

    if !wsl_distro_ready(Some(state), selected) {
        return true;
    }

    state.opencode_checks.contains_key(selected)
}

fn is_versioned_ubuntu(name: &str) -> bool {
    name.strip_prefix("Ubuntu-")
        .and_then(|rest| rest.as_bytes().first())
        .is_some_and(u8::is_ascii_digit)
}

fn add_server_installable_distros(
    installed_distros: &[WslInstalledDistro],
    online_distros: &[WslOnlineDistro],
) -> Vec<WslOnlineDistro> {
    let installed: HashSet<&str> = installed_distros
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    let has_versioned_ubuntu = online_distros
        .iter()
        .any(|item| is_versioned_ubuntu(&item.name));

    online_distros
        .iter()
        .filter(|item| !installed.contains(item.name.as_str()))
        .filter(|item| item.name != "Ubuntu" || !has_versioned_ubuntu)
        .cloned()
        .collect()
}

/// Case-insensitive fuzzy subsequence scorer mirroring `fuzzysort.go` across `["label", "name"]`.
fn fuzzy_single_score(query: &str, target: &str) -> f64 {
    let q: Vec<char> = query.to_lowercase().chars().collect();
    let t: Vec<char> = target.to_lowercase().chars().collect();
    let m = q.len();
    let n = t.len();

    if m == 0 || n == 0 || m > n {
        return 0.0;
    }
    if q == t {
        return 1.0;
    }

    // Fast subsequence existence check.
    let mut qi = 0usize;
    for &ch in &t {
        if ch == q[qi] {
            qi += 1;
            if qi == m {
                break;
            }
        }
    }
    if qi < m {
        return 0.0;
    }

    let is_word_start: Vec<bool> = (0..n)
        .map(|j| {
            j == 0
                || matches!(
                    t[j - 1],
                    ' ' | '-' | '_' | '/' | '.' | ':' | '(' | ')' | '[' | ']'
                )
        })
        .collect();

    let mut prev: Vec<f64> = t
        .iter()
        .enumerate()
        .map(|(j, &ch)| {
            if ch != q[0] {
                f64::INFINITY
            } else if j == 0 {
                0.0
            } else if is_word_start[j] {
                j as f64 * 1.5
            } else {
                20.0 + j as f64 * 2.0
            }
        })
        .collect();

    for &q_ch in &q[1..] {
        let mut curr = vec![f64::INFINITY; n];
        for (j, slot) in curr.iter_mut().enumerate() {
            if t[j] != q_ch {
                continue;
            }
            let mut best = f64::INFINITY;
            for (k, &prev_cost) in prev.iter().enumerate().take(j) {
                if !prev_cost.is_finite() {
                    continue;
                }
                let step = if j == k + 1 {
                    0.0
                } else if is_word_start[j] {
                    4.0 + (j - k - 1) as f64
                } else {
                    25.0 + (j - k - 1) as f64 * 2.0
                };
                let candidate = prev_cost + step;
                if candidate < best {
                    best = candidate;
                }
            }
            *slot = best;
        }
        prev = curr;
    }

    let min_penalty = prev.into_iter().fold(f64::INFINITY, f64::min);
    if !min_penalty.is_finite() {
        return 0.0;
    }

    let total_penalty = min_penalty + (n - m) as f64 * 0.5;
    let scale = m as f64 * 4.0 + 4.0;
    1.0 / (1.0 + total_penalty / scale)
}

fn add_server_filtered_installable_distros(
    installable_distros: &[WslOnlineDistro],
    search: &str,
) -> Vec<WslOnlineDistro> {
    let query = search.trim();

    if query.is_empty() {
        return installable_distros.to_vec();
    }

    let mut scored: Vec<(f64, usize, &WslOnlineDistro)> = installable_distros
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let label_score = fuzzy_single_score(query, &item.label);
            let name_score = fuzzy_single_score(query, &item.name);
            let best = label_score.max(name_score);
            (best > 0.0).then_some((best, index, item))
        })
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, item)| item.clone()).collect()
}

fn add_server_catalog_target(
    target: Option<&str>,
    distros: &[WslOnlineDistro],
) -> Option<String> {
    if let Some(target) = target.filter(|s| !s.is_empty())
        && distros.iter().any(|item| item.name == target)
    {
        return Some(target.to_owned());
    }

    distros.first().map(|item| item.name.clone())
}

pub fn addable_probe_plan(input: &AddableProbePlanInput<'_>) -> Option<AddableProbePlan> {
    let state = input.state?;

    if !state.runtime.as_ref().is_some_and(|r| r.available)
        || state.pending_restart
        || input.view != WslAddServerView::Main
        || input.adding
    {
        return None;
    }

    if state.job.is_some() {
        return None;
    }

    let ordered: Vec<&WslInstalledDistro> = match input.selected_distro.filter(|s| !s.is_empty()) {
        Some(selected) => input
            .addable_installed_distros
            .iter()
            .filter(|item| item.name == selected)
            .chain(
                input
                    .addable_installed_distros
                    .iter()
                    .filter(|item| item.name != selected),
            )
            .collect(),
        None => input.addable_installed_distros.iter().collect(),
    };

    let mut pending = Vec::new();
    for item in &ordered {
        if item.version == Some(1) {
            continue;
        }
        if !state.distro_probes.contains_key(&item.name) {
            pending.push(format!("distro:{}", item.name));
        } else if wsl_distro_ready(Some(state), &item.name)
            && !state.opencode_checks.contains_key(&item.name)
        {
            pending.push(format!("opencode:{}", item.name));
        }
    }

    if pending.is_empty() {
        return None;
    }

    let distros = ordered
        .into_iter()
        .filter(|item| item.version != Some(1))
        .map(|item| item.name.clone())
        .collect();

    Some(AddableProbePlan {
        key: pending.join("|"),
        distros,
    })
}

pub fn auto_probe_plan(input: &AutoProbePlanInput<'_>) -> Option<AutoProbePlan> {
    let state = input.state?;

    if input.busy || state.pending_restart {
        return None;
    }

    let Some(runtime) = &state.runtime else {
        return Some(AutoProbePlan::Runtime);
    };

    if !runtime.available {
        return None;
    }

    if !state.installed.is_empty() || !state.online.is_empty() {
        return None;
    }

    Some(AutoProbePlan::Distros)
}

pub fn add_server_probe_plan(input: &AddServerProbePlanInput<'_>) -> Option<AddServerProbePlan> {
    if let Some(auto) = auto_probe_plan(&AutoProbePlanInput {
        state: input.state,
        busy: input.busy,
    }) {
        return Some(AddServerProbePlan::Auto {
            key: format!("auto:{}", auto.key()),
            plan: auto,
        });
    }

    let addable = addable_probe_plan(&AddableProbePlanInput {
        state: input.state,
        view: input.view,
        adding: input.adding,
        selected_distro: input.selected_distro,
        addable_installed_distros: input.addable_installed_distros,
    })?;

    Some(AddServerProbePlan::Addable {
        key: format!("addable:{}", addable.key),
        plan: addable,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeFailureGate {
    failed: Option<String>,
}

impl ProbeFailureGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn accepts(&self, key: &str) -> bool {
        self.failed.as_deref() != Some(key)
    }

    pub fn settle(&mut self, key: &str, succeeded: bool) {
        if !succeeded {
            self.failed = Some(key.to_owned());
        }
    }

    pub fn reset(&mut self) {
        self.failed = None;
    }
}

pub fn create_probe_failure_gate() -> ProbeFailureGate {
    ProbeFailureGate::new()
}

pub async fn run_addable_probe_plan<F, Fut>(plan: &AddableProbePlan, probe_addable: F)
where
    F: FnOnce(Vec<String>) -> Fut,
    Fut: Future<Output = ()>,
{
    probe_addable(plan.distros.clone()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::wsl::contract::{
        WslDistroProbe, WslRuntimeCheck, WslServerConfig, WslServerItem, WslServerRuntime,
    };

    fn installed(name: &str, version: Option<i32>, is_default: bool) -> WslInstalledDistro {
        WslInstalledDistro {
            name: name.to_owned(),
            version,
            is_default,
        }
    }

    fn online(name: &str, label: &str) -> WslOnlineDistro {
        WslOnlineDistro {
            name: name.to_owned(),
            label: label.to_owned(),
        }
    }

    fn probe(name: &str, can_execute: bool, has_bash: bool, has_curl: bool) -> WslDistroProbe {
        WslDistroProbe {
            name: name.to_owned(),
            can_execute,
            has_bash,
            has_curl,
            error: None,
        }
    }

    fn check(
        distro: &str,
        resolved_path: Option<&str>,
        matches_desktop: Option<bool>,
        error: Option<&str>,
    ) -> WslOpencodeCheck {
        WslOpencodeCheck {
            distro: distro.to_owned(),
            resolved_path: resolved_path.map(str::to_owned),
            version: None,
            expected_version: None,
            matches_desktop,
            error: error.map(str::to_owned),
        }
    }

    fn ready_state() -> WslServersState {
        WslServersState {
            runtime: Some(WslRuntimeCheck {
                available: true,
                version: Some("2.0.0".to_owned()),
                error: None,
            }),
            ..WslServersState::default()
        }
    }

    #[test]
    fn wsl_opencode_action_distinguishes_missing_outdated_and_current() {
        assert_eq!(wsl_opencode_action(None), None);
        assert_eq!(
            wsl_opencode_action(Some(&check("Ubuntu", None, None, None))),
            Some("onboarding.installOpencode")
        );
        assert_eq!(
            wsl_opencode_action(Some(&check("Ubuntu", Some(""), Some(false), None))),
            Some("onboarding.installOpencode")
        );
        assert_eq!(
            wsl_opencode_action(Some(&check(
                "Ubuntu",
                Some("/usr/local/bin/redcode"),
                Some(false),
                None
            ))),
            Some("onboarding.updateOpencode")
        );
        assert_eq!(
            wsl_opencode_action(Some(&check(
                "Ubuntu",
                Some("/usr/local/bin/redcode"),
                Some(true),
                None
            ))),
            None
        );
    }

    #[test]
    fn wsl_distro_ready_requires_wsl2_and_all_tools() {
        let mut state = ready_state();
        state.installed = vec![
            installed("Ubuntu", Some(2), true),
            installed("Legacy", Some(1), false),
        ];
        state
            .distro_probes
            .insert("Ubuntu".to_owned(), probe("Ubuntu", true, true, true));
        state
            .distro_probes
            .insert("Legacy".to_owned(), probe("Legacy", true, true, true));

        assert!(!wsl_distro_ready(None, "Ubuntu"));
        assert!(wsl_distro_ready(Some(&state), "Ubuntu"));
        assert!(!wsl_distro_ready(Some(&state), "Legacy"));
        assert!(!wsl_distro_ready(Some(&state), "Missing"));

        state
            .distro_probes
            .insert("Ubuntu".to_owned(), probe("Ubuntu", true, true, false));
        assert!(!wsl_distro_ready(Some(&state), "Ubuntu"));
    }

    #[test]
    fn view_model_filters_docker_distros_picks_default_and_handles_catalog() {
        let mut state = ready_state();
        state.installed = vec![
            installed("docker-desktop", Some(2), false),
            installed("Docker-Desktop-Data", Some(2), false),
            installed("Debian", Some(2), false),
            installed("Ubuntu-24.04", Some(2), true),
            installed("OldWsl1", Some(1), false),
        ];
        state.online = vec![
            online("docker-desktop", "Docker Desktop"),
            online("Ubuntu", "Ubuntu"),
            online("Ubuntu-24.04", "Ubuntu 24.04 LTS"),
            online("Ubuntu-22.04", "Ubuntu 22.04 LTS"),
            online("Fedora", "Fedora Linux"),
        ];
        state.servers = vec![WslServerItem {
            config: WslServerConfig {
                id: "wsl:Debian".to_owned(),
                distro: "Debian".to_owned(),
            },
            runtime: WslServerRuntime::Stopped,
        }];
        state.distro_probes.insert(
            "Ubuntu-24.04".to_owned(),
            probe("Ubuntu-24.04", true, true, true),
        );
        state.opencode_checks.insert(
            "Ubuntu-24.04".to_owned(),
            check("Ubuntu-24.04", Some("/bin/redcode"), Some(true), None),
        );

        let vm = add_server_view_model(&AddServerViewModelInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            selected_distro: None,
            catalog_search: "fed",
            catalog_target: None,
            adding: false,
            probing_addable: false,
        });

        assert_eq!(vm.runtime_state, AddServerRuntimeState::Ready);
        assert!(vm.wsl_ready);
        assert!(!vm.busy);
        assert_eq!(vm.visible_installed_distros.len(), 3);
        assert_eq!(vm.addable_installed_distros.len(), 2);
        assert_eq!(vm.selected_distro.as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(
            vm.distro_statuses.get("OldWsl1"),
            Some(&DistroStatus {
                label: AddServerText::key("onboarding.distroStatus.unsupported"),
                tone: DistroStatusTone::Muted,
            })
        );
        assert_eq!(
            vm.distro_statuses.get("Ubuntu-24.04"),
            Some(&DistroStatus {
                label: AddServerText::key("onboarding.distroStatus.ready"),
                tone: DistroStatusTone::Success,
            })
        );
        assert_eq!(
            vm.primary_button,
            AddServerPrimaryButton {
                variant: AddServerPrimaryButtonVariant::Contrast,
                label: AddServerText::key("server.add"),
                disabled: false,
                action: Some(AddServerPrimaryButtonAction::Add),
                loading: false,
                width: None,
            }
        );
        // Unversioned "Ubuntu" is suppressed when versioned "Ubuntu-*" exists, and installed "Ubuntu-24.04" is excluded.
        let installable_names: Vec<&str> = vm
            .installable_distros
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(installable_names, vec!["Ubuntu-22.04", "Fedora"]);
        assert_eq!(vm.filtered_installable_distros.len(), 1);
        assert_eq!(vm.filtered_installable_distros[0].name, "Fedora");
        assert_eq!(vm.catalog_target.as_deref(), Some("Fedora"));
    }

    #[test]
    fn view_model_primary_button_covers_probing_install_update_and_adding_states() {
        let mut state = ready_state();
        state.installed = vec![installed("Ubuntu", Some(2), true)];

        // Probing before distro probe lands -> checking & loading
        let probing = add_server_view_model(&AddServerViewModelInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            selected_distro: Some("Ubuntu"),
            catalog_search: "",
            catalog_target: None,
            adding: false,
            probing_addable: true,
        });
        assert!(probing.primary_button.disabled);
        assert!(probing.primary_button.loading);
        assert_eq!(
            probing.primary_button.label.key,
            "onboarding.distroStatus.checking"
        );
        assert_eq!(
            probing.distro_statuses.get("Ubuntu"),
            Some(&checking_status())
        );

        // Ready distro, missing opencode -> neutral install button with width 129px
        state
            .distro_probes
            .insert("Ubuntu".to_owned(), probe("Ubuntu", true, true, true));
        state
            .opencode_checks
            .insert("Ubuntu".to_owned(), check("Ubuntu", None, None, None));
        let install_vm = add_server_view_model(&AddServerViewModelInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            selected_distro: Some("Ubuntu"),
            catalog_search: "",
            catalog_target: None,
            adding: false,
            probing_addable: false,
        });
        assert_eq!(
            install_vm.primary_button,
            AddServerPrimaryButton {
                variant: AddServerPrimaryButtonVariant::Neutral,
                label: AddServerText::key("onboarding.installOpencode"),
                disabled: false,
                action: Some(AddServerPrimaryButtonAction::InstallOpencode),
                loading: false,
                width: Some("129px".to_owned()),
            }
        );

        // Outdated opencode -> neutral update button with width 138px
        state.opencode_checks.insert(
            "Ubuntu".to_owned(),
            check("Ubuntu", Some("/bin/redcode"), Some(false), None),
        );
        let update_vm = add_server_view_model(&AddServerViewModelInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            selected_distro: Some("Ubuntu"),
            catalog_search: "",
            catalog_target: None,
            adding: false,
            probing_addable: false,
        });
        assert_eq!(update_vm.primary_button.label.key, "onboarding.updateOpencode");
        assert_eq!(update_vm.primary_button.width.as_deref(), Some("138px"));

        // Installing opencode job in flight -> updatingOpencode, loading, disabled
        state.job = Some(WslJob::InstallOpencode {
            distro: "Ubuntu".to_owned(),
            started_at: 1,
        });
        let installing_vm = add_server_view_model(&AddServerViewModelInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            selected_distro: Some("Ubuntu"),
            catalog_search: "",
            catalog_target: None,
            adding: false,
            probing_addable: false,
        });
        assert_eq!(
            installing_vm.primary_button.label.key,
            "onboarding.updatingOpencode"
        );
        assert!(installing_vm.primary_button.loading);
        assert!(installing_vm.primary_button.disabled);
    }

    #[test]
    fn runtime_states_and_probe_plans_follow_lifecycle_order() {
        // Loading
        let vm_none = add_server_view_model(&AddServerViewModelInput {
            state: None,
            view: WslAddServerView::Main,
            selected_distro: None,
            catalog_search: "",
            catalog_target: None,
            adding: false,
            probing_addable: false,
        });
        assert_eq!(vm_none.runtime_state, AddServerRuntimeState::Loading);

        // Checking runtime -> auto probe runtime
        let mut state = WslServersState::default();
        assert_eq!(
            add_server_probe_plan(&AddServerProbePlanInput {
                state: Some(&state),
                view: WslAddServerView::Main,
                adding: false,
                busy: false,
                selected_distro: None,
                addable_installed_distros: &[],
            }),
            Some(AddServerProbePlan::Auto {
                key: "auto:runtime".to_owned(),
                plan: AutoProbePlan::Runtime,
            })
        );

        // Runtime available, no distros -> auto probe distros
        state.runtime = Some(WslRuntimeCheck {
            available: true,
            version: Some("2.0".to_owned()),
            error: None,
        });
        assert_eq!(
            add_server_probe_plan(&AddServerProbePlanInput {
                state: Some(&state),
                view: WslAddServerView::Main,
                adding: false,
                busy: false,
                selected_distro: None,
                addable_installed_distros: &[],
            }),
            Some(AddServerProbePlan::Auto {
                key: "auto:distros".to_owned(),
                plan: AutoProbePlan::Distros,
            })
        );

        // Installed distros present -> addable probe prioritizes selected distro and skips WSL1
        let distros = vec![
            installed("Debian", Some(2), false),
            installed("Ubuntu", Some(2), true),
            installed("Wsl1", Some(1), false),
        ];
        state.installed = distros.clone();
        state
            .distro_probes
            .insert("Ubuntu".to_owned(), probe("Ubuntu", true, true, true));

        let plan = add_server_probe_plan(&AddServerProbePlanInput {
            state: Some(&state),
            view: WslAddServerView::Main,
            adding: false,
            busy: false,
            selected_distro: Some("Ubuntu"),
            addable_installed_distros: &distros,
        });
        assert_eq!(
            plan,
            Some(AddServerProbePlan::Addable {
                key: "addable:opencode:Ubuntu|distro:Debian".to_owned(),
                plan: AddableProbePlan {
                    key: "opencode:Ubuntu|distro:Debian".to_owned(),
                    distros: vec!["Ubuntu".to_owned(), "Debian".to_owned()],
                },
            })
        );

        // Catalog view suppresses addable probe
        assert_eq!(
            addable_probe_plan(&AddableProbePlanInput {
                state: Some(&state),
                view: WslAddServerView::Catalog,
                adding: false,
                selected_distro: Some("Ubuntu"),
                addable_installed_distros: &distros,
            }),
            None
        );

        // Pending restart blocks all auto & addable probes
        state.pending_restart = true;
        assert_eq!(
            auto_probe_plan(&AutoProbePlanInput {
                state: Some(&state),
                busy: false,
            }),
            None
        );
    }

    #[tokio::test]
    async fn failure_gate_and_run_addable_probe_plan_work_as_expected() {
        let mut gate = create_probe_failure_gate();
        assert!(gate.accepts("auto:runtime"));

        gate.settle("auto:runtime", true);
        assert!(gate.accepts("auto:runtime"));

        gate.settle("auto:runtime", false);
        assert!(!gate.accepts("auto:runtime"));
        assert!(gate.accepts("auto:distros"));

        // Settling another key with true does not clear the failed key until reset
        gate.settle("auto:distros", true);
        assert!(!gate.accepts("auto:runtime"));

        gate.reset();
        assert!(gate.accepts("auto:runtime"));

        let plan = AddableProbePlan {
            key: "distro:Ubuntu".to_owned(),
            distros: vec!["Ubuntu".to_owned(), "Debian".to_owned()],
        };
        let mut captured = Vec::new();
        run_addable_probe_plan(&plan, |distros| {
            captured = distros;
            async {}
        })
        .await;
        assert_eq!(captured, vec!["Ubuntu".to_owned(), "Debian".to_owned()]);
    }
}
