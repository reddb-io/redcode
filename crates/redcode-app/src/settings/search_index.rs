//! 1:1 port of `packages/app/src/settings/search-index.ts`.

use crate::gui_extensions::sdk::registries::{
    SettingEntry, SettingsHostPage, SettingsHostSection, SettingsPage,
};
use crate::settings::pages::{page_icon, page_label};
use crate::settings::search_catalog::{
    CLIENT_SETTINGS, PROJECT_SETTINGS, SERVER_SETTINGS, SettingsCatalogEntry,
    SettingsSearchAvailability,
};
use crate::settings::search_results::{SettingsSearchProjectInfo, SettingsSearchResult};
use crate::settings::servers::inventory::SettingsProject;
use crate::settings::surface::{
    SettingsExtensionTab, SettingsHostView, SettingsProjectParent, SettingsProjectTab,
    SettingsRootOrExtensionTab, SettingsRootTab, SettingsServerTab, SettingsSubtab, SettingsView,
};
use crate::shell::layout::helpers::ProjectIcon;
use crate::shell::state::layout::LocalProject;
use crate::ui::data_display::project_avatar::data::display_name;
use serde_json::{Value, json};

/// Server projection indexed by [`settings_search_index`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchServer {
    pub key: String,
    pub name: String,
    pub connected: bool,
    pub projects: Vec<SettingsSearchProjectInfo>,
}

/// An extension setting that applies to this platform.
#[derive(Clone)]
pub struct SettingsSearchExtension {
    pub extension: String,
    pub value: SettingsPage,
}

/// Input to [`settings_search_index`].
pub struct SettingsSearchIndexInput<'a, F>
where
    F: Fn(&str) -> String,
{
    pub servers: &'a [SettingsSearchServer],
    pub desktop: bool,
    pub browser: bool,
    pub mobile: bool,
    pub translate: F,
    pub extensions: &'a [SettingsSearchExtension],
}

fn parse_project_icon(value: Option<&Value>) -> Option<ProjectIcon> {
    let icon: ProjectIcon = serde_json::from_value(value?.clone()).ok()?;
    if icon.color.is_none() && icon.url.is_none() && icon.r#override.is_none() {
        None
    } else {
        Some(icon)
    }
}

/// Converts a [`LocalProject`] into [`SettingsSearchProjectInfo`].
pub fn project_info_from_local(local: &LocalProject) -> SettingsSearchProjectInfo {
    let project = local.project.as_ref();
    SettingsSearchProjectInfo {
        id: project.map(|p| p.id.clone()),
        worktree: local.worktree.clone(),
        name: project.and_then(|p| p.name.clone()),
        icon: project.and_then(|p| parse_project_icon(p.extra.get("icon"))),
        expanded: local.expanded,
    }
}

/// Converts a [`SettingsProject`] into [`SettingsSearchProjectInfo`].
pub fn project_info_from_settings_project(project: &SettingsProject) -> SettingsSearchProjectInfo {
    SettingsSearchProjectInfo {
        id: Some(project.project.id.clone()),
        worktree: project.project.worktree.clone(),
        name: project.project.name.clone(),
        icon: parse_project_icon(project.project.extra.get("icon")),
        expanded: project.expanded,
    }
}

fn project_tab_to_root(tab: SettingsProjectTab) -> SettingsRootTab {
    match tab {
        SettingsProjectTab::General => SettingsRootTab::General,
        SettingsProjectTab::Workspaces => SettingsRootTab::Workspaces,
        SettingsProjectTab::Extensions => SettingsRootTab::Extensions,
    }
}

fn host_view_root_tab(view: &SettingsHostView) -> SettingsRootTab {
    match view {
        SettingsHostView::Root { tab, .. } => *tab,
        SettingsHostView::Server { tab, .. } => tab.into_root_tab(),
        SettingsHostView::Project { tab, .. } => project_tab_to_root(*tab),
    }
}

