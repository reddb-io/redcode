//! 1:1 port of `packages/app/src/settings/route.ts`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::form_urlencoded;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsRootTab {
    General,
    Appearance,
    Voice,
    Notifications,
    Shortcuts,
    Projects,
    Workspaces,
    Providers,
    Models,
    Reporting,
    AgentTools,
    Extensions,
    Servers,
    Experimental,
    GuiExtensions,
    About,
}

impl SettingsRootTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Voice => "voice",
            Self::Notifications => "notifications",
            Self::Shortcuts => "shortcuts",
            Self::Projects => "projects",
            Self::Workspaces => "workspaces",
            Self::Providers => "providers",
            Self::Models => "models",
            Self::Reporting => "reporting",
            Self::AgentTools => "agent-tools",
            Self::Extensions => "extensions",
            Self::Servers => "servers",
            Self::Experimental => "experimental",
            Self::GuiExtensions => "gui-extensions",
            Self::About => "about",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "appearance" => Some(Self::Appearance),
            "voice" => Some(Self::Voice),
            "notifications" => Some(Self::Notifications),
            "shortcuts" => Some(Self::Shortcuts),
            "projects" => Some(Self::Projects),
            "workspaces" => Some(Self::Workspaces),
            "providers" => Some(Self::Providers),
            "models" => Some(Self::Models),
            "reporting" => Some(Self::Reporting),
            "agent-tools" => Some(Self::AgentTools),
            "extensions" => Some(Self::Extensions),
            "servers" => Some(Self::Servers),
            "experimental" => Some(Self::Experimental),
            "gui-extensions" => Some(Self::GuiExtensions),
            "about" => Some(Self::About),
            _ => None,
        }
    }
}

/// A root page a GUI extension contributes; the value is its SettingsPage id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SettingsExtensionTab(pub String);

impl SettingsExtensionTab {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingsRootOrExtensionTab {
    Root(SettingsRootTab),
    Extension(SettingsExtensionTab),
}

impl SettingsRootOrExtensionTab {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Root(tab) => tab.as_str(),
            Self::Extension(tab) => tab.as_str(),
        }
    }
}

impl From<SettingsRootTab> for SettingsRootOrExtensionTab {
    fn from(value: SettingsRootTab) -> Self {
        Self::Root(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsServerTab {
    General,
    Projects,
    Workspaces,
    Providers,
    Models,
    Extensions,
    Reporting,
    AgentTools,
}

impl SettingsServerTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Projects => "projects",
            Self::Workspaces => "workspaces",
            Self::Providers => "providers",
            Self::Models => "models",
            Self::Extensions => "extensions",
            Self::Reporting => "reporting",
            Self::AgentTools => "agent-tools",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "projects" => Some(Self::Projects),
            "workspaces" => Some(Self::Workspaces),
            "providers" => Some(Self::Providers),
            "models" => Some(Self::Models),
            "extensions" => Some(Self::Extensions),
            "reporting" => Some(Self::Reporting),
            "agent-tools" => Some(Self::AgentTools),
            _ => None,
        }
    }

