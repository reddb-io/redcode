//! 1:1 port of `packages/app/src/settings/search-catalog.ts`.
//!
//! Metadata only: search must not mount settings pages or fetch their catalogs.

use crate::settings::surface::{
    SettingsProjectTab, SettingsRootTab, SettingsServerTab, SettingsSubtab,
};
use serde::{Deserialize, Serialize};

/// Platform filter on a settings search catalog entry (`available`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsSearchAvailability {
    Desktop,
    Browser,
    Mobile,
}

/// Static search catalog entry for a host settings page or row (`Entry<Tab>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsCatalogEntry<Tab: Copy> {
    pub tab: Tab,
    pub label: &'static str,
    pub target: Option<&'static str>,
    pub keywords: Option<&'static str>,
    pub description: Option<&'static str>,
    pub section: Option<&'static str>,
    pub subtab: Option<SettingsSubtab>,
    pub available: Option<SettingsSearchAvailability>,
}

/// Client-scoped settings catalog entries (`clientSettings`).
pub const CLIENT_SETTINGS: &[SettingsCatalogEntry<SettingsRootTab>] = &[
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.tab.preferences",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.timeline.width.title",
        description: Some("settings.timeline.width.description"),
        target: Some("settings-timeline-width"),
        keywords: Some("chat conversation width full wide column"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.section.appearance",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Voice,
        label: "voice.settings",
        target: None,
        keywords: Some("microphone dictation transcription audio"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.tab.notifications",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Shortcuts,
        label: "settings.shortcuts.title",
        target: None,
        keywords: Some("keybind keyboard hotkey"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::About,
        label: "settings.tab.about",
        target: None,
        keywords: Some("version license credits"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.language.title",
        target: Some("settings-language"),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.quitOptions.title",
        target: Some("settings-quit-options"),
        available: Some(SettingsSearchAvailability::Desktop),
        keywords: Some("background server quit close exit stop"),
        description: None,
        section: None,
        subtab: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.install.title",
        target: Some("settings-install-app"),
        available: Some(SettingsSearchAvailability::Browser),
        keywords: Some("PWA install Android iOS home screen standalone"),
        description: None,
        section: None,
        subtab: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "https.title",
        target: Some("settings-https-access"),
        keywords: Some("HTTPS PWA certificate tunnel relay secure phone mobile"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.showNavigation.title",
        description: Some("settings.general.row.showNavigation.description"),
        target: Some("settings-show-navigation"),
        keywords: Some("back forward history navigation buttons"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.workspaces.default.title",
        target: Some("settings-workspace-destination"),
        description: Some("settings.workspaces.default.description"),
        keywords: Some("worktree workspace default destination"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "command.permissions.autoaccept.enable",
        target: Some("settings-auto-accept-permissions"),
        keywords: Some("permissions approve allow auto accept"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.terminalPlacement.title",
        target: Some("settings-terminal-placement"),
        keywords: Some("terminal side bottom position"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.followUpBehavior.title",
        target: Some("settings-follow-up-behavior"),
        keywords: Some("queue steer follow up"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.pinchZoom.title",
        target: Some("settings-pinch-zoom"),
        available: Some(SettingsSearchAvailability::Desktop),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.mobileTitlebarBottom.title",
        target: Some("settings-mobile-titlebar-bottom"),
        available: Some(SettingsSearchAvailability::Mobile),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.timeline.detail",
        target: Some("settings-timeline-detail"),
        section: Some("settings.timeline.title"),
        keywords: Some("thinking reasoning tools timeline summary detailed"),
        description: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::General,
        label: "settings.general.row.showCustomAgents.title",
        target: Some("settings-show-custom-agents"),
        section: Some("settings.general.section.general"),
        keywords: None,
        description: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.row.colorScheme.title",
        target: Some("settings-color-scheme"),
        keywords: Some("dark mode light mode system"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.row.theme.title",
        target: Some("settings-theme"),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.appearance.density.title",
        description: Some("settings.appearance.density.description"),
        target: Some("settings-density"),
        keywords: Some("spacing compact comfortable dense"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.row.uiFont.title",
        target: Some("settings-ui-font"),
        keywords: Some("interface typeface"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.row.font.title",
        target: Some("settings-code-font"),
        keywords: Some("code typeface"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Appearance,
        label: "settings.general.row.terminalFont.title",
        target: Some("settings-terminal-font"),
        keywords: Some("terminal typeface"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.notifications.agent.title",
        target: Some("settings-notifications-agent"),
        section: Some("settings.general.section.notifications"),
        description: Some("settings.general.notifications.agent.description"),
        keywords: Some("desktop notifications agent"),
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.notifications.permissions.title",
        target: Some("settings-notifications-permissions"),
        section: Some("settings.general.section.notifications"),
        description: Some("settings.general.notifications.permissions.description"),
        keywords: Some("desktop notifications permissions"),
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.notifications.errors.title",
        target: Some("settings-notifications-errors"),
        section: Some("settings.general.section.notifications"),
        description: Some("settings.general.notifications.errors.description"),
        keywords: Some("desktop notifications errors"),
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.sounds.agent.title",
        target: Some("settings-sounds-agent"),
        section: Some("settings.general.section.sounds"),
        description: Some("settings.general.sounds.agent.description"),
        keywords: Some("sound audio agent"),
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.sounds.permissions.title",
        target: Some("settings-sounds-permissions"),
        section: Some("settings.general.section.sounds"),
        description: Some("settings.general.sounds.permissions.description"),
        keywords: Some("sound audio permissions"),
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsRootTab::Notifications,
        label: "settings.general.sounds.errors.title",
        target: Some("settings-sounds-errors"),
        section: Some("settings.general.section.sounds"),
        description: Some("settings.general.sounds.errors.description"),
        keywords: Some("sound audio errors"),
        subtab: None,
        available: None,
    },
];

/// Server-scoped settings catalog entries (`serverSettings`).
pub const SERVER_SETTINGS: &[SettingsCatalogEntry<SettingsServerTab>] = &[
    SettingsCatalogEntry {
        tab: SettingsServerTab::Reporting,
        label: "reporting.title",
        keywords: Some("metrics telemetry tokens usage reporter webhook queue"),
        target: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::General,
        label: "server.access.title",
        description: Some("server.access.rowDescription"),
        target: Some("settings-server-pairing"),
        keywords: Some("remote pair pairing device qr tunnel link computer"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Projects,
        label: "settings.tab.projects",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Workspaces,
        label: "settings.tab.workspaces",
        keywords: Some("workspaces disk usage cleanup delete"),
        target: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Providers,
        label: "settings.providers.title",
        keywords: Some("connect api key credentials"),
        target: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Models,
        label: "settings.models.title",
        keywords: Some("model picker visibility"),
        target: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Extensions,
        label: "settings.tab.extensions",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Extensions,
        subtab: Some(SettingsSubtab::Mcps),
        label: "settings.extensions.tab.mcps",
        keywords: Some("model context protocol tools"),
        target: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Extensions,
        subtab: Some(SettingsSubtab::Plugins),
        label: "settings.extensions.tab.plugins",
        target: None,
        keywords: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Extensions,
        subtab: Some(SettingsSubtab::Skills),
        label: "settings.extensions.tab.skills",
        target: None,
        keywords: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::Extensions,
        subtab: Some(SettingsSubtab::Tools),
        label: "settings.extensions.tab.tools",
        description: Some("agentTools.description"),
        keywords: Some("agent tools browser control computer use terminal rift capabilities diagnostics"),
        target: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::General,
        label: "settings.general.row.shell.title",
        target: Some("settings-shell"),
        description: Some("settings.general.row.shell.description"),
        keywords: Some("bash zsh powershell"),
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsServerTab::General,
        label: "settings.server.preferences.websearch.title",
        target: Some("settings-websearch"),
        description: Some("settings.server.preferences.websearch.description"),
        keywords: Some("web search provider"),
        section: None,
        subtab: None,
        available: None,
    },
];

/// Project-scoped settings catalog entries (`projectSettings`).
pub const PROJECT_SETTINGS: &[SettingsCatalogEntry<SettingsProjectTab>] = &[
    SettingsCatalogEntry {
        tab: SettingsProjectTab::General,
        label: "project.settings.name.title",
        target: Some("settings-project-name"),
        keywords: Some("rename"),
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::General,
        label: "dialog.project.edit.icon",
        target: Some("settings-project-icon"),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::General,
        label: "dialog.project.edit.color",
        target: Some("settings-project-color"),
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Workspaces,
        label: "settings.tab.workspaces",
        keywords: Some("workspaces disk usage cleanup delete"),
        target: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Extensions,
        label: "settings.tab.extensions",
        target: None,
        keywords: None,
        description: None,
        section: None,
        subtab: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Extensions,
        subtab: Some(SettingsSubtab::Mcps),
        label: "settings.extensions.tab.mcps",
        keywords: Some("model context protocol tools"),
        target: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Extensions,
        subtab: Some(SettingsSubtab::Plugins),
        label: "settings.extensions.tab.plugins",
        target: None,
        keywords: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Extensions,
        subtab: Some(SettingsSubtab::Skills),
        label: "settings.extensions.tab.skills",
        target: None,
        keywords: None,
        description: None,
        section: None,
        available: None,
    },
    SettingsCatalogEntry {
        tab: SettingsProjectTab::Extensions,
        subtab: Some(SettingsSubtab::Lsps),
        label: "project.settings.extensions.tab.lsps",
        keywords: Some("language servers"),
        target: None,
        description: None,
        section: None,
        available: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_counts_and_platform_guards_match_source() {
        assert_eq!(CLIENT_SETTINGS.len(), 32);
        assert_eq!(SERVER_SETTINGS.len(), 13);
        assert_eq!(PROJECT_SETTINGS.len(), 9);

        let desktop_targets: Vec<&str> = CLIENT_SETTINGS
            .iter()
            .filter(|entry| entry.available == Some(SettingsSearchAvailability::Desktop))
            .filter_map(|entry| entry.target)
            .collect();
        assert_eq!(
            desktop_targets,
            vec!["settings-quit-options", "settings-pinch-zoom"]
        );

        let browser_targets: Vec<&str> = CLIENT_SETTINGS
            .iter()
            .filter(|entry| entry.available == Some(SettingsSearchAvailability::Browser))
            .filter_map(|entry| entry.target)
            .collect();
        assert_eq!(browser_targets, vec!["settings-install-app"]);

        let mobile_targets: Vec<&str> = CLIENT_SETTINGS
            .iter()
            .filter(|entry| entry.available == Some(SettingsSearchAvailability::Mobile))
            .filter_map(|entry| entry.target)
            .collect();
        assert_eq!(mobile_targets, vec!["settings-mobile-titlebar-bottom"]);

        assert!(SERVER_SETTINGS.iter().any(|entry| {
            entry.tab == SettingsServerTab::Extensions
                && entry.subtab == Some(SettingsSubtab::Tools)
                && entry.description == Some("agentTools.description")
        }));
        assert!(PROJECT_SETTINGS.iter().any(|entry| {
            entry.tab == SettingsProjectTab::Extensions
                && entry.subtab == Some(SettingsSubtab::Lsps)
                && entry.label == "project.settings.extensions.tab.lsps"
        }));
    }
}