fn host_view_into_settings_view(view: SettingsHostView) -> SettingsView {
    match view {
        SettingsHostView::Root {
            tab,
            subtab,
            target,
            search_activation,
        } => SettingsView::Root {
            tab: tab.into(),
            subtab,
            target,
            search_activation,
        },
        SettingsHostView::Server {
            server,
            tab,
            subtab,
            target,
            search_activation,
        } => SettingsView::Server {
            server,
            tab,
            subtab,
            target,
            search_activation,
        },
        SettingsHostView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target,
            search_activation,
        } => SettingsView::Project {
            server,
            project,
            tab,
            parent,
            subtab,
            target,
            search_activation,
        },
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

struct AddScope<'a> {
    owner: &'a str,
    server: Option<&'a str>,
    project: Option<&'a str>,
    project_name: Option<&'a str>,
}

fn push_host_entry<Tab: Copy, F: Fn(&str) -> String>(
    items: &mut Vec<SettingsSearchResult>,
    translate: &F,
    entry: &SettingsCatalogEntry<Tab>,
    host_view: SettingsHostView,
    scope: AddScope<'_>,
) {
    let root_tab = host_view_root_tab(&host_view);
    let is_root = matches!(host_view, SettingsHostView::Root { .. });
    let view = host_view_into_settings_view(host_view);
    let tab_str = view_tab_str(&view);
    let target = view_target(&view);
    let subtab = view_subtab(&view);

    let page = if scope.server.is_none() && tab_str == "general" && target.is_some() {
        format!(
            "{} / {}",
            translate(page_label(SettingsRootTab::General)),
            translate(entry.section.unwrap_or("settings.general.section.general"))
        )
    } else {
        let key = entry.section.unwrap_or_else(|| {
            if !is_root && tab_str == "general" {
                "settings.general.section.general"
            } else {
                page_label(root_tab)
            }
        });
        translate(key)
    };

    let id = json!([
        scope.server,
        scope.project,
        tab_str,
        target,
        subtab.map(SettingsSubtab::as_str),
        entry.label
    ])
    .to_string();

    items.push(SettingsSearchResult {
        id,
        title: translate(entry.label),
        description: entry.description.map(translate).unwrap_or_default(),
        keywords: entry.keywords.unwrap_or("").to_owned(),
        owner: scope.owner.to_owned(),
        page,
        server: scope.server.map(str::to_owned),
        project: scope.project.map(str::to_owned),
        project_name: scope.project_name.map(str::to_owned),
        project_info: None,
        entity: None,
        top_level: Some(target.is_none() && subtab.is_none() && scope.project.is_none()),
        icon: Some(page_icon(root_tab).to_owned()),
        view,
    });
}

// Extension entries are keyed by extension and entry id; their copy is already translated.
fn push_extension_entry(
    items: &mut Vec<SettingsSearchResult>,
    item: &SettingsSearchExtension,
    entry: &SettingEntry,
    view: SettingsView,
    page: &str,
    scope: AddScope<'_>,
) {
    let tab_str = view_tab_str(&view);
    let target = view_target(&view);
    let subtab = view_subtab(&view);
    let id = json!([
        scope.server,
        scope.project,
        tab_str,
        target,
        subtab.map(SettingsSubtab::as_str),
        format!("{}:{}", item.extension, entry.id)
    ])
    .to_string();

    // Rows placed in a host section read like the host's own rows there.
    let icon = if item.value.section == Some(SettingsHostSection::General) {
        page_icon(SettingsRootTab::General).to_owned()
    } else {
        item.value
            .icon
            .clone()
            .unwrap_or_else(|| page_icon(SettingsRootTab::Extensions).to_owned())
    };

    items.push(SettingsSearchResult {
        id,
        title: entry.title.clone(),
        description: entry.description.clone().unwrap_or_default(),
        keywords: entry.keywords.clone().unwrap_or_default(),
        owner: scope.owner.to_owned(),
        page: page.to_owned(),
        server: scope.server.map(str::to_owned),
        project: scope.project.map(str::to_owned),
        project_name: scope.project_name.map(str::to_owned),
        project_info: None,
        entity: None,
        top_level: Some(target.is_none() && scope.project.is_none()),
        icon: Some(icon),
        view,
    });
}