    pub fn into_root_tab(self) -> SettingsRootTab {
        match self {
            Self::General => SettingsRootTab::General,
            Self::Projects => SettingsRootTab::Projects,
            Self::Workspaces => SettingsRootTab::Workspaces,
            Self::Providers => SettingsRootTab::Providers,
            Self::Models => SettingsRootTab::Models,
            Self::Extensions => SettingsRootTab::Extensions,
            Self::Reporting => SettingsRootTab::Reporting,
            Self::AgentTools => SettingsRootTab::AgentTools,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsProjectTab {
    General,
    Workspaces,
    Extensions,
}

impl SettingsProjectTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Workspaces => "workspaces",
            Self::Extensions => "extensions",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "workspaces" => Some(Self::Workspaces),
            "extensions" => Some(Self::Extensions),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsSubtab {
    Mcps,
    Plugins,
    Skills,
    Tools,
    Lsps,
}

impl SettingsSubtab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mcps => "mcps",
            Self::Plugins => "plugins",
            Self::Skills => "skills",
            Self::Tools => "tools",
            Self::Lsps => "lsps",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mcps" => Some(Self::Mcps),
            "plugins" => Some(Self::Plugins),
            "skills" => Some(Self::Skills),
            "tools" => Some(Self::Tools),
            "lsps" => Some(Self::Lsps),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsProjectParent {
    Root,
    Server,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsTransientView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_activation: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SettingsView {
    Root {
        tab: SettingsRootOrExtensionTab,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
    Server {
        server: String,
        tab: SettingsServerTab,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
    Project {
        server: String,
        project: String,
        tab: SettingsProjectTab,
        parent: SettingsProjectParent,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
}

/// A view of a page the host owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SettingsHostView {
    Root {
        tab: SettingsRootTab,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
    Server {
        server: String,
        tab: SettingsServerTab,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
    Project {
        server: String,
        project: String,
        tab: SettingsProjectTab,
        parent: SettingsProjectParent,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtab: Option<SettingsSubtab>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(rename = "searchActivation", skip_serializing_if = "Option::is_none")]
        search_activation: Option<u64>,
    },
}

pub fn parse_settings_view(
    search: &str,
    multiple_servers: bool,
    transient: Option<SettingsTransientView>,
    extension_tabs: Option<&HashSet<String>>,
) -> SettingsView {
    let query = search.strip_prefix('?').unwrap_or(search);
    let mut server: Option<String> = None;
    let mut project: Option<String> = None;
    let mut raw_tab: Option<String> = None;
    let mut raw_subtab: Option<String> = None;

    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "server" if server.is_none() => server = Some(value.into_owned()),
            "project" if project.is_none() => project = Some(value.into_owned()),
            "tab" if raw_tab.is_none() => raw_tab = Some(value.into_owned()),
            "subtab" if raw_subtab.is_none() => raw_subtab = Some(value.into_owned()),
            _ => {}
        }
    }

    let has_project = project.as_deref().is_some_and(|p| !p.is_empty());
    let has_server = server.as_deref().is_some_and(|s| !s.is_empty());
    let legacy_tools = !has_project && raw_tab.as_deref() == Some("agent-tools");
    let tab = if legacy_tools {
        "extensions"
    } else {
        raw_tab.as_deref().unwrap_or("general")
    };
    let subtab = if legacy_tools {
        Some("tools")
    } else {
        raw_subtab.as_deref()
    };
    let nested = subtab
        .filter(|_| tab == "extensions")
        .and_then(SettingsSubtab::parse);

    let transient = transient.unwrap_or_default();

    if let (Some(project_val), Some(server_val)) = (
        project.filter(|p| !p.is_empty()),
        server.as_ref().filter(|s| !s.is_empty()).cloned(),
    ) && let Some(project_tab) = SettingsProjectTab::parse(tab)
    {
        return SettingsView::Project {
            server: server_val,
            project: project_val,
            parent: if multiple_servers {
                SettingsProjectParent::Server
            } else {
                SettingsProjectParent::Root
            },
            tab: project_tab,
            subtab: nested.filter(|s| *s != SettingsSubtab::Tools),
            target: transient.target,
            search_activation: transient.search_activation,
        };
    }

    if !has_project
        && let Some(server_val) = server.filter(|s| !s.is_empty())
        && let Some(server_tab) = SettingsServerTab::parse(tab)
    {
        return SettingsView::Server {
            server: server_val,
            tab: server_tab,
            subtab: nested.filter(|s| *s != SettingsSubtab::Lsps),
            target: transient.target,
            search_activation: transient.search_activation,
        };
    }

    if !has_project && !has_server {
        if let Some(root_tab) = SettingsRootTab::parse(tab) {
            return SettingsView::Root {
                tab: SettingsRootOrExtensionTab::Root(root_tab),
                subtab: nested.filter(|s| *s != SettingsSubtab::Lsps),
                target: transient.target,
                search_activation: transient.search_activation,
            };
        }

        if let Some(tabs) = extension_tabs
            && is_extension_tab(tab, tabs)
        {
            return SettingsView::Root {
                tab: SettingsRootOrExtensionTab::Extension(SettingsExtensionTab(tab.to_string())),
                subtab: None,
                target: transient.target,
                search_activation: transient.search_activation,
            };
        }
    }

    SettingsView::Root {
        tab: SettingsRootOrExtensionTab::Root(SettingsRootTab::General),
        subtab: None,
        target: transient.target,
        search_activation: transient.search_activation,
    }
}

pub fn settings_view_url(view: &SettingsView) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());

    match view {
        SettingsView::Root { tab, subtab, .. } => {
            let tab_str = tab.as_str();
            if tab_str != "general" {
                serializer.append_pair("tab", tab_str);
            }
            if tab_str == "extensions"
                && let Some(sub) = subtab
            {
                serializer.append_pair("subtab", sub.as_str());
            }
        }
        SettingsView::Server {
            server,
            tab,
            subtab,
            ..
        } => {
            serializer.append_pair("server", server);
            let tab_str = tab.as_str();
            if tab_str != "general" {
                serializer.append_pair("tab", tab_str);
            }
            if tab_str == "extensions"
                && let Some(sub) = subtab
            {
                serializer.append_pair("subtab", sub.as_str());
            }
        }
        SettingsView::Project {
            server,
            project,
            tab,
            subtab,
            ..
        } => {
            serializer.append_pair("server", server);
            serializer.append_pair("project", project);
            let tab_str = tab.as_str();
            if tab_str != "general" {
                serializer.append_pair("tab", tab_str);
            }
            if tab_str == "extensions"
                && let Some(sub) = subtab
            {
                serializer.append_pair("subtab", sub.as_str());
            }
        }
    }

    let search = serializer.finish();
    if search.is_empty() {
        "/settings".to_string()
    } else {
        format!("/settings?{search}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedirectServer {
    pub key: String,
    pub connected: bool,
    pub starting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsViewRedirect {
    Back,
    Server { server: String },
    Root { tab: SettingsRootTab },
}

/// Where a server or project view must go when its server is gone, unreachable, or the only one.
pub fn settings_view_redirect(
    view: &SettingsView,
    loaded: bool,
    servers: &[RedirectServer],
) -> Option<SettingsViewRedirect> {
    if !loaded {
        return None;
    }

    let server_key = match view {
        SettingsView::Root { .. } => return None,
        SettingsView::Server { server, .. } | SettingsView::Project { server, .. } => {
            server.as_str()
        }
    };

    let Some(server) = servers.iter().find(|item| item.key == server_key) else {
        return Some(SettingsViewRedirect::Back);
    };

    // A starting WSL or SSH server connects shortly; only an unavailable one leaves the project page.
    if matches!(view, SettingsView::Project { .. }) && !server.connected && !server.starting {
        return Some(SettingsViewRedirect::Server {
            server: server.key.clone(),
        });
    }

    if let SettingsView::Server { tab, .. } = view
        && servers.len() == 1
    {
        return Some(SettingsViewRedirect::Root {
            tab: if *tab == SettingsServerTab::General {
                SettingsRootTab::Servers
            } else {
                tab.into_root_tab()
            },
        });
    }

    None
}

pub fn is_root_tab(value: &str) -> bool {
    SettingsRootTab::parse(value).is_some()
}

/// Host tabs win over an extension page with the same id.
pub fn is_extension_tab(value: &str, tabs: &HashSet<String>) -> bool {
    !is_root_tab(value) && tabs.contains(value)
}

pub fn is_server_tab(value: &str) -> bool {
    SettingsServerTab::parse(value).is_some()
}

pub fn is_project_tab(value: &str) -> bool {
    SettingsProjectTab::parse(value).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    fn search_of(path: &str) -> String {
        let parsed = Url::parse(&format!("http://localhost{path}")).unwrap();
        parsed
            .query()
            .map(|q| format!("?{q}"))
            .unwrap_or_default()
    }

    fn query_param(path: &str, name: &str) -> Option<String> {
        let parsed = Url::parse(&format!("http://localhost{path}")).unwrap();
        parsed
            .query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    }

    #[test]
    fn keeps_root_preferences_at_the_canonical_route() {
        let view = SettingsView::Root {
            tab: SettingsRootTab::General.into(),
            subtab: None,
            target: None,
            search_activation: None,
        };
        assert_eq!(settings_view_url(&view), "/settings");
        assert_eq!(parse_settings_view("", false, None, None), view);
    }

    #[test]
    fn round_trips_root_server_and_project_pages() {
        let root = SettingsView::Root {
            tab: SettingsRootTab::Appearance.into(),
            subtab: None,
            target: None,
            search_activation: None,
        };
        let server = SettingsView::Server {
            server: "wsl:Debian".to_string(),
            tab: SettingsServerTab::Models,
            subtab: None,
            target: None,
            search_activation: None,
        };
        let project = SettingsView::Project {
            server: "local".to_string(),
            project: "C:\\work folder".to_string(),
            parent: SettingsProjectParent::Server,
            tab: SettingsProjectTab::Extensions,
            subtab: Some(SettingsSubtab::Skills),
            target: None,
            search_activation: None,
        };

        assert_eq!(
            parse_settings_view(&search_of(&settings_view_url(&root)), false, None, None),
            root
        );
        assert_eq!(
            parse_settings_view(&search_of(&settings_view_url(&server)), true, None, None),
            server
        );
        assert_eq!(
            parse_settings_view(&search_of(&settings_view_url(&project)), true, None, None),
            project
        );
    }

    #[test]
    fn derives_project_ancestry_and_keeps_search_reveal_state_transient() {
        assert_eq!(
            parse_settings_view(
                "?server=local&project=%2Fwork&tab=extensions&subtab=plugins",
                false,
                Some(SettingsTransientView {
                    target: Some("settings-plugin".to_string()),
                    search_activation: Some(2),
                }),
                None,
            ),
            SettingsView::Project {
                server: "local".to_string(),
                project: "/work".to_string(),
                parent: SettingsProjectParent::Root,
                tab: SettingsProjectTab::Extensions,
                subtab: Some(SettingsSubtab::Plugins),
                target: Some("settings-plugin".to_string()),
                search_activation: Some(2),
            }
        );
    }

    #[test]
    fn maps_legacy_agent_tools_links_to_the_unified_host_extensions_tab() {
        for server in [None, Some("https://remote.example.test")] {
            let mut ser = form_urlencoded::Serializer::new(String::new());
            ser.append_pair("tab", "agent-tools");
            if let Some(s) = server {
                ser.append_pair("server", s);
            }
            let search = ser.finish();
            let view = parse_settings_view(&search, server.is_some(), None, None);
            let expected = match server {
                Some(s) => SettingsView::Server {
                    server: s.to_string(),
                    tab: SettingsServerTab::Extensions,
                    subtab: Some(SettingsSubtab::Tools),
                    target: None,
                    search_activation: None,
                },
                None => SettingsView::Root {
                    tab: SettingsRootTab::Extensions.into(),
                    subtab: Some(SettingsSubtab::Tools),
                    target: None,
                    search_activation: None,
                },
            };
            assert_eq!(view, expected);

            let canonical = settings_view_url(&view);
            assert_eq!(query_param(&canonical, "tab").as_deref(), Some("extensions"));
            assert_eq!(query_param(&canonical, "subtab").as_deref(), Some("tools"));
            assert_eq!(
                parse_settings_view(&search_of(&canonical), server.is_some(), None, None),
                view
            );
        }

        assert_eq!(
            parse_settings_view(
                "?server=local&project=%2Fwork&tab=extensions&subtab=tools",
                false,
                None,
                None,
            ),
            SettingsView::Project {
                server: "local".to_string(),
                project: "/work".to_string(),
                parent: SettingsProjectParent::Root,
                tab: SettingsProjectTab::Extensions,
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
    }

    #[test]
    fn keeps_a_restored_server_page_until_the_server_lists_load() {
        let view = SettingsView::Server {
            server: "wsl:Debian".to_string(),
            tab: SettingsServerTab::Models,
            subtab: None,
            target: None,
            search_activation: None,
        };
        let local = RedirectServer {
            key: "local".to_string(),
            connected: true,
            starting: false,
        };
        let wsl = RedirectServer {
            key: "wsl:Debian".to_string(),
            connected: false,
            starting: true,
        };

        assert_eq!(settings_view_redirect(&view, false, std::slice::from_ref(&local)), None);
        assert_eq!(
            settings_view_redirect(&view, true, &[local.clone(), wsl]),
            None
        );
        assert_eq!(
            settings_view_redirect(&view, true, &[local]),
            Some(SettingsViewRedirect::Back)
        );
    }

    #[test]
    fn keeps_a_project_page_while_its_server_starts() {
        let view = SettingsView::Project {
            server: "wsl:Debian".to_string(),
            project: "/work".to_string(),
            parent: SettingsProjectParent::Server,
            tab: SettingsProjectTab::General,
            subtab: None,
            target: None,
            search_activation: None,
        };
        let local = RedirectServer {
            key: "local".to_string(),
            connected: true,
            starting: false,
        };

        assert_eq!(
            settings_view_redirect(
                &view,
                true,
                &[
                    local.clone(),
                    RedirectServer {
                        key: "wsl:Debian".to_string(),
                        connected: false,
                        starting: true,
                    },
                ],
            ),
            None
        );
        assert_eq!(
            settings_view_redirect(
                &view,
                true,
                &[
                    local,
                    RedirectServer {
                        key: "wsl:Debian".to_string(),
                        connected: false,
                        starting: false,
                    },
                ],
            ),
            Some(SettingsViewRedirect::Server {
                server: "wsl:Debian".to_string(),
            })
        );
    }

    #[test]
    fn moves_a_single_servers_page_to_the_root_settings() {
        let local = RedirectServer {
            key: "local".to_string(),
            connected: true,
            starting: false,
        };
        assert_eq!(
            settings_view_redirect(
                &SettingsView::Server {
                    server: "local".to_string(),
                    tab: SettingsServerTab::General,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
                true,
                std::slice::from_ref(&local),
            ),
            Some(SettingsViewRedirect::Root {
                tab: SettingsRootTab::Servers,
            })
        );
        assert_eq!(
            settings_view_redirect(
                &SettingsView::Server {
                    server: "local".to_string(),
                    tab: SettingsServerTab::Models,
                    subtab: None,
                    target: None,
                    search_activation: None,
                },
                true,
                &[local],
            ),
            Some(SettingsViewRedirect::Root {
                tab: SettingsRootTab::Models,
            })
        );
    }

    #[test]
    fn falls_back_for_invalid_scope_and_tab_combinations() {
        let general = SettingsView::Root {
            tab: SettingsRootTab::General.into(),
            subtab: None,
            target: None,
            search_activation: None,
        };
        assert_eq!(parse_settings_view("?tab=unknown", false, None, None), general);
        assert_eq!(
            parse_settings_view("?project=%2Fwork&tab=extensions", false, None, None),
            general
        );
        assert_eq!(
            parse_settings_view("?server=local&tab=about", true, None, None),
            general
        );
        assert_eq!(parse_settings_view("?tab=toString", false, None, None), general);
        assert_eq!(
            parse_settings_view("?tab=extensions&subtab=toString", false, None, None),
            SettingsView::Root {
                tab: SettingsRootTab::Extensions.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
        assert_eq!(
            parse_settings_view("?tab=extensions&subtab=lsps", false, None, None),
            SettingsView::Root {
                tab: SettingsRootTab::Extensions.into(),
                subtab: None,
                target: None,
                search_activation: None,
            }
        );
    }
}
