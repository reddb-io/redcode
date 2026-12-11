//! 1:1 port of `packages/gui-extensions/src/creator/i18n/en.ts`.
//! English-only UI string catalog for the `creator` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("studio.tabs", "Creator workspace"),
    ("studio.visual", "Visual components"),
    ("studio.plugins", "Server plugins"),
    ("studio.visual.short", "Visual"),
    ("studio.plugins.short", "Plugins"),
    ("studio.create", "Create"),
    ("create.title", "Create with Creator"),
    (
        "create.description",
        "Describe an extension. Creator prepares and publishes it; you test and confirm installation here.",
    ),
    ("create.kind", "Extension type"),
    (
        "create.visual.description",
        "An isolated interactive panel for desktop and web",
    ),
    (
        "create.server.description",
        "Agent tools and hooks that run on the selected server",
    ),
    ("create.name", "Extension name"),
    ("create.brief", "What should it do?"),
    ("create.scope", "{{server}} · Project: {{directory}}"),
    (
        "create.conversation",
        "Uses this conversation and its selected model ({{model}}), switching the agent to Creator.",
    ),
    ("create.model.missing", "no model selected"),
    (
        "create.model.required",
        "Choose a model in the conversation before starting Creator.",
    ),
    (
        "create.busy",
        "Wait for the current operation to finish before creating an extension.",
    ),
    ("create.pending", "Starting Creator…"),
    ("create.start", "Start creating"),
    (
        "create.started",
        "Request sent to Creator. Follow progress in this conversation; after it publishes, preview or test the revision here before installing or activating it.",
    ),
    ("plugins.sources.refresh", "Refresh published packages"),
    ("install.sources.refresh", "Refresh published artifacts"),
    ("install.test", "Preview and test"),
    ("install.test.pending", "Preparing preview…"),
    (
        "install.test.failed",
        "Could not prepare the preview. Check the published artifact and confirm this server supports component testing.",
    ),
    (
        "install.test.description",
        "Open the published revision in an isolated preview before installing it. Try its controls; loading alone does not prove that its behavior is correct.",
    ),
    (
        "install.test.ready",
        "Preview loaded. Check the interactions, then confirm installation.",
    ),
    ("plugins.install.test", "Install and check compatibility"),
    (
        "plugins.checking",
        "Checking compatibility on {{server}}. Redcode loads a temporary copy, checks tool registration, then unloads it. The probe has a 45-second timeout.",
    ),
    ("presentation.settings", "Plugin appearance"),
    ("presentation.reset", "Restore plugin defaults"),
    ("presentation.back", "Conversation"),
    ("presentation.shortcut", "Conversation shortcut"),
    ("presentation.placement", "Open in"),
    ("presentation.icon", "Icon"),
    ("presentation.color", "Button color"),
    ("presentation.value.text", "Text"),
    ("presentation.value.icon", "Icon"),
    ("presentation.value.both", "Icon and text"),
    ("presentation.value.hidden", "Hidden"),
    ("presentation.value.right", "Right panel"),
    ("presentation.value.center", "Center column"),
    ("presentation.value.workspace", "Full workspace"),
    ("presentation.value.grid-plus", "Grid"),
    ("presentation.value.search", "Search"),
    ("presentation.value.folder", "Folder"),
    ("presentation.value.terminal", "Terminal"),
    ("presentation.value.globe", "Globe"),
    ("presentation.value.neutral", "Default"),
    ("presentation.value.accent", "Accent"),
    ("presentation.value.red", "Red"),
    ("presentation.value.green", "Green"),
    ("presentation.value.amber", "Amber"),
    ("plugins.panel.details", "Details"),
    ("plugins.panel.open", "Open {{title}}"),
    ("plugins.scope.choose", "Available in"),
    ("plugins.scope.project", "This project"),
    ("plugins.scope.server", "All projects on this server"),
    ("plugins.panel.reading", "Reading from {{server}}…"),
    (
        "plugins.panel.unavailable",
        "This plugin is unavailable in the current project.",
    ),
    ("plugins.panel.refresh", "Refresh"),
    ("plugins.open.project", "Open project plugins"),
    ("plugins.try", "Try with agent"),
    ("plugins.try.title", "Try {{name}}"),
    (
        "plugins.try.description",
        "Run a real tool test in this conversation using Build and the selected model. Tool permissions still apply; inspect the calls and results in the conversation.",
    ),
    ("plugins.try.case", "Test case and expected result"),
    ("plugins.title", "Creator plugins"),
    (
        "plugins.description",
        "Install agent tools and hooks created by Creator in this project.",
    ),
    (
        "plugins.scope",
        "Select a project's Agent Extensions settings to install and manage its plugins.",
    ),
    ("plugins.host", "{{server}} · {{directory}}"),
    ("plugins.refresh", "Refresh plugins"),
    ("plugins.install", "Install Creator plugin"),
    ("plugins.delivery.open", "Install plugin"),
    ("plugins.delivery.title", "Published plugins"),
    ("plugins.delivery.loading", "Loading package review…"),
    ("plugins.delivery.enabled", "Plugin enabled"),
    ("plugins.install.disabled", "Install disabled"),
    (
        "plugins.unavailable",
        "Creator plugin installation is unavailable. Update or reconnect this server.",
    ),
    ("plugins.loading", "Loading plugins…"),
    (
        "plugins.empty",
        "No Creator plugins installed in this project.",
    ),
    ("plugins.search", "Search installed plugins"),
    ("plugins.test", "Check compatibility"),
    ("plugins.test.passed", "Compatibility test passed"),
    ("plugins.test.failed", "Compatibility test failed"),
    ("plugins.working", "Working…"),
    ("plugins.activate", "Activate"),
    ("plugins.disable", "Deactivate"),
    ("plugins.remove", "Remove"),
    ("plugins.remove.title", "Remove {{name}}?"),
    (
        "plugins.remove.description",
        "Unload this plugin and delete its installed copy. The original Creator document and published revisions are preserved.",
    ),
    ("plugins.state.disabled", "Disabled"),
    ("plugins.state.pending", "Activation pending"),
    ("plugins.state.active", "Active"),
    ("plugins.state.failed", "Runtime failed"),
    ("plugins.origin", "{{entry}} · revision {{revision}}"),
    ("plugins.tools", "Registered tools: {{tools}}"),
    ("plugins.step.choose", "1 · Choose a published package"),
    ("plugins.step.review", "2 · Review and install"),
    ("plugins.step.test", "3 · Test and activate"),
    ("plugins.source", "Published Creator plugin"),
    (
        "plugins.source.empty",
        "Ask Creator to build a server-plugin delivery with package.json and server.js at the package root, then publish a revision. Skills, MCP servers and UI components use their own installers.",
    ),
    ("plugins.capabilities", "Declared capabilities: {{capabilities}}"),
    ("plugins.none", "None declared"),
    ("plugins.package", "Package files · {{bytes}} bytes"),
    (
        "plugins.dependencies",
        "Dependencies: {{dependencies}}. Bundle runtime dependencies before publishing; installation does not run package scripts or fetch dependencies.",
    ),
    (
        "plugins.trust",
        "Testing and activation execute native plugin code on {{server}} with that server's OS permissions. The test uses a disposable process and fresh Redcode storage; it is not a security sandbox. Declared capabilities do not restrict access.",
    ),
    ("plugins.close", "Done"),
    ("plugins.review", "Review package"),
    ("title", "Creator components"),
    ("open", "Open Creator components"),
    ("refresh", "Refresh components"),
    (
        "command.description",
        "Open, install and manage this project's interactive components",
    ),
    (
        "description",
        "Interactive components installed in this project. Their published revision stays active until you update it.",
    ),
    ("scope", "Project: {{directory}}"),
    (
        "scope.missing",
        "Open a project's Agent Extensions settings to manage its Creator components, or open the Creator panel in a conversation.",
    ),
    (
        "server.unavailable",
        "The selected server is unavailable. Reconnect to manage its components.",
    ),
    ("request.failed", "The component request failed"),
    (
        "request.unavailable",
        "Creator components are unavailable on this server. Check the error below and update or reconnect the server.",
    ),
    ("loading", "Loading components…"),
    ("empty", "No components installed in this project"),
    (
        "empty.description",
        "Ask Creator to build an interactive artifact, then install a published revision here or through its component tool.",
    ),
    ("search", "Search components"),
    ("search.empty", "No components match your search"),
    ("install", "Install component"),
    ("install.source", "Published artifact"),
    (
        "install.source.empty",
        "This conversation has no published artifacts yet",
    ),
    ("install.name", "Component name"),
    (
        "install.description",
        "Install a published artifact as an interactive panel for this project.",
    ),
    ("enabled", "Enabled"),
    ("disabled", "Disabled"),
    ("toggle.label", "Enable {{name}}"),
    ("component", "Component"),
    ("revision", "Revision {{revision}} · version {{version}}"),
    ("version", "v{{version}}"),
    ("update", "Update to latest published revision"),
    (
        "update.none",
        "This component already uses the latest published revision",
    ),
    ("remove", "Remove component"),
    ("remove.title", "Remove {{name}}?"),
    (
        "remove.description",
        "This removes the installed component from this project. Its source artifact and published revisions are preserved.",
    ),
    ("preview.back", "Back to components"),
    ("preview.loading", "Loading component…"),
    ("preview.failed", "The component could not be opened"),
    ("preview.runtime.failed", "Component runtime failed"),
    ("preview.runtime.details", "Technical details"),
    ("preview.refresh", "Reload component"),
    ("preview.frame", "{{name}} component"),
    ("preview.disabled", "Enable this component before opening it"),
    (
        "preview.unselected",
        "Choose an installed component to open it",
    ),
    ("action.pending", "A component change is in progress"),
    (
        "source.missing",
        "The source artifact or its published revision is unavailable",
    ),
];

pub fn dict() -> BTreeMap<&'static str, &'static str> {
    DICT.iter().copied().collect()
}

pub fn lookup(key: &str) -> Option<&'static str> {
    DICT.iter().find_map(|&(k, v)| (k == key).then_some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_unique_non_empty_entries() {
        assert_eq!(DICT.len(), 151);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("title"), Some("Creator components"));
        assert_eq!(lookup("missing.key"), None);
    }
}