/// Builds the full settings search index across client, extension, server, and project scopes.
pub fn settings_search_index<F>(input: SettingsSearchIndexInput<'_, F>) -> Vec<SettingsSearchResult>
where
    F: Fn(&str) -> String,
{
    let mut items: Vec<SettingsSearchResult> = Vec::new();
    let translate = &input.translate;

    for entry in CLIENT_SETTINGS {
        if entry.available == Some(SettingsSearchAvailability::Desktop) && !input.desktop {
            continue;
        }
        if entry.available == Some(SettingsSearchAvailability::Browser) && !input.browser {
            continue;
        }
        if entry.available == Some(SettingsSearchAvailability::Mobile) && !input.mobile {
            continue;
        }
        push_host_entry(
            &mut items,
            translate,
            entry,
            SettingsHostView::Root {
                tab: entry.tab,
                subtab: None,
                target: entry.target.map(str::to_owned),
                search_activation: None,
            },
            AddScope {
                owner: "",
                server: None,
                project: None,
                project_name: None,
            },
        );
    }

    for item in input.extensions {
        let setting = &item.value;
        if matches!(
            setting.page,
            Some(SettingsHostPage::Servers | SettingsHostPage::Extensions)
        ) {
            continue;
        }

        if setting.page == Some(SettingsHostPage::General) {
            let section = if setting.section.is_some() {
                translate("settings.general.section.general")
            } else {
                setting.title.clone()
            };
            let page = format!("{} / {}", translate(page_label(SettingsRootTab::General)), section);
            for entry in &setting.entries {
                push_extension_entry(
                    &mut items,
                    item,
                    entry,
                    SettingsView::Root {
                        tab: SettingsRootTab::General.into(),
                        subtab: None,
                        target: Some(entry.id.clone()),
                        search_activation: None,
                    },
                    &page,
                    AddScope {
                        owner: "",
                        server: None,
                        project: None,
                        project_name: None,
                    },
                );
            }
            continue;
        }

        // A SettingsPage without a host page is an extension tab under its id.
        let tab = SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(setting.id.clone()));
        let page_entry = setting
            .entries
            .iter()
            .find(|entry| entry.id == setting.id);
        let root_entry = SettingEntry {
            id: setting.id.clone(),
            title: setting.title.clone(),
            description: page_entry.and_then(|entry| entry.description.clone()),
            keywords: page_entry.and_then(|entry| entry.keywords.clone()),
        };
        push_extension_entry(
            &mut items,
            item,
            &root_entry,
            SettingsView::Root {
                tab: tab.clone(),
                subtab: None,
                target: None,
                search_activation: None,
            },
            &setting.title,
            AddScope {
                owner: "",
                server: None,
                project: None,
                project_name: None,
            },
        );

        for entry in &setting.entries {
            if entry.id == setting.id {
                continue;
            }
            push_extension_entry(
                &mut items,
                item,
                entry,
                SettingsView::Root {
                    tab: tab.clone(),
                    subtab: None,
                    target: Some(entry.id.clone()),
                    search_activation: None,
                },
                &setting.title,
                AddScope {
                    owner: "",
                    server: None,
                    project: None,
                    project_name: None,
                },
            );
        }
    }

    let single_server = input.servers.len() == 1;
    let project_parent = if input.servers.len() > 1 {
        SettingsProjectParent::Server
    } else {
        SettingsProjectParent::Root
    };

    for server in input.servers {
        let server_view = |tab: SettingsServerTab,
                           target: Option<String>,
                           subtab: Option<SettingsSubtab>|
         -> SettingsHostView {
            if single_server {
                SettingsHostView::Root {
                    tab: if tab == SettingsServerTab::General {
                        SettingsRootTab::Servers
                    } else {
                        tab.into_root_tab()
                    },
                    subtab,
                    target,
                    search_activation: None,
                }
            } else {
                SettingsHostView::Server {
                    server: server.key.clone(),
                    tab,
                    subtab,
                    target,
                    search_activation: None,
                }
            }
        };

        items.push(SettingsSearchResult {
            id: format!("server:{}", server.key),
            entity: Some(true),
            title: server.name.clone(),
            description: String::new(),
            keywords: String::new(),
            owner: translate("settings.tab.servers"),
            page: translate("settings.server.section.connection"),
            server: Some(server.key.clone()),
            project: None,
            project_name: None,
            project_info: None,
            top_level: None,
            icon: None,
            view: host_view_into_settings_view(server_view(SettingsServerTab::General, None, None)),
        });

        if !server.connected {
            continue;
        }

        for entry in SERVER_SETTINGS {
            push_host_entry(
                &mut items,
                translate,
                entry,
                server_view(entry.tab, entry.target.map(str::to_owned), entry.subtab),
                AddScope {
                    owner: &server.name,
                    server: Some(&server.key),
                    project: None,
                    project_name: None,
                },
            );
        }

        // Sections on the servers page render under each server's general page.
        for item in input.extensions {
            if item.value.page == Some(SettingsHostPage::Extensions) {
                for entry in &item.value.entries {
                    push_extension_entry(
                        &mut items,
                        item,
                        entry,
                        host_view_into_settings_view(server_view(
                            SettingsServerTab::Extensions,
                            Some(entry.id.clone()),
                            Some(SettingsSubtab::Plugins),
                        )),
                        &item.value.title,
                        AddScope {
                            owner: &server.name,
                            server: Some(&server.key),
                            project: None,
                            project_name: None,
                        },
                    );
                }
                continue;
            }
            if item.value.page != Some(SettingsHostPage::Servers) {
                continue;
            }
            for entry in &item.value.entries {
                push_extension_entry(
                    &mut items,
                    item,
                    entry,
                    host_view_into_settings_view(server_view(
                        SettingsServerTab::General,
                        Some(entry.id.clone()),
                        None,
                    )),
                    &item.value.title,
                    AddScope {
                        owner: &server.name,
                        server: Some(&server.key),
                        project: None,
                        project_name: None,
                    },
                );
            }
        }

        for project in &server.projects {
            let destination = SettingsView::Project {
                server: server.key.clone(),
                project: project.worktree.clone(),
                tab: SettingsProjectTab::General,
                parent: project_parent,
                subtab: None,
                target: None,
                search_activation: None,
            };
            let name = display_name(project.name.as_deref(), &project.worktree);
            items.push(SettingsSearchResult {
                id: format!("project:{}:{}", server.key, project.worktree),
                entity: Some(true),
                title: name.clone(),
                description: String::new(),
                keywords: String::new(),
                owner: server.name.clone(),
                page: translate("settings.tab.projects"),
                server: Some(server.key.clone()),
                project: Some(project.worktree.clone()),
                project_name: None,
                project_info: Some(project.clone()),
                top_level: None,
                icon: None,
                view: destination,
            });

            let has_override = project
                .icon
                .as_ref()
                .and_then(|icon| icon.r#override.as_deref())
                .is_some_and(|value| !value.is_empty());
            let owner = format!("{} · {}", server.name, name);

            for entry in PROJECT_SETTINGS {
                if entry.target == Some("settings-project-color") && has_override {
                    continue;
                }
                push_host_entry(
                    &mut items,
                    translate,
                    entry,
                    SettingsHostView::Project {
                        server: server.key.clone(),
                        project: project.worktree.clone(),
                        tab: entry.tab,
                        parent: project_parent,
                        subtab: entry.subtab,
                        target: entry.target.map(str::to_owned),
                        search_activation: None,
                    },
                    AddScope {
                        owner: &owner,
                        server: Some(&server.key),
                        project: Some(&project.worktree),
                        project_name: Some(&name),
                    },
                );
            }

            for item in input.extensions {
                if item.value.page != Some(SettingsHostPage::Extensions) {
                    continue;
                }
                for entry in &item.value.entries {
                    push_extension_entry(
                        &mut items,
                        item,
                        entry,
                        SettingsView::Project {
                            server: server.key.clone(),
                            project: project.worktree.clone(),
                            tab: SettingsProjectTab::Extensions,
                            parent: project_parent,
                            subtab: Some(SettingsSubtab::Plugins),
                            target: Some(entry.id.clone()),
                            search_activation: None,
                        },
                        &item.value.title,
                        AddScope {
                            owner: &owner,
                            server: Some(&server.key),
                            project: Some(&project.worktree),
                            project_name: Some(&name),
                        },
                    );
                }
            }
        }
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::search_results::rank_settings;
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;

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

    fn default_project() -> SettingsSearchProjectInfo {
        SettingsSearchProjectInfo {
            id: Some("proj_opencode".to_owned()),
            name: Some("OpenCode".to_owned()),
            worktree: "/projects/opencode".to_owned(),
            icon: None,
            expanded: false,
        }
    }

    fn default_servers() -> Vec<SettingsSearchServer> {
        let proj = default_project();
        vec![
            SettingsSearchServer {
                key: "local".to_owned(),
                name: "Local server".to_owned(),
                connected: true,
                projects: vec![proj.clone()],
            },
            SettingsSearchServer {
                key: "remote".to_owned(),
                name: "Build server".to_owned(),
                connected: true,
                projects: vec![proj],
            },
        ]
    }

    fn root_view() -> SettingsView {
        SettingsView::Root {
            tab: SettingsRootTab::General.into(),
            subtab: None,
            target: None,
            search_activation: None,
        }
    }

    fn build(
        servers: &[SettingsSearchServer],
        desktop: bool,
        browser: bool,
        mobile: bool,
        extensions: &[SettingsSearchExtension],
    ) -> Vec<SettingsSearchResult> {
        let dict = strings();
        settings_search_index(SettingsSearchIndexInput {
            servers,
            desktop,
            browser,
            mobile,
            translate: |key| dict.get(key).copied().unwrap_or(key).to_owned(),
            extensions,
        })
    }

    #[test]
    fn uses_concrete_server_identity_and_adapts_single_server_destinations() {
        let servers = default_servers();
        let root = root_view();
        let multi: Vec<SettingsView> = rank_settings("models", &build(&servers, false, false, false, &[]), &root)
            .into_iter()
            .filter(|item| item.top_level == Some(true))
            .map(|item| item.view)
            .collect();
        assert_eq!(
            multi,
            vec![
                SettingsView::Server {
                    server: "local".to_owned(),
                    tab: SettingsServerTab::Models,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
                SettingsView::Server {
                    server: "remote".to_owned(),
                    tab: SettingsServerTab::Models,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
            ]
        );

        let single = rank_settings(
            "models",
            &build(&servers[..1], false, false, false, &[]),
            &root,
        )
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
        let mut disconnected = default_servers()[0].clone();
        disconnected.connected = false;
        let items = build(&[disconnected], false, false, false, &[]);
        let server_ids: Vec<&str> = items
            .iter()
            .filter(|item| item.server.is_some())
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(server_ids, vec!["server:local"]);

        let root = root_view();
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
        let servers = default_servers();
        let targets = |desktop, browser, mobile| -> Vec<String> {
            build(&servers, desktop, browser, mobile, &[])
                .into_iter()
                .filter_map(|item| view_target(&item.view).map(str::to_owned))
                .collect()
        };

        let none = targets(false, false, false);
        assert!(!none.contains(&"settings-pinch-zoom".to_owned()));
        assert!(!none.contains(&"settings-experimental-browser".to_owned()));
        assert!(!none.contains(&"settings-show-project-icon".to_owned()));
        assert!(none.contains(&"settings-show-navigation".to_owned()));
        assert!(!none.contains(&"settings-mobile-titlebar-bottom".to_owned()));
        assert!(!none.contains(&"settings-install-app".to_owned()));

        let desktop = targets(true, false, false);
        assert!(desktop.contains(&"settings-pinch-zoom".to_owned()));
        assert!(!desktop.contains(&"settings-install-app".to_owned()));

        let browser = targets(false, true, false);
        assert!(browser.contains(&"settings-install-app".to_owned()));
        assert!(!browser.contains(&"settings-experimental-browser".to_owned()));

        let mobile = targets(false, false, true);
        assert!(mobile.contains(&"settings-mobile-titlebar-bottom".to_owned()));
    }

    #[test]
    fn uses_section_labels_and_stable_identities_independent_of_translated_text() {
        let servers = default_servers();
        let dict = strings();
        let items = build(&servers, false, false, false, &[]);
        let unique_ids: HashSet<&str> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(unique_ids.len(), items.len());

        let translated = settings_search_index(SettingsSearchIndexInput {
            servers: &servers,
            desktop: false,
            browser: false,
            mobile: false,
            translate: |key| format!("translated {}", dict.get(key).copied().unwrap_or(key)),
            extensions: &[],
        });
        let ids_a: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        let ids_b: Vec<&str> = translated.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids_b, ids_a);

        let root = root_view();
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
        assert!(!items
            .iter()
            .any(|item| view_target(&item.view) == Some("settings-project-startup")));
    }

    #[test]
    fn retains_project_avatars_and_excludes_color_when_custom_icon_owns_appearance() {
        let mut with_icon = default_project();
        with_icon.icon = Some(ProjectIcon {
            color: Some("orange".to_owned()),
            url: None,
            r#override: Some("data:image/png;base64,example".to_owned()),
        });
        let mut server = default_servers()[0].clone();
        server.projects = vec![with_icon.clone()];
        let items = build(&[server], false, false, false, &[]);
        let root = root_view();
        assert_eq!(
            rank_settings("opencode", &items, &root)[0].project_info,
            Some(with_icon)
        );
        assert!(rank_settings("opencode color", &items, &root).is_empty());
    }

    #[test]
    fn indexes_contributed_plugin_general_server_and_root_extension_settings() {
        let servers = default_servers();
        let extensions = vec![
            SettingsSearchExtension {
                extension: "custom-components".to_owned(),
                value: SettingsPage {
                    id: "custom-components".to_owned(),
                    page: Some(SettingsHostPage::Extensions),
                    section: Some(SettingsHostSection::Plugins),
                    title: "Custom components".to_owned(),
                    icon: None,
                    available: None,
                    entries: vec![SettingEntry {
                        id: "component-management".to_owned(),
                        title: "Manage custom components".to_owned(),
                        description: None,
                        keywords: None,
                    }],
                    render: Arc::new(|_| String::new()),
                },
            },
            SettingsSearchExtension {
                extension: "browser".to_owned(),
                value: SettingsPage {
                    id: "browser-page".to_owned(),
                    page: None,
                    section: None,
                    title: "Browser".to_owned(),
                    icon: Some("globe".to_owned()),
                    available: None,
                    entries: vec![
                        SettingEntry {
                            id: "browser-page".to_owned(),
                            title: "Ignored duplicate title".to_owned(),
                            description: Some("Top-level description".to_owned()),
                            keywords: Some("chromium".to_owned()),
                        },
                        SettingEntry {
                            id: "browser-profile".to_owned(),
                            title: "Browser profile".to_owned(),
                            description: None,
                            keywords: None,
                        },
                    ],
                    render: Arc::new(|_| String::new()),
                },
            },
            SettingsSearchExtension {
                extension: "updater".to_owned(),
                value: SettingsPage {
                    id: "updater-general".to_owned(),
                    page: Some(SettingsHostPage::General),
                    section: Some(SettingsHostSection::General),
                    title: "Updater".to_owned(),
                    icon: Some("download".to_owned()),
                    available: None,
                    entries: vec![SettingEntry {
                        id: "auto-update".to_owned(),
                        title: "Automatic updates".to_owned(),
                        description: None,
                        keywords: None,
                    }],
                    render: Arc::new(|_| String::new()),
                },
            },
        ];

        let all = build(&servers, false, false, false, &extensions);
        let plugin_items: Vec<&SettingsSearchResult> = all
            .iter()
            .filter(|item| item.title == "Manage custom components")
            .collect();
        let views: Vec<SettingsView> = plugin_items.iter().map(|i| i.view.clone()).collect();
        assert_eq!(
            views,
            vec![
                SettingsView::Server {
                    server: "local".to_owned(),
                    tab: SettingsServerTab::Extensions,
                    subtab: Some(SettingsSubtab::Plugins),
                    target: Some("component-management".to_owned()),
                    search_activation: None,
                },
                SettingsView::Project {
                    server: "local".to_owned(),
                    project: "/projects/opencode".to_owned(),
                    tab: SettingsProjectTab::Extensions,
                    parent: SettingsProjectParent::Server,
                    subtab: Some(SettingsSubtab::Plugins),
                    target: Some("component-management".to_owned()),
                    search_activation: None,
                },
                SettingsView::Server {
                    server: "remote".to_owned(),
                    tab: SettingsServerTab::Extensions,
                    subtab: Some(SettingsSubtab::Plugins),
                    target: Some("component-management".to_owned()),
                    search_activation: None,
                },
                SettingsView::Project {
                    server: "remote".to_owned(),
                    project: "/projects/opencode".to_owned(),
                    tab: SettingsProjectTab::Extensions,
                    parent: SettingsProjectParent::Server,
                    subtab: Some(SettingsSubtab::Plugins),
                    target: Some("component-management".to_owned()),
                    search_activation: None,
                },
            ]
        );
        let projects: Vec<Option<&str>> = plugin_items
            .iter()
            .map(|i| i.project.as_deref())
            .collect();
        assert_eq!(
            projects,
            vec![
                None,
                Some("/projects/opencode"),
                None,
                Some("/projects/opencode")
            ]
        );
        let ids: HashSet<&str> = plugin_items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), 4);
        assert!(!plugin_items
            .iter()
            .any(|i| view_tab_str(&i.view) == "custom-components"));

        // Extension root page merges matching entry metadata without duplicating the entry.
        let browser_top: Vec<&SettingsSearchResult> = all
            .iter()
            .filter(|i| view_tab_str(&i.view) == "browser-page")
            .collect();
        assert_eq!(browser_top.len(), 2);
        assert_eq!(browser_top[0].title, "Browser");
        assert_eq!(browser_top[0].description, "Top-level description");
        assert_eq!(browser_top[0].keywords, "chromium");
        assert_eq!(browser_top[0].icon.as_deref(), Some("globe"));
        assert_eq!(browser_top[0].top_level, Some(true));
        assert_eq!(browser_top[1].title, "Browser profile");
        assert_eq!(browser_top[1].top_level, Some(false));

        // Extension rows placed in host general section inherit host general icon and page label.
        let updater = all
            .iter()
            .find(|i| i.title == "Automatic updates")
            .unwrap();
        assert_eq!(updater.page, "Preferences / General");
        assert_eq!(updater.icon.as_deref(), Some("sliders"));
    }
}
