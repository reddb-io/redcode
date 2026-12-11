//! 1:1 port of `packages/app/src/settings/search-results.ts`.

use crate::settings::route::SettingsView;
use crate::shell::layout::helpers::ProjectIcon;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Project metadata retained on project search results (`LocalProject` projection).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsSearchProjectInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub worktree: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProjectIcon>,
    #[serde(default)]
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSearchResult {
    pub id: String,
    pub title: String,
    pub keywords: String,
    pub description: String,
    pub owner: String,
    pub page: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_info: Option<SettingsSearchProjectInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_level: Option<bool>,
    /// The page icon a top-level result shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub view: SettingsView,
}

pub fn rank_settings(
    query: &str,
    items: &[SettingsSearchResult],
    origin: &SettingsView,
) -> Vec<SettingsSearchResult> {
    let value = normalize(query);
    if value.is_empty() {
        return Vec::new();
    }

    let padded_value = format!(" {value} ");

    struct Ranked<'a> {
        item: &'a SettingsSearchResult,
        score: u8,
        proximity: u8,
    }

    let mut ranked: Vec<Ranked<'_>> = items
        .iter()
        .filter_map(|item| {
            let name = item
                .project_name
                .as_deref()
                .map(normalize)
                .filter(|n| !n.is_empty());

            let effective_query = if let Some(ref project_name) = name {
                let padded_name = format!(" {project_name} ");
                if !padded_value.contains(&padded_name) {
                    return None;
                }
                normalize(&padded_value.replacen(&padded_name, " ", 1))
            } else {
                value.clone()
            };

            if effective_query.is_empty() {
                return None;
            }

            let tokens: Vec<&str> = effective_query.split(' ').collect();
            let title = normalize(&item.title);
            let primary = normalize(&format!("{title} {}", item.keywords));
            let description = normalize(&item.description);
            let context = normalize(&format!(
                "{} {}",
                item.owner,
                if item.entity == Some(true) {
                    ""
                } else {
                    item.page.as_str()
                }
            ));
            let fuzzy = fuzzysort_single_score(&effective_query, &title);

            // Context qualifies a setting match; a project name alone should not return all its controls.
            let primary_and_description = format!("{primary} {description}");
            if !tokens
                .iter()
                .any(|token| primary_and_description.contains(token))
                && fuzzy < 0.6
            {
                return None;
            }

            let all_fields = format!("{primary} {description} {context}");
            let score = if title == effective_query {
                5
            } else if tokens.iter().all(|token| title.contains(token)) {
                4
            } else if tokens.iter().all(|token| primary.contains(token)) {
                3
            } else if tokens.iter().all(|token| all_fields.contains(token)) {
                2
            } else if fuzzy >= 0.6 {
                1
            } else {
                0
            };

            if score == 0 {
                return None;
            }

            let proximity = match origin {
                SettingsView::Project {
                    server, project, ..
                } if item.server.as_deref() == Some(server.as_str())
                    && item.project.as_deref() == Some(project.as_str()) =>
                {
                    2
                }
                SettingsView::Server { server, .. } | SettingsView::Project { server, .. }
                    if item.server.as_deref() == Some(server.as_str()) =>
                {
                    1
                }
                _ => 0,
            };

            Some(Ranked {
                item,
                score,
                proximity,
            })
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.item
            .top_level
            .unwrap_or(false)
            .cmp(&a.item.top_level.unwrap_or(false))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.proximity.cmp(&a.proximity))
            .then_with(|| locale_compare(&a.item.title, &b.item.title))
    });

    ranked.into_iter().map(|entry| entry.item.clone()).collect()
}

fn locale_compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// NFKC compatibility mapping + lowercase + whitespace collapsing.
fn normalize(value: &str) -> String {
    let mut compat = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            // Fullwidth ASCII variants (U+FF01..=U+FF5E -> U+0021..=U+007E)
            '\u{FF01}'..='\u{FF5E}' => {
                if let Some(mapped) = char::from_u32(ch as u32 - 0xFEE0) {
                    compat.push(mapped);
                }
            }
            // Ideographic space and Unicode whitespace
            '\u{3000}' | '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' => {
                compat.push(' ');
            }
            // Common compatibility ligatures
            '\u{FB00}' => compat.push_str("ff"),
            '\u{FB01}' => compat.push_str("fi"),
            '\u{FB02}' => compat.push_str("fl"),
            '\u{FB03}' => compat.push_str("ffi"),
            '\u{FB04}' => compat.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => compat.push_str("st"),
            other => compat.push(other),
        }
    }

    let lowered = compat.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for (idx, word) in lowered.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Fuzzy subsequence scorer mirroring `fuzzysort.single(query, title)?.score ?? 0` in `[0.0, 1.0]`.
