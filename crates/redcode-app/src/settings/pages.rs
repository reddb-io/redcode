//! 1:1 port of `packages/app/src/settings/pages.ts`.

use crate::settings::surface::SettingsRootTab;
use std::collections::BTreeMap;

/// Maps each root settings tab to its Design System icon name (`pageIcons`).
pub const PAGE_ICONS: [(SettingsRootTab, &str); 16] = [
    (SettingsRootTab::General, "sliders"),
    (SettingsRootTab::Appearance, "appearance"),
    (SettingsRootTab::Voice, "microphone"),
    (SettingsRootTab::Notifications, "notifications"),
    (SettingsRootTab::Shortcuts, "keyboard"),
    (SettingsRootTab::Projects, "folder"),
    (SettingsRootTab::Workspaces, "outline-worktree"),
    (SettingsRootTab::Providers, "providers"),
    (SettingsRootTab::Models, "models"),
    (SettingsRootTab::Reporting, "server"),
    (SettingsRootTab::AgentTools, "extensions"),
    (SettingsRootTab::Extensions, "extensions"),
    (SettingsRootTab::Servers, "server"),
    (SettingsRootTab::Experimental, "flask"),
    (SettingsRootTab::GuiExtensions, "extensions"),
    (SettingsRootTab::About, "info"),
];

/// Maps each root settings tab to its English i18n label key (`pageLabels`).
pub const PAGE_LABELS: [(SettingsRootTab, &str); 16] = [
    (SettingsRootTab::General, "settings.tab.preferences"),
    (SettingsRootTab::Appearance, "settings.general.section.appearance"),
    (SettingsRootTab::Voice, "settings.tab.voice"),
    (SettingsRootTab::Notifications, "settings.tab.notifications"),
    (SettingsRootTab::Shortcuts, "settings.shortcuts.title"),
    (SettingsRootTab::Projects, "settings.tab.projects"),
    (SettingsRootTab::Workspaces, "settings.tab.workspaces"),
    (SettingsRootTab::Providers, "settings.providers.title"),
    (SettingsRootTab::Models, "settings.models.title"),
    (SettingsRootTab::Reporting, "reporting.title"),
    (SettingsRootTab::AgentTools, "agentTools.title"),
    (SettingsRootTab::Extensions, "settings.tab.extensions"),
    (SettingsRootTab::Servers, "settings.section.server"),
    (SettingsRootTab::Experimental, "settings.tab.experimental"),
    (SettingsRootTab::GuiExtensions, "settings.guiExtensions.title"),
    (SettingsRootTab::About, "settings.tab.about"),
];

/// Exhaustive lookup of the icon name for a [`SettingsRootTab`].
pub const fn page_icon(tab: SettingsRootTab) -> &'static str {
    match tab {
        SettingsRootTab::General => "sliders",
        SettingsRootTab::Appearance => "appearance",
        SettingsRootTab::Voice => "microphone",
        SettingsRootTab::Notifications => "notifications",
        SettingsRootTab::Shortcuts => "keyboard",
        SettingsRootTab::Projects => "folder",
        SettingsRootTab::Workspaces => "outline-worktree",
        SettingsRootTab::Providers => "providers",
        SettingsRootTab::Models => "models",
        SettingsRootTab::Reporting => "server",
        SettingsRootTab::AgentTools => "extensions",
        SettingsRootTab::Extensions => "extensions",
        SettingsRootTab::Servers => "server",
        SettingsRootTab::Experimental => "flask",
        SettingsRootTab::GuiExtensions => "extensions",
        SettingsRootTab::About => "info",
    }
}

/// Exhaustive lookup of the translation key for a [`SettingsRootTab`].
pub const fn page_label(tab: SettingsRootTab) -> &'static str {
    match tab {
        SettingsRootTab::General => "settings.tab.preferences",
        SettingsRootTab::Appearance => "settings.general.section.appearance",
        SettingsRootTab::Voice => "settings.tab.voice",
        SettingsRootTab::Notifications => "settings.tab.notifications",
        SettingsRootTab::Shortcuts => "settings.shortcuts.title",
        SettingsRootTab::Projects => "settings.tab.projects",
        SettingsRootTab::Workspaces => "settings.tab.workspaces",
        SettingsRootTab::Providers => "settings.providers.title",
        SettingsRootTab::Models => "settings.models.title",
        SettingsRootTab::Reporting => "reporting.title",
        SettingsRootTab::AgentTools => "agentTools.title",
        SettingsRootTab::Extensions => "settings.tab.extensions",
        SettingsRootTab::Servers => "settings.section.server",
        SettingsRootTab::Experimental => "settings.tab.experimental",
        SettingsRootTab::GuiExtensions => "settings.guiExtensions.title",
        SettingsRootTab::About => "settings.tab.about",
    }
}

/// Returns `pageIcons` keyed by the kebab-case tab identifier.
pub fn page_icons() -> BTreeMap<&'static str, &'static str> {
    PAGE_ICONS
        .iter()
        .map(|&(tab, icon)| (tab.as_str(), icon))
        .collect()
}

/// Returns `pageLabels` keyed by the kebab-case tab identifier.
pub fn page_labels() -> BTreeMap<&'static str, &'static str> {
    PAGE_LABELS
        .iter()
        .map(|&(tab, label)| (tab.as_str(), label))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn icons_and_labels_cover_every_root_tab_consistently() {
        assert_eq!(PAGE_ICONS.len(), 16);
        assert_eq!(PAGE_LABELS.len(), 16);

        let mut seen = HashSet::new();
        for &(tab, icon) in &PAGE_ICONS {
            assert!(seen.insert(tab), "duplicate tab {tab:?} in PAGE_ICONS");
            assert_eq!(page_icon(tab), icon);
        }

        let mut seen_labels = HashSet::new();
        for &(tab, label) in &PAGE_LABELS {
            assert!(seen_labels.insert(tab), "duplicate tab {tab:?} in PAGE_LABELS");
            assert_eq!(page_label(tab), label);
        }

        assert_eq!(seen, seen_labels);
        assert_eq!(page_icon(SettingsRootTab::Workspaces), "outline-worktree");
        assert_eq!(page_icon(SettingsRootTab::AgentTools), "extensions");
        assert_eq!(page_icon(SettingsRootTab::GuiExtensions), "extensions");
        assert_eq!(page_label(SettingsRootTab::General), "settings.tab.preferences");
        assert_eq!(page_label(SettingsRootTab::Reporting), "reporting.title");
        assert_eq!(page_label(SettingsRootTab::AgentTools), "agentTools.title");
        assert_eq!(
            page_label(SettingsRootTab::GuiExtensions),
            "settings.guiExtensions.title"
        );

        let icons_map = page_icons();
        let labels_map = page_labels();
        assert_eq!(icons_map.get("agent-tools"), Some(&"extensions"));
        assert_eq!(labels_map.get("gui-extensions"), Some(&"settings.guiExtensions.title"));
    }
}