fn fuzzysort_single_score(query: &str, target: &str) -> f64 {
    let q: Vec<char> = query.chars().collect();
    let t: Vec<char> = target.chars().collect();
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

    // Dynamic programming for minimum alignment penalty over (i, j) where q[i] == t[j].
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

    let min_penalty = prev
        .into_iter()
        .fold(f64::INFINITY, f64::min);
    if !min_penalty.is_finite() {
        return 0.0;
    }

    let total_penalty = min_penalty + (n - m) as f64 * 0.5;
    let scale = m as f64 * 4.0 + 4.0;
    1.0 / (1.0 + total_penalty / scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::route::{
        SettingsExtensionTab, SettingsProjectParent, SettingsProjectTab, SettingsRootOrExtensionTab,
        SettingsRootTab, SettingsServerTab, SettingsSubtab,
    };
    use crate::ui::data_display::project_avatar::data::display_name;
    use serde_json::json;
    use std::collections::{HashMap, HashSet};

    #[derive(Clone)]
    struct TestServer {
        key: &'static str,
        name: &'static str,
        connected: bool,
        projects: Vec<SettingsSearchProjectInfo>,
    }

    #[derive(Clone)]
    struct TestExtensionEntry {
        id: &'static str,
        title: &'static str,
        description: Option<&'static str>,
        keywords: Option<&'static str>,
    }

    #[derive(Clone)]
    struct TestExtension {
        extension: &'static str,
        id: &'static str,
        page: Option<&'static str>,
        section: Option<&'static str>,
        title: &'static str,
        icon: Option<&'static str>,
        entries: Vec<TestExtensionEntry>,
    }

    struct IndexOptions {
        servers: Vec<TestServer>,
        desktop: bool,
        browser: bool,
        mobile: bool,
        prefix_translate: Option<&'static str>,
        extensions: Vec<TestExtension>,
    }

    fn default_project() -> SettingsSearchProjectInfo {
        SettingsSearchProjectInfo {
            id: Some("proj_opencode".to_string()),
            name: Some("OpenCode".to_string()),
            worktree: "/projects/opencode".to_string(),
            icon: None,
            expanded: false,
        }
    }

    fn default_servers() -> Vec<TestServer> {
        let proj = default_project();
        vec![
            TestServer {
                key: "local",
                name: "Local server",
                connected: true,
                projects: vec![proj.clone()],
            },
            TestServer {
                key: "remote",
                name: "Build server",
                connected: true,
                projects: vec![proj],
            },
        ]
    }

    impl Default for IndexOptions {
        fn default() -> Self {
            Self {
                servers: default_servers(),
                desktop: false,
                browser: false,
                mobile: false,
                prefix_translate: None,
                extensions: Vec::new(),
            }
        }
    }

    fn strings() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("settings.tab.preferences", "Preferences"),
            ("settings.general.section.appearance", "Appearance"),
            ("settings.general.section.general", "General"),
            ("settings.general.section.notifications", "Desktop notifications"),
            ("settings.general.section.sounds", "Sound effects"),
            ("settings.timeline.title", "Timeline"),
            ("settings.timeline.width.title", "Conversation width"),
            (
                "settings.timeline.width.description",
                "Choose how wide the conversation and composer can grow on large screens.",
            ),
            ("voice.settings", "Voice settings"),
            ("settings.tab.voice", "Voice"),
            ("settings.tab.notifications", "Notifications"),
            ("settings.shortcuts.title", "Keyboard shortcuts"),
            ("settings.tab.about", "About"),
            ("settings.general.row.language.title", "Language"),
            ("settings.general.row.quitOptions.title", "Quit options"),
            ("settings.general.install.title", "Install Redcode"),
            ("https.title", "HTTPS and mobile access"),
            ("settings.general.row.showNavigation.title", "Navigation controls"),
            (
                "settings.general.row.showNavigation.description",
                "Show the back and forward buttons in the desktop title bar",
            ),
            ("settings.workspaces.default.title", "Default environment"),
            (
                "settings.workspaces.default.description",
                "Choose where new sessions start",
            ),
            ("command.permissions.autoaccept.enable", "Auto-accept permissions"),
            ("settings.general.row.terminalPlacement.title", "Terminal placement"),
            ("settings.general.row.followUpBehavior.title", "Follow-up behavior"),
            ("settings.general.row.pinchZoom.title", "Pinch to zoom"),
            ("settings.general.row.mobileTitlebarBottom.title", "Bottom navigation"),
            ("settings.timeline.detail", "Timeline detail"),
            ("settings.general.row.showCustomAgents.title", "Show agent"),
            ("settings.general.row.colorScheme.title", "Color scheme"),
            ("settings.general.row.theme.title", "Theme"),
            ("settings.appearance.density.title", "Desktop density"),
            (
                "settings.appearance.density.description",
                "Adjust control sizes and spacing on wider screens. Text size stays the same.",
            ),
            ("settings.general.row.uiFont.title", "UI Font"),
            ("settings.general.row.font.title", "Code Font"),
            ("settings.general.row.terminalFont.title", "Terminal Font"),
            ("settings.general.notifications.agent.title", "Agent"),
            (
                "settings.general.notifications.agent.description",
                "Show system notification when the agent is complete or needs attention",
            ),
            ("settings.general.notifications.permissions.title", "Permissions"),
            (
                "settings.general.notifications.permissions.description",
                "Show system notification when a permission is required",
            ),
            ("settings.general.notifications.errors.title", "Errors"),
            (
                "settings.general.notifications.errors.description",
                "Show system notification when an error occurs",
            ),
            ("settings.general.sounds.agent.title", "Agent"),
            (
                "settings.general.sounds.agent.description",
                "Play sound when the agent is complete or needs attention",
            ),
            ("settings.general.sounds.permissions.title", "Permissions"),
            (
                "settings.general.sounds.permissions.description",
                "Play sound when a permission is required",
            ),
            ("settings.general.sounds.errors.title", "Errors"),
            (
                "settings.general.sounds.errors.description",
                "Play sound when an error occurs",
            ),
            ("reporting.title", "Reporting"),
            ("server.access.title", "Open on another device"),
            (
                "server.access.rowDescription",
                "Use a QR code or link to open this server on your phone or another computer.",
            ),
            ("settings.tab.projects", "Projects"),
            ("settings.tab.workspaces", "Worktrees"),
            ("settings.providers.title", "Providers"),
            ("settings.models.title", "Models"),
            ("settings.tab.extensions", "Agent extensions"),
            ("settings.extensions.tab.mcps", "MCPs"),
            ("settings.extensions.tab.plugins", "Plugins"),
            ("settings.extensions.tab.skills", "Skills"),
            ("settings.extensions.tab.tools", "Tools"),
            (
                "agentTools.description",
                "Optional capabilities shared by CLI, TUI and Desktop on this execution host. Infrastructure administration is required.",
            ),
            ("settings.general.row.shell.title", "Terminal shell"),
            (
                "settings.general.row.shell.description",
                "Shell used by the terminal and agent tools",
            ),
            ("settings.server.preferences.websearch.title", "Third-party search"),
            (
                "settings.server.preferences.websearch.description",
                "Select the search provider agents use to search the web",
            ),
            ("settings.tab.servers", "Servers"),
            ("settings.section.server", "Server"),
            ("settings.server.section.connection", "Connection"),
            ("project.settings.name.title", "Project name"),
            ("dialog.project.edit.icon", "Icon"),
            ("dialog.project.edit.color", "Color"),
            ("project.settings.extensions.tab.lsps", "LSPs"),
        ])
    }

    fn page_label(tab: &str) -> &'static str {
        match tab {
            "general" => "settings.tab.preferences",
            "appearance" => "settings.general.section.appearance",
            "voice" => "settings.tab.voice",
            "notifications" => "settings.tab.notifications",
            "shortcuts" => "settings.shortcuts.title",
            "projects" => "settings.tab.projects",
            "workspaces" => "settings.tab.workspaces",
            "providers" => "settings.providers.title",
            "models" => "settings.models.title",
            "reporting" => "reporting.title",
            "extensions" => "settings.tab.extensions",
            "servers" => "settings.section.server",
            "about" => "settings.tab.about",
            _ => "settings.tab.preferences",
        }
    }

    fn view_tab_str(view: &SettingsView) -> &str {
        match view {
            SettingsView::Root { tab, .. } => tab.as_str(),
            SettingsView::Server { tab, .. } => tab.as_str(),
            SettingsView::Project { tab, .. } => tab.as_str(),
        }
    }

    fn view_target(view: &SettingsView) -> Option<&str> {
        match view {
            SettingsView::Root { target, .. }
            | SettingsView::Server { target, .. }
            | SettingsView::Project { target, .. } => target.as_deref(),
        }
    }

    fn view_subtab(view: &SettingsView) -> Option<SettingsSubtab> {
        match view {
            SettingsView::Root { subtab, .. }
            | SettingsView::Server { subtab, .. }
            | SettingsView::Project { subtab, .. } => *subtab,
        }
    }

    fn view_type(view: &SettingsView) -> &'static str {
        match view {
            SettingsView::Root { .. } => "root",
            SettingsView::Server { .. } => "server",
            SettingsView::Project { .. } => "project",
        }
    }

    struct CatalogEntry<T> {
        tab: T,
        label: &'static str,
        target: Option<&'static str>,
        keywords: Option<&'static str>,
        description: Option<&'static str>,
        section: Option<&'static str>,
        subtab: Option<SettingsSubtab>,
        available: Option<&'static str>,
    }

    fn build_index(opts: IndexOptions) -> Vec<SettingsSearchResult> {
        let dict = strings();
        let tr = |key: &str| -> String {
            let base = dict.get(key).copied().unwrap_or(key);
            match opts.prefix_translate {
                Some(prefix) => format!("{prefix}{base}"),
                None => base.to_string(),
            }
        };

        let mut items: Vec<SettingsSearchResult> = Vec::new();

        let add = |items: &mut Vec<SettingsSearchResult>,
                   label: &str,
                   description: Option<&str>,
                   keywords: Option<&str>,
                   section: Option<&str>,
                   view: SettingsView,
                   owner: &str,
                   server: Option<&str>,
                   project: Option<&str>,
                   project_name: Option<&str>| {
            let tab_str = view_tab_str(&view);
            let target = view_target(&view);
            let subtab = view_subtab(&view);
            let page = if server.is_none() && tab_str == "general" && target.is_some() {
                format!(
                    "{} / {}",
                    tr(page_label("general")),
                    tr(section.unwrap_or("settings.general.section.general"))
                )
            } else {
                let key = section.unwrap_or_else(|| {
                    if !matches!(view, SettingsView::Root { .. }) && tab_str == "general" {
                        "settings.general.section.general"
                    } else {
                        page_label(tab_str)
                    }
                });
                tr(key)
            };

            let id = json!([
                server,
                project,
                tab_str,
                target,
                subtab.map(SettingsSubtab::as_str),
                label
            ])
            .to_string();

            items.push(SettingsSearchResult {
                id,
                title: tr(label),
                description: description.map(&tr).unwrap_or_default(),
                keywords: keywords.unwrap_or("").to_string(),
                owner: owner.to_string(),
                page,
                server: server.map(str::to_string),
                project: project.map(str::to_string),
                project_name: project_name.map(str::to_string),
                project_info: None,
                entity: None,
                top_level: Some(target.is_none() && subtab.is_none() && project.is_none()),
                icon: Some(tab_str.to_string()),
                view,
            });
        };

        let add_extension = |items: &mut Vec<SettingsSearchResult>,
                             ext: &TestExtension,
                             entry: &TestExtensionEntry,
                             view: SettingsView,
                             page: &str,
                             owner: &str,
                             server: Option<&str>,
                             project: Option<&str>,
                             project_name: Option<&str>| {
            let tab_str = view_tab_str(&view);
            let target = view_target(&view);
            let subtab = view_subtab(&view);
            let id = json!([
                server,
                project,
                tab_str,
                target,
                subtab.map(SettingsSubtab::as_str),
                format!("{}:{}", ext.extension, entry.id)
            ])
            .to_string();

            items.push(SettingsSearchResult {
                id,
                title: entry.title.to_string(),
                description: entry.description.unwrap_or("").to_string(),
                keywords: entry.keywords.unwrap_or("").to_string(),
                owner: owner.to_string(),
                page: page.to_string(),
                server: server.map(str::to_string),
                project: project.map(str::to_string),
                project_name: project_name.map(str::to_string),
                project_info: None,
                entity: None,
                top_level: Some(target.is_none() && project.is_none()),
                icon: Some(ext.icon.unwrap_or("extensions").to_string()),
                view,
            });
        };

        let client_settings: Vec<CatalogEntry<SettingsRootTab>> = vec![
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.tab.preferences", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.timeline.width.title", target: Some("settings-timeline-width"), keywords: Some("chat conversation width full wide column"), description: Some("settings.timeline.width.description"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.section.appearance", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Voice, label: "voice.settings", target: None, keywords: Some("microphone dictation transcription audio"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.tab.notifications", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Shortcuts, label: "settings.shortcuts.title", target: None, keywords: Some("keybind keyboard hotkey"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::About, label: "settings.tab.about", target: None, keywords: Some("version license credits"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.language.title", target: Some("settings-language"), keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.quitOptions.title", target: Some("settings-quit-options"), keywords: Some("background server quit close exit stop"), description: None, section: None, subtab: None, available: Some("desktop") },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.install.title", target: Some("settings-install-app"), keywords: Some("PWA install Android iOS home screen standalone"), description: None, section: None, subtab: None, available: Some("browser") },
            CatalogEntry { tab: SettingsRootTab::General, label: "https.title", target: Some("settings-https-access"), keywords: Some("HTTPS PWA certificate tunnel relay secure phone mobile"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.showNavigation.title", target: Some("settings-show-navigation"), keywords: Some("back forward history navigation buttons"), description: Some("settings.general.row.showNavigation.description"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.workspaces.default.title", target: Some("settings-workspace-destination"), keywords: Some("worktree workspace default destination"), description: Some("settings.workspaces.default.description"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "command.permissions.autoaccept.enable", target: Some("settings-auto-accept-permissions"), keywords: Some("permissions approve allow auto accept"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.terminalPlacement.title", target: Some("settings-terminal-placement"), keywords: Some("terminal side bottom position"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.followUpBehavior.title", target: Some("settings-follow-up-behavior"), keywords: Some("queue steer follow up"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.pinchZoom.title", target: Some("settings-pinch-zoom"), keywords: None, description: None, section: None, subtab: None, available: Some("desktop") },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.mobileTitlebarBottom.title", target: Some("settings-mobile-titlebar-bottom"), keywords: None, description: None, section: None, subtab: None, available: Some("mobile") },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.timeline.detail", target: Some("settings-timeline-detail"), keywords: Some("thinking reasoning tools timeline summary detailed"), description: None, section: Some("settings.timeline.title"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::General, label: "settings.general.row.showCustomAgents.title", target: Some("settings-show-custom-agents"), keywords: None, description: None, section: Some("settings.general.section.general"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.row.colorScheme.title", target: Some("settings-color-scheme"), keywords: Some("dark mode light mode system"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.row.theme.title", target: Some("settings-theme"), keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.appearance.density.title", target: Some("settings-density"), keywords: Some("spacing compact comfortable dense"), description: Some("settings.appearance.density.description"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.row.uiFont.title", target: Some("settings-ui-font"), keywords: Some("interface typeface"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.row.font.title", target: Some("settings-code-font"), keywords: Some("code typeface"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Appearance, label: "settings.general.row.terminalFont.title", target: Some("settings-terminal-font"), keywords: Some("terminal typeface"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.notifications.agent.title", target: Some("settings-notifications-agent"), keywords: Some("desktop notifications agent"), description: Some("settings.general.notifications.agent.description"), section: Some("settings.general.section.notifications"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.notifications.permissions.title", target: Some("settings-notifications-permissions"), keywords: Some("desktop notifications permissions"), description: Some("settings.general.notifications.permissions.description"), section: Some("settings.general.section.notifications"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.notifications.errors.title", target: Some("settings-notifications-errors"), keywords: Some("desktop notifications errors"), description: Some("settings.general.notifications.errors.description"), section: Some("settings.general.section.notifications"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.sounds.agent.title", target: Some("settings-sounds-agent"), keywords: Some("sound audio agent"), description: Some("settings.general.sounds.agent.description"), section: Some("settings.general.section.sounds"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.sounds.permissions.title", target: Some("settings-sounds-permissions"), keywords: Some("sound audio permissions"), description: Some("settings.general.sounds.permissions.description"), section: Some("settings.general.section.sounds"), subtab: None, available: None },
            CatalogEntry { tab: SettingsRootTab::Notifications, label: "settings.general.sounds.errors.title", target: Some("settings-sounds-errors"), keywords: Some("sound audio errors"), description: Some("settings.general.sounds.errors.description"), section: Some("settings.general.section.sounds"), subtab: None, available: None },
        ];

        for entry in &client_settings {
            if entry.available == Some("desktop") && !opts.desktop {
                continue;
            }
            if entry.available == Some("browser") && !opts.browser {
                continue;
            }
            if entry.available == Some("mobile") && !opts.mobile {
                continue;
            }
            add(
                &mut items,
                entry.label,
                entry.description,
                entry.keywords,
                entry.section,
                SettingsView::Root {
                    tab: entry.tab.into(),
                    subtab: entry.subtab,
                    target: entry.target.map(str::to_string),
                    search_activation: None,
                },
                "",
                None,
                None,
                None,
            );
        }

        for ext in &opts.extensions {
            if matches!(ext.page, Some("servers" | "extensions")) {
                continue;
            }
            if ext.page == Some("general") {
                let section = if ext.section.is_some() {
                    tr("settings.general.section.general")
                } else {
                    ext.title.to_string()
                };
                let page = format!("{} / {}", tr(page_label("general")), section);
                for entry in &ext.entries {
                    add_extension(
                        &mut items,
                        ext,
                        entry,
                        SettingsView::Root {
                            tab: SettingsRootTab::General.into(),
                            subtab: None,
                            target: Some(entry.id.to_string()),
                            search_activation: None,
                        },
                        &page,
                        "",
                        None,
                        None,
                        None,
                    );
                }
                continue;
            }
            let tab = SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(
                ext.id.to_string(),
            ));
            let top_entry = TestExtensionEntry {
                id: ext.id,
                title: ext.title,
                description: None,
                keywords: None,
            };
            add_extension(
                &mut items,
                ext,
                &top_entry,
                SettingsView::Root {
                    tab: tab.clone(),
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
                ext.title,
                "",
                None,
                None,
                None,
            );
            for entry in &ext.entries {
                if entry.id == ext.id {
                    continue;
                }
                add_extension(
                    &mut items,
                    ext,
                    entry,
                    SettingsView::Root {
                        tab: tab.clone(),
                        subtab: None,
                        target: Some(entry.id.to_string()),
                        search_activation: None,
                    },
                    ext.title,
                    "",
                    None,
                    None,
                    None,
                );
            }
        }

        let server_settings: Vec<CatalogEntry<SettingsServerTab>> = vec![
            CatalogEntry { tab: SettingsServerTab::Reporting, label: "reporting.title", target: None, keywords: Some("metrics telemetry tokens usage reporter webhook queue"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::General, label: "server.access.title", target: Some("settings-server-pairing"), keywords: Some("remote pair pairing device qr tunnel link computer"), description: Some("server.access.rowDescription"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Projects, label: "settings.tab.projects", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Workspaces, label: "settings.tab.workspaces", target: None, keywords: Some("workspaces disk usage cleanup delete"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Providers, label: "settings.providers.title", target: None, keywords: Some("connect api key credentials"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Models, label: "settings.models.title", target: None, keywords: Some("model picker visibility"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Extensions, label: "settings.tab.extensions", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::Extensions, label: "settings.extensions.tab.mcps", target: None, keywords: Some("model context protocol tools"), description: None, section: None, subtab: Some(SettingsSubtab::Mcps), available: None },
            CatalogEntry { tab: SettingsServerTab::Extensions, label: "settings.extensions.tab.plugins", target: None, keywords: None, description: None, section: None, subtab: Some(SettingsSubtab::Plugins), available: None },
            CatalogEntry { tab: SettingsServerTab::Extensions, label: "settings.extensions.tab.skills", target: None, keywords: None, description: None, section: None, subtab: Some(SettingsSubtab::Skills), available: None },
            CatalogEntry { tab: SettingsServerTab::Extensions, label: "settings.extensions.tab.tools", target: None, keywords: Some("agent tools browser control computer use terminal rift capabilities diagnostics"), description: Some("agentTools.description"), section: None, subtab: Some(SettingsSubtab::Tools), available: None },
            CatalogEntry { tab: SettingsServerTab::General, label: "settings.general.row.shell.title", target: Some("settings-shell"), keywords: Some("bash zsh powershell"), description: Some("settings.general.row.shell.description"), section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsServerTab::General, label: "settings.server.preferences.websearch.title", target: Some("settings-websearch"), keywords: Some("web search provider"), description: Some("settings.server.preferences.websearch.description"), section: None, subtab: None, available: None },
        ];

        let project_settings: Vec<CatalogEntry<SettingsProjectTab>> = vec![
            CatalogEntry { tab: SettingsProjectTab::General, label: "project.settings.name.title", target: Some("settings-project-name"), keywords: Some("rename"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsProjectTab::General, label: "dialog.project.edit.icon", target: Some("settings-project-icon"), keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsProjectTab::General, label: "dialog.project.edit.color", target: Some("settings-project-color"), keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsProjectTab::Workspaces, label: "settings.tab.workspaces", target: None, keywords: Some("workspaces disk usage cleanup delete"), description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsProjectTab::Extensions, label: "settings.tab.extensions", target: None, keywords: None, description: None, section: None, subtab: None, available: None },
            CatalogEntry { tab: SettingsProjectTab::Extensions, label: "settings.extensions.tab.mcps", target: None, keywords: Some("model context protocol tools"), description: None, section: None, subtab: Some(SettingsSubtab::Mcps), available: None },
            CatalogEntry { tab: SettingsProjectTab::Extensions, label: "settings.extensions.tab.plugins", target: None, keywords: None, description: None, section: None, subtab: Some(SettingsSubtab::Plugins), available: None },
            CatalogEntry { tab: SettingsProjectTab::Extensions, label: "settings.extensions.tab.skills", target: None, keywords: None, description: None, section: None, subtab: Some(SettingsSubtab::Skills), available: None },
            CatalogEntry { tab: SettingsProjectTab::Extensions, label: "project.settings.extensions.tab.lsps", target: None, keywords: Some("language servers"), description: None, section: None, subtab: Some(SettingsSubtab::Lsps), available: None },
        ];

        let single_server = opts.servers.len() == 1;
        for server in &opts.servers {
            let make_server_view = |tab: SettingsServerTab,
                                    target: Option<&str>,
                                    subtab: Option<SettingsSubtab>|
             -> SettingsView {
                if single_server {
                    let root_tab = if tab == SettingsServerTab::General {
                        SettingsRootTab::Servers
                    } else {
                        tab.into_root_tab()
                    };
                    SettingsView::Root {
                        tab: root_tab.into(),
                        subtab,
                        target: target.map(str::to_string),
                        search_activation: None,
                    }
                } else {
                    SettingsView::Server {
                        server: server.key.to_string(),
                        tab,
                        subtab,
                        target: target.map(str::to_string),
                        search_activation: None,
                    }
                }
            };

            items.push(SettingsSearchResult {
                id: format!("server:{}", server.key),
                entity: Some(true),
                title: server.name.to_string(),
                description: String::new(),
                keywords: String::new(),
                owner: tr("settings.tab.servers"),
                page: tr("settings.server.section.connection"),
                server: Some(server.key.to_string()),
                project: None,
                project_name: None,
                project_info: None,
                top_level: None,
                icon: None,
                view: make_server_view(SettingsServerTab::General, None, None),
            });

            if !server.connected {
                continue;
            }

            for entry in &server_settings {
                add(
                    &mut items,
                    entry.label,
                    entry.description,
                    entry.keywords,
                    entry.section,
                    make_server_view(entry.tab, entry.target, entry.subtab),
                    server.name,
                    Some(server.key),
                    None,
                    None,
                );
            }

            for ext in &opts.extensions {
                if ext.page == Some("extensions") {
                    for entry in &ext.entries {
                        add_extension(
                            &mut items,
                            ext,
                            entry,
                            make_server_view(
                                SettingsServerTab::Extensions,
                                Some(entry.id),
                                Some(SettingsSubtab::Plugins),
                            ),
                            ext.title,
                            server.name,
                            Some(server.key),
                            None,
                            None,
                        );
                    }
                    continue;
                }
                if ext.page == Some("servers") {
                    for entry in &ext.entries {
                        add_extension(
                            &mut items,
                            ext,
                            entry,
                            make_server_view(SettingsServerTab::General, Some(entry.id), None),
                            ext.title,
                            server.name,
                            Some(server.key),
                            None,
                            None,
                        );
                    }
                }
            }

            let parent = if opts.servers.len() > 1 {
                SettingsProjectParent::Server
            } else {
                SettingsProjectParent::Root
            };

            for project in &server.projects {
                let name = display_name(project.name.as_deref(), &project.worktree);
                let owner_with_project = format!("{} · {name}", server.name);
                items.push(SettingsSearchResult {
                    id: format!("project:{}:{}", server.key, project.worktree),
                    entity: Some(true),
                    title: name.clone(),
                    description: String::new(),
                    keywords: String::new(),
                    owner: server.name.to_string(),
                    page: tr("settings.tab.projects"),
                    server: Some(server.key.to_string()),
                    project: Some(project.worktree.clone()),
                    project_name: None,
                    project_info: Some(project.clone()),
                    top_level: None,
                    icon: None,
                    view: SettingsView::Project {
                        server: server.key.to_string(),
                        project: project.worktree.clone(),
                        tab: SettingsProjectTab::General,
                        parent,
                        subtab: None,
                        target: None,
                        search_activation: None,
                    },
                });

                for entry in &project_settings {
                    if entry.target == Some("settings-project-color")
                        && project
                            .icon
                            .as_ref()
                            .and_then(|icon| icon.r#override.as_deref())
                            .is_some_and(|v| !v.is_empty())
                    {
                        continue;
                    }
                    add(
                        &mut items,
                        entry.label,
                        entry.description,
                        entry.keywords,
                        entry.section,
                        SettingsView::Project {
                            server: server.key.to_string(),
                            project: project.worktree.clone(),
                            tab: entry.tab,
                            parent,
                            subtab: entry.subtab,
                            target: entry.target.map(str::to_string),
                            search_activation: None,
                        },
                        &owner_with_project,
                        Some(server.key),
                        Some(&project.worktree),
                        Some(&name),
                    );
                }

                for ext in &opts.extensions {
                    if ext.page != Some("extensions") {
                        continue;
                    }
                    for entry in &ext.entries {
                        add_extension(
                            &mut items,
                            ext,
                            entry,
                            SettingsView::Project {
                                server: server.key.to_string(),
                                project: project.worktree.clone(),
                                tab: SettingsProjectTab::Extensions,
                                parent,
                                subtab: Some(SettingsSubtab::Plugins),
                                target: Some(entry.id.to_string()),
                                search_activation: None,
                            },
                            ext.title,
                            &owner_with_project,
                            Some(server.key),
                            Some(&project.worktree),
                            Some(&name),
                        );
                    }
                }
            }
        }

        items
    }

    fn root_view() -> SettingsView {
        SettingsView::Root {
            tab: SettingsRootTab::General.into(),
            subtab: None,
            target: None,
            search_activation: None,
        }
    }

    #[test]
    fn uses_concrete_server_identity_and_adapts_single_server_destinations() {
        let root = root_view();
        let multi: Vec<SettingsView> = rank_settings("models", &build_index(IndexOptions::default()), &root)
            .into_iter()
            .filter(|item| item.top_level == Some(true))
            .map(|item| item.view)
            .collect();
        assert_eq!(
            multi,
            vec![
                SettingsView::Server {
                    server: "local".to_string(),
                    tab: SettingsServerTab::Models,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
                SettingsView::Server {
                    server: "remote".to_string(),
                    tab: SettingsServerTab::Models,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
            ]
        );

        let single_items = build_index(IndexOptions {
            servers: vec![default_servers()[0].clone()],
            ..IndexOptions::default()
        });
        let single = rank_settings("models", &single_items, &root)
            .into_iter()
            .find(|item| item.top_level == Some(true))
            .unwrap();
        assert_eq!(single.server.as_deref(), Some("local"));
        assert_eq!(
            single.view,
            SettingsView::Root {
                tab: SettingsRootTab::Models.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
    }

    #[test]
    fn keeps_unavailable_servers_discoverable_without_advertising_unloaded_settings() {
        let root = root_view();
        let mut offline = default_servers()[0].clone();
        offline.connected = false;
        let items = build_index(IndexOptions {
            servers: vec![offline],
            ..IndexOptions::default()
        });

        let server_ids: Vec<&str> = items
            .iter()
            .filter(|item| item.server.is_some())
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(server_ids, vec!["server:local"]);

        assert_eq!(
            rank_settings("Local server", &items, &root)[0].view,
            SettingsView::Root {
                tab: SettingsRootTab::Servers.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
        assert_eq!(rank_settings("font", &items, &root).len(), 3);
    }

    #[test]
    fn only_advertises_settings_supported_by_this_platform() {
        let targets = |opts: IndexOptions| -> Vec<Option<String>> {
            build_index(opts)
                .into_iter()
                .map(|item| view_target(&item.view).map(str::to_string))
                .collect()
        };

        let base = targets(IndexOptions::default());
        assert!(!base.contains(&Some("settings-pinch-zoom".to_string())));
        assert!(!base.contains(&Some("settings-experimental-browser".to_string())));
        assert!(!base.contains(&Some("settings-show-project-icon".to_string())));
        assert!(base.contains(&Some("settings-show-navigation".to_string())));
        assert!(!base.contains(&Some("settings-mobile-titlebar-bottom".to_string())));
        assert!(!base.contains(&Some("settings-install-app".to_string())));

        let desktop = targets(IndexOptions {
            desktop: true,
            ..IndexOptions::default()
        });
        assert!(desktop.contains(&Some("settings-pinch-zoom".to_string())));
        assert!(!desktop.contains(&Some("settings-install-app".to_string())));

        let browser = targets(IndexOptions {
            browser: true,
            ..IndexOptions::default()
        });
        assert!(!browser.contains(&Some("settings-experimental-browser".to_string())));
        assert!(browser.contains(&Some("settings-install-app".to_string())));

        let mobile = targets(IndexOptions {
            mobile: true,
            ..IndexOptions::default()
        });
        assert!(mobile.contains(&Some("settings-mobile-titlebar-bottom".to_string())));
    }

    #[test]
    fn uses_section_labels_and_stable_identities_independent_of_translated_text() {
        let root = root_view();
        let items = build_index(IndexOptions::default());
        let unique: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(unique.len(), items.len());

        let translated = build_index(IndexOptions {
            prefix_translate: Some("translated "),
            ..IndexOptions::default()
        });
        let ids_a: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        let ids_b: Vec<&str> = translated.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids_b, ids_a);

        let agent_pages: Vec<String> = rank_settings("agent", &items, &root)
            .into_iter()
            .filter(|item| item.title == "Agent")
            .map(|item| item.page)
            .collect();
        assert_eq!(agent_pages, vec!["Desktop notifications", "Sound effects"]);

        assert_eq!(
            rank_settings("terminal placement", &items, &root)[0].page,
            "Preferences / General"
        );
        assert!(
            !items
                .iter()
                .any(|item| view_target(&item.view) == Some("settings-project-startup"))
        );
    }

    #[test]
    fn retains_project_avatars_and_excludes_color_when_a_custom_icon_owns_its_appearance() {
        let root = root_view();
        let mut with_icon = default_project();
        with_icon.icon = Some(ProjectIcon {
            color: Some("orange".to_string()),
            url: None,
            r#override: Some("data:image/png;base64,example".to_string()),
        });
        let mut server = default_servers()[0].clone();
        server.projects = vec![with_icon.clone()];
        let items = build_index(IndexOptions {
            servers: vec![server],
            ..IndexOptions::default()
        });

        assert_eq!(
            rank_settings("opencode", &items, &root)[0].project_info,
            Some(with_icon)
        );
        assert!(rank_settings("opencode color", &items, &root).is_empty());
    }

    #[test]
    fn indexes_contributed_plugin_settings_in_their_exact_server_and_project_scopes() {
        let proj = default_project();
        let items: Vec<SettingsSearchResult> = build_index(IndexOptions {
            extensions: vec![TestExtension {
                extension: "custom-components",
                id: "custom-components",
                page: Some("extensions"),
                section: Some("plugins"),
                title: "Custom components",
                icon: None,
                entries: vec![TestExtensionEntry {
                    id: "component-management",
                    title: "Manage custom components",
                    description: None,
                    keywords: None,
                }],
            }],
            ..IndexOptions::default()
        })
        .into_iter()
        .filter(|item| item.title == "Manage custom components")
        .collect();

        let views: Vec<SettingsView> = items.iter().map(|i| i.view.clone()).collect();
        assert_eq!(
            views,
            vec![
                SettingsView::Server {
                    server: "local".to_string(),
                    tab: SettingsServerTab::Extensions,
                    target: Some("component-management".to_string()),
                    subtab: Some(SettingsSubtab::Plugins),
                    search_activation: None,
                },
                SettingsView::Project {
                    server: "local".to_string(),
                    project: proj.worktree.clone(),
                    tab: SettingsProjectTab::Extensions,
                    parent: SettingsProjectParent::Server,
                    target: Some("component-management".to_string()),
                    subtab: Some(SettingsSubtab::Plugins),
                    search_activation: None,
                },
                SettingsView::Server {
                    server: "remote".to_string(),
                    tab: SettingsServerTab::Extensions,
                    target: Some("component-management".to_string()),
                    subtab: Some(SettingsSubtab::Plugins),
                    search_activation: None,
                },
                SettingsView::Project {
                    server: "remote".to_string(),
                    project: proj.worktree.clone(),
                    tab: SettingsProjectTab::Extensions,
                    parent: SettingsProjectParent::Server,
                    target: Some("component-management".to_string()),
                    subtab: Some(SettingsSubtab::Plugins),
                    search_activation: None,
                },
            ]
        );
        let projects: Vec<Option<&str>> = items.iter().map(|i| i.project.as_deref()).collect();
        assert_eq!(
            projects,
            vec![None, Some(proj.worktree.as_str()), None, Some(proj.worktree.as_str())]
        );
        let unique: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(unique.len(), 4);
        assert!(
            !items
                .iter()
                .any(|item| view_tab_str(&item.view) == "custom-components")
        );
    }

    #[test]
    fn prioritizes_top_level_pages_and_omits_generic_project_setting_copies() {
        let root = root_view();
        let single_items = build_index(IndexOptions {
            servers: vec![default_servers()[0].clone()],
            ..IndexOptions::default()
        });
        let work_titles: Vec<String> = rank_settings("work", &single_items, &root)
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(work_titles, vec!["Worktrees", "Default environment"]);

        let multi_items = build_index(IndexOptions::default());
        let mcp_types: Vec<&str> = rank_settings("mcps", &multi_items, &root)
            .iter()
            .map(|item| view_type(&item.view))
            .collect();
        assert_eq!(mcp_types, vec!["server", "server"]);
        assert!(rank_settings("project name", &multi_items, &root).is_empty());
        assert!(rank_settings("startup", &multi_items, &root).is_empty());
    }

    #[test]
    fn qualifies_project_settings_by_project_name_and_supports_explicit_server_names() {
        let root = root_view();
        let items = build_index(IndexOptions::default());

        let matches = rank_settings("opencode name", &items, &root);
        let targets: Vec<Option<&str>> = matches.iter().map(|i| view_target(&i.view)).collect();
        assert_eq!(
            targets,
            vec![Some("settings-project-name"), Some("settings-project-name")]
        );

        let build_servers: Vec<Option<String>> =
            rank_settings("Build server opencode name", &items, &root)
                .into_iter()
                .map(|i| i.server)
                .collect();
        assert_eq!(build_servers, vec![Some("remote".to_string())]);

        let skill_subtabs: Vec<Option<SettingsSubtab>> =
            rank_settings("opencode skills", &items, &root)
                .iter()
                .map(|i| view_subtab(&i.view))
                .collect();
        assert_eq!(
            skill_subtabs,
            vec![Some(SettingsSubtab::Skills), Some(SettingsSubtab::Skills)]
        );
    }

    #[test]
    fn project_names_alone_find_projects_including_names_that_are_setting_labels() {
        let root = root_view();
        let mut skill_proj = default_project();
        skill_proj.name = Some("Skills".to_string());
        let mut server = default_servers()[0].clone();
        server.projects = vec![skill_proj];
        let items = build_index(IndexOptions {
            servers: vec![server],
            ..IndexOptions::default()
        });

        let project_entities: Vec<Option<bool>> = rank_settings("skills", &items, &root)
            .into_iter()
            .filter(|item| item.project.is_some())
            .map(|item| item.entity)
            .collect();
        assert_eq!(project_entities, vec![Some(true)]);

        let opencode_entities: Vec<Option<bool>> =
            rank_settings("opencode", &build_index(IndexOptions::default()), &root)
                .into_iter()
                .map(|item| item.entity)
                .collect();
        assert_eq!(opencode_entities, vec![Some(true), Some(true)]);
    }

    #[test]
    fn normalizes_whitespace_case_and_unicode_in_qualified_names() {
        let root = root_view();
        let mut spaced = default_project();
        spaced.name = Some("Open Code".to_string());
        let mut server = default_servers()[0].clone();
        server.projects = vec![spaced];
        let items = build_index(IndexOptions {
            servers: vec![server],
            ..IndexOptions::default()
        });

        let targets: Vec<Option<String>> =
            rank_settings("  ＯＰＥＮ   ＣＯＤＥ   name  ", &items, &root)
                .into_iter()
                .map(|item| view_target(&item.view).map(str::to_string))
                .collect();
        assert_eq!(targets, vec![Some("settings-project-name".to_string())]);
    }

    #[test]
    fn does_not_search_paths_or_use_the_projects_category_to_match_unrelated_names() {
        let root = root_view();
        let mut proj = default_project();
        proj.name = Some("codename".to_string());
        let mut server = default_servers()[0].clone();
        server.projects = vec![proj];
        let items = build_index(IndexOptions {
            servers: vec![server],
            ..IndexOptions::default()
        });

        assert!(
            !rank_settings("project name", &items, &root)
                .iter()
                .any(|item| item.project.is_some())
        );
        assert!(rank_settings("/projects/opencode", &items, &root).is_empty());
    }

    #[test]
    fn ranks_equivalent_matches_by_origin_without_merging_different_servers() {
        let proj = default_project();
        let origin = SettingsView::Project {
            server: "remote".to_string(),
            project: proj.worktree,
            tab: SettingsProjectTab::General,
            parent: SettingsProjectParent::Server,
            subtab: None,
            target: None,
            search_activation: None,
        };

        let servers: Vec<Option<String>> =
            rank_settings("opencode name", &build_index(IndexOptions::default()), &origin)
                .into_iter()
                .map(|item| item.server)
                .collect();
        assert_eq!(
            servers,
            vec![Some("remote".to_string()), Some("local".to_string())]
        );
    }

    #[test]
    fn supports_synonyms_and_fuzzy_title_matches_while_rejecting_unrelated_queries() {
        let root = root_view();
        let items = build_index(IndexOptions::default());

        assert_eq!(
            view_target(&rank_settings("dark mode", &items, &root)[0].view),
            Some("settings-color-scheme")
        );
        assert_eq!(
            rank_settings("termfont", &items, &root)[0].title,
            "Terminal Font"
        );
        assert!(rank_settings("  ", &items, &root).is_empty());
        assert!(rank_settings("zzzzzzzzz", &items, &root).is_empty());
    }
}
