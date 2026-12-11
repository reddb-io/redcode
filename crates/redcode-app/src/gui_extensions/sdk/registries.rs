//! 1:1 port of `packages/gui-extensions/src/sdk/registries.ts`.
//!
//! Defines the contribution item types and typed [`Registry`] tokens extensions contribute to:
//! commands, host menu items, panels, settings pages, server sources, link handlers, titlebar
//! items, host slots, stylesheets, and review contributions.

use super::context::SessionRef;
use super::core::Registry;
use super::{AbortSignal, MountedSession, SessionScreen};
pub use super::{ReviewAnnotationContribution, ReviewLensContribution};
pub use crate::runtime::extension::host_apis::ReviewActionContribution;
pub use crate::ui::icons::catalog::IconName;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};

// ---------------------------------------------------------------------------
// Command
// ---------------------------------------------------------------------------

/// Section of Settings > Shortcuts that lists a [`Command`]. Defaults to [`CommandSection::General`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandSection {
    #[default]
    General,
    Session,
    Navigation,
    Model,
    Terminal,
    Prompt,
}

/// Composer slash-command metadata on a [`Command`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSlash {
    /// The name after the slash, e.g. `"open"` for `/open`.
    pub name: String,
    /// The text after the name is passed to `run`.
    #[serde(default)]
    pub arguments: bool,
    /// Lists this entry right after the slash entry with this name, when one is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// Future returned by [`Command::run`].
pub type CommandRunFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Callback executed when a [`Command`] runs from the palette, keybind, or slash command.
pub type CommandRunFn = Arc<dyn Fn(Option<String>) -> CommandRunFuture + Send + Sync>;

/// A command in the palette, with an optional keybind and slash command.
/// The host publishes it as `${extension}.${id}`.
#[derive(Clone)]
pub struct Command {
    /// Local id. The host publishes `${extension}.${id}`.
    pub id: String,
    /// The palette label.
    pub title: String,
    /// The palette's second line.
    pub description: Option<String>,
    /// The palette category the command is listed under.
    pub group: Option<String>,
    /// Section of Settings > Shortcuts that lists the command. Defaults to `general`.
    pub section: Option<CommandSection>,
    /// The default keybind, e.g. `"mod+shift+t"`.
    pub bind: Option<String>,
    /// Also offers the command as a composer slash command.
    pub slash: Option<CommandSlash>,
    /// Keep out of the command palette; the keybind still works.
    pub hidden: bool,
    /// Also listed under the palette's Suggested category while it is enabled.
    pub suggested: Option<bool>,
    /// Listed when the command palette opens without a query.
    pub featured: bool,
    /// False takes the command out of the palette and turns its keybind off. Defaults to true.
    pub enabled: Option<bool>,
    /// Selector the keyboard focus must be inside for the binding to apply.
    pub scope: Option<String>,
    /// The binding also fires while a text field has focus.
    pub editable: bool,
    /// Runs the command from the palette, keybind, or slash command.
    pub run: CommandRunFn,
}

impl Command {
    /// Returns the published command id `${extension}.${id}`.
    pub fn published_id(&self, extension: &str) -> String {
        format!("{extension}.{}", self.id)
    }

    /// Returns whether the command is enabled (defaults to `true`).
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    /// Returns the effective Shortcuts section (defaults to [`CommandSection::General`]).
    pub fn effective_section(&self) -> CommandSection {
        self.section.unwrap_or_default()
    }

    /// Returns the typed registry token (`Command` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        COMMAND_REGISTRY.clone()
    }
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Command")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("section", &self.section)
            .field("bind", &self.bind)
            .field("hidden", &self.hidden)
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// The registry of palette commands, each with an optional keybind and slash command.
pub static COMMAND_REGISTRY: LazyLock<Registry<Command>> =
    LazyLock::new(|| Registry::define("command"));

// ---------------------------------------------------------------------------
// MenuItem
// ---------------------------------------------------------------------------

pub type MenuRunFn = Arc<dyn Fn() + Send + Sync>;
pub type OnConnectedFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type ServerAddRunFn = Arc<dyn Fn(Option<ServerAddRunOptions>) + Send + Sync>;
pub type ServerRowPredicateFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;
pub type ServerRowRunFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type ProjectMenuRunFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// Optional completion callback passed to [`ServerAddMenuItem::run`].
#[derive(Clone, Default)]
pub struct ServerAddRunOptions {
    /// Receives the registered server key; never called for failed or cancelled connections.
    pub on_connected: Option<OnConnectedFn>,
}

/// An item of the `+` menu before the side panel tabs (`menu: "session.panel"`).
#[derive(Clone)]
pub struct SessionPanelMenuItem {
    pub id: String,
    pub title: String,
    pub order: Option<i32>,
    pub icon: Option<String>,
    pub keybind: Option<String>,
    pub run: MenuRunFn,
}

/// An item of the Add server menu (`menu: "server.add"`).
#[derive(Clone)]
pub struct ServerAddMenuItem {
    pub id: String,
    pub title: String,
    pub order: Option<i32>,
    pub run: ServerAddRunFn,
}

/// An item of the menu of each server row in Settings (`menu: "server.row"`).
#[derive(Clone)]
pub struct ServerRowMenuItem {
    pub id: String,
    pub title: String,
    pub order: Option<i32>,
    pub when: Option<ServerRowPredicateFn>,
    pub enabled: Option<ServerRowPredicateFn>,
    pub run: ServerRowRunFn,
}

/// An item of the menu of each project row, on Home and in the sidemenu (`menu: "project"`).
#[derive(Clone)]
pub struct ProjectMenuItem {
    pub id: String,
    pub title: String,
    pub order: Option<i32>,
    pub run: ProjectMenuRunFn,
}

/// An item of a host menu, discriminated by `menu`.
#[derive(Clone)]
pub enum MenuItem {
    SessionPanel(SessionPanelMenuItem),
    ServerAdd(ServerAddMenuItem),
    ServerRow(ServerRowMenuItem),
    Project(ProjectMenuItem),
}

impl MenuItem {
    pub const fn menu(&self) -> &'static str {
        match self {
            Self::SessionPanel(_) => "session.panel",
            Self::ServerAdd(_) => "server.add",
            Self::ServerRow(_) => "server.row",
            Self::Project(_) => "project",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::SessionPanel(item) => &item.id,
            Self::ServerAdd(item) => &item.id,
            Self::ServerRow(item) => &item.id,
            Self::Project(item) => &item.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::SessionPanel(item) => &item.title,
            Self::ServerAdd(item) => &item.title,
            Self::ServerRow(item) => &item.title,
            Self::Project(item) => &item.title,
        }
    }

    /// Items list in ascending order. Defaults to `0`.
    pub fn order(&self) -> i32 {
        match self {
            Self::SessionPanel(item) => item.order,
            Self::ServerAdd(item) => item.order,
            Self::ServerRow(item) => item.order,
            Self::Project(item) => item.order,
        }
        .unwrap_or(0)
    }

    /// Returns the typed registry token (`MenuItem` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        MENU_ITEM_REGISTRY.clone()
    }
}

/// The registry of host menu items.
pub static MENU_ITEM_REGISTRY: LazyLock<Registry<MenuItem>> =
    LazyLock::new(|| Registry::define("menu-item"));

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/// Reactive state passed to [`PanelTab::label`].
pub struct PanelTabLabelState<'a> {
    pub active: bool,
    pub preview: bool,
    pub session: &'a MountedSession,
}

pub type PanelTabLabelFn = Arc<dyn Fn(&PanelTabLabelState<'_>) -> String + Send + Sync>;

/// Close button appearance on a [`PanelTab`]: `"compact" | "hover" | false`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelTabClosable {
    Compact,
    Hover,
    Disabled,
}

impl Serialize for PanelTabClosable {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Compact => serializer.serialize_str("compact"),
            Self::Hover => serializer.serialize_str("hover"),
            Self::Disabled => serializer.serialize_bool(false),
        }
    }
}

impl<'de> Deserialize<'de> for PanelTabClosable {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ClosableVisitor;

        impl de::Visitor<'_> for ClosableVisitor {
            type Value = PanelTabClosable;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(r#""compact", "hover", or false"#)
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                match v {
                    "compact" => Ok(PanelTabClosable::Compact),
                    "hover" => Ok(PanelTabClosable::Hover),
                    _ => Err(E::invalid_value(de::Unexpected::Str(v), &self)),
                }
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                if !v {
                    Ok(PanelTabClosable::Disabled)
                } else {
                    Err(E::invalid_value(de::Unexpected::Bool(v), &self))
                }
            }
        }

        deserializer.deserialize_any(ClosableVisitor)
    }
}

/// Stable trigger/panel ids on a [`PanelTab`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelTabDom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
}

/// A tab a side [`Panel`] lists in the session's strip.
#[derive(Clone)]
pub struct PanelTab {
    /// Host key is `${extension}:${id}`.
    pub id: String,
    /// Accessible name. Also the trigger content when `label` is absent.
    pub title: String,
    /// Optional custom trigger label renderer.
    pub label: Option<PanelTabLabelFn>,
    /// Listed without being opened, before every other tab, never closed or dragged.
    pub pinned: bool,
    /// The user can drag the tab to reorder it. Defaults to `true`.
    pub draggable: Option<bool>,
    /// Close button presentation (`"compact" | "hover" | false`).
    pub closable: Option<PanelTabClosable>,
    /// A launcher tab that opens others; the next preview replaces it.
    pub transient: bool,
    /// Renders before the tabs in stored order.
    pub first: bool,
    /// Opts into fallback selection. Defaults to `false`.
    pub fallback: bool,
    /// Tabs in one group share one render that stays mounted while any member is listed.
    pub group: Option<String>,
    /// Struck through, e.g. a file that no longer exists.
    pub missing: bool,
    /// Listed and selectable, but not drawn in the strip.
    pub hidden: bool,
    /// Workspace path of the file the tab shows.
    pub file: Option<String>,
    /// The tab panel itself joins the tab order.
    pub tabbable: bool,
    /// Stable ids for the trigger and the tab panel.
    pub dom: Option<PanelTabDom>,
}

impl PanelTab {
    pub fn is_draggable(&self) -> bool {
        self.draggable.unwrap_or(true)
    }

    pub fn host_key(&self, extension: &str) -> String {
        format!("{extension}:{}", self.id)
    }
}

impl fmt::Debug for PanelTab {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PanelTab")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("pinned", &self.pinned)
            .field("group", &self.group)
            .field("file", &self.file)
            .finish()
    }
}

/// Where a [`MobileView`] is offered on narrow screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobileViewKind {
    Tab,
    Menu,
    Drawer,
}

/// A panel's narrow-screen view (`MobileView` in `registries.ts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileView {
    pub title: String,
    pub order: i32,
    pub kind: MobileViewKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// What `Panel::render`, `Panel::close`, and `Panel::focus` receive.
#[derive(Clone, Debug)]
pub struct PanelProps {
    pub tab: PanelTab,
    pub session: MountedSession,
    pub screen: SessionScreen,
}

/// Where a [`Panel`] renders (`"side" | "dock"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelRegion {
    Side,
    Dock,
}

/// Input passed to [`Panel::normalize`].
pub struct PanelNormalizeInput<'a> {
    pub id: &'a str,
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
}

/// Input passed to [`Panel::list`].
pub struct PanelListInput<'a> {
    pub session: &'a MountedSession,
    pub screen: &'a SessionScreen,
    pub open: &'a [String],
}

/// Input passed to [`Panel::focus`].
#[derive(Clone, Debug)]
pub struct PanelFocusInput {
    pub props: PanelProps,
    /// True for the selection the side region mounted with, false for user selection changes.
    pub restored: bool,
}

pub type PanelNormalizeFn = Arc<dyn Fn(&PanelNormalizeInput<'_>) -> String + Send + Sync>;
pub type PanelListFn = Arc<dyn Fn(&PanelListInput<'_>) -> Vec<PanelTab> + Send + Sync>;
pub type PanelRenderFn = Arc<dyn Fn(&PanelProps) -> String + Send + Sync>;
pub type PanelCloseFn = Arc<dyn Fn(&PanelProps) + Send + Sync>;
pub type PanelFocusFn = Arc<dyn Fn(&PanelFocusInput) + Send + Sync>;

/// A panel: the tabs an extension shows in a session's side region, or its dock.
#[derive(Clone)]
pub struct Panel {
    /// The panel's id, unique within the extension. Mobile key is `${extension}:${id}`.
    pub id: String,
    /// Where the panel renders (`side` or `dock`).
    pub region: PanelRegion,
    /// Asks for the wider session minimum while the side region is open.
    pub wide: bool,
    /// Tabs are not restored: stored keys this panel stops listing leave the strip.
    pub transient: bool,
    /// Stored tab keys from earlier ids mapped to this panel's tab ids.
    pub legacy: BTreeMap<String, String>,
    /// Canonical form of one of this panel's stored tab ids.
    pub normalize: Option<PanelNormalizeFn>,
    /// Optional narrow-screen view of this panel.
    pub mobile: Option<MobileView>,
    /// Lists active tabs for the routed session and stored strip ids.
    pub list: PanelListFn,
    /// Renders a tab's content (headless descriptor).
    pub render: PanelRenderFn,
    /// Runs after the host removes the tab from the strip.
    pub close: Option<PanelCloseFn>,
    /// Runs when the tab becomes selected.
    pub focus: Option<PanelFocusFn>,
}

impl Panel {
    /// Returns the typed registry token (`Panel` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        PANEL_REGISTRY.clone()
    }
}

/// The registry of panels: tabs in the session's side region, or the dock.
pub static PANEL_REGISTRY: LazyLock<Registry<Panel>> = LazyLock::new(|| Registry::define("panel"));

// ---------------------------------------------------------------------------
// SettingsPage
// ---------------------------------------------------------------------------

/// A search entry of a [`SettingsPage`], indexed without mounting the page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingEntry {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<String>,
}

/// Host settings page targeted by [`SettingsPage::page`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsHostPage {
    General,
    Servers,
    Extensions,
}

/// Host settings section targeted by [`SettingsPage::section`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsHostSection {
    General,
    Plugins,
}

/// Platform availability filter for [`SettingsPage::available`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsAvailability {
    Desktop,
    Mobile,
}

/// Input passed to [`SettingsPage::render`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsRenderInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

pub type SettingsRenderFn = Arc<dyn Fn(&SettingsRenderInput) -> String + Send + Sync>;

/// A settings page, a section on a host page, or rows in a host section.
#[derive(Clone)]
pub struct SettingsPage {
    pub id: String,
    pub page: Option<SettingsHostPage>,
    pub section: Option<SettingsHostSection>,
    pub title: String,
    pub icon: Option<String>,
    pub available: Option<SettingsAvailability>,
    pub entries: Vec<SettingEntry>,
    pub render: SettingsRenderFn,
}

impl SettingsPage {
    /// Returns the typed registry token (`SettingsPage` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        SETTINGS_PAGE_REGISTRY.clone()
    }
}

/// The registry of settings pages, sections on host pages, and rows in host sections.
pub static SETTINGS_PAGE_REGISTRY: LazyLock<Registry<SettingsPage>> =
    LazyLock::new(|| Registry::define("settings-page"));

// ---------------------------------------------------------------------------
// Server
// ---------------------------------------------------------------------------

/// Where a contributed server stands (`ServerState` in `registries.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerState {
    Stopped,
    Starting,
    Auth,
    Ready,
    Failed,
    Incompatible,
}

/// A server's latest health check (`ServerHealth` in `registries.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerHealth {
    pub healthy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incompatible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checking: Option<bool>,
}

/// Props passed to [`ServerRow::indicator`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerIndicatorProps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<ServerHealth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connecting: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<bool>,
}

pub type ServerRowHealthFn = Arc<dyn Fn() -> Option<ServerHealth> + Send + Sync>;
pub type ServerRowIndicatorFn = Arc<dyn Fn(&ServerIndicatorProps) -> String + Send + Sync>;
pub type ServerVoidFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
pub type ServerRowRemoveFn = Arc<dyn Fn() -> ServerVoidFuture + Send + Sync>;
pub type ServerRowItemsFn = Arc<dyn Fn() -> String + Send + Sync>;

/// What the host passes to an entry's settings row (`ServerRow` in `registries.ts`).
#[derive(Clone)]
pub struct ServerRow {
    /// `${extension}:${id}`.
    pub key: String,
    /// Latest health check; `None` until one finishes.
    pub health: ServerRowHealthFn,
    /// Host status mark renderer.
    pub indicator: ServerRowIndicatorFn,
    /// Runs the entry's `remove`, then closes the server's tabs.
    pub remove: ServerRowRemoveFn,
    /// Renders `"server.row"` menu items for this server.
    pub items: ServerRowItemsFn,
}

/// Endpoint configuration on a ready [`ServerEntry`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntryHttp {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Result returned by [`ServerEntry::reconnect`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerReconnectResult {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Input passed to [`ServerEntry::cover`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCoverInput {
    pub tab: String,
}

pub type ServerReconnectFuture =
    Pin<Box<dyn Future<Output = Result<ServerReconnectResult, String>> + Send>>;
pub type ServerReconnectFn = Arc<dyn Fn(AbortSignal) -> ServerReconnectFuture + Send + Sync>;
pub type ServerConnectFuture = Pin<Box<dyn Future<Output = Result<bool, String>> + Send>>;
pub type ServerConnectFn = Arc<dyn Fn() -> ServerConnectFuture + Send + Sync>;
pub type ServerRemoveFn = Arc<dyn Fn() -> ServerVoidFuture + Send + Sync>;
pub type ServerRowRenderFn = Arc<dyn Fn(&ServerRow) -> String + Send + Sync>;
pub type ServerCoverRenderFn = Arc<dyn Fn(&ServerCoverInput) -> String + Send + Sync>;

/// A server an extension contributes through a [`Server`] source.
#[derive(Clone)]
pub struct ServerEntry {
    /// The entry's id; its key is `${extension}:${id}`.
    pub id: String,
    /// The display name.
    pub name: String,
    /// Short badge after the name, e.g. `"SSH"`.
    pub label: Option<String>,
    /// Where the server stands.
    pub state: ServerState,
    /// False keeps the entry out of the app's server list; defaults to `true`.
    pub listed: Option<bool>,
    /// The endpoint, once the server is `ready`.
    pub http: Option<ServerEntryHttp>,
    /// Resolves the endpoint again after the connection drops, e.g. a tunnel.
    pub reconnect: Option<ServerReconnectFn>,
    /// Called before opening a server that is not ready. Resolves true once it is.
    pub connect: Option<ServerConnectFn>,
    /// Runs before the host forgets the server.
    pub remove: Option<ServerRemoveFn>,
    /// Custom settings connection row renderer.
    pub row: Option<ServerRowRenderFn>,
    /// Covers the routed session or draft while the entry is not ready.
    pub cover: Option<ServerCoverRenderFn>,
}

impl ServerEntry {
    pub fn is_listed(&self) -> bool {
        self.listed.unwrap_or(true)
    }

    pub fn key(&self, extension: &str) -> String {
        format!("{extension}:{}", self.id)
    }
}

/// A source of servers, e.g. SSH hosts or WSL distributions.
#[derive(Clone)]
pub struct Server {
    /// Startup waits until every source is ready.
    pub ready: bool,
    /// Sources list in ascending order. Defaults to `0`.
    pub order: Option<i32>,
    /// Keys are `${extension}:${id}`.
    pub entries: Vec<ServerEntry>,
}

impl Server {
    pub fn effective_order(&self) -> i32 {
        self.order.unwrap_or(0)
    }

    /// Returns the typed registry token (`Server` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        SERVER_REGISTRY.clone()
    }
}

/// The registry of server sources the app lists.
pub static SERVER_REGISTRY: LazyLock<Registry<Server>> =
    LazyLock::new(|| Registry::define("server"));

// ---------------------------------------------------------------------------
// Link & LinkHandler
// ---------------------------------------------------------------------------

/// A local link the app routes to a [`LinkHandler`], e.g. a file path in a message.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    /// The link target: a path, URL, or `file://` link.
    pub href: String,
    /// The extension that produced the linked item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// The path is a known workspace file, not a guess from text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<bool>,
    /// Must not switch the narrow-screen view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
    /// Workspace-relative directory the link was written in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The session the link belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionRef>,
}

pub type LinkMatchFn = Arc<dyn Fn(&Link) -> bool + Send + Sync>;
pub type LinkOpenFn = Arc<dyn Fn(&Link) + Send + Sync>;
pub type LinkExistsFuture = Pin<Box<dyn Future<Output = bool> + Send>>;
pub type LinkExistsFn = Arc<dyn Fn(&Link) -> LinkExistsFuture + Send + Sync>;

/// Opens local links that `matches` accepts. `Links::open` picks the matching handler
/// with the highest priority (on a tie, the first contributed).
#[derive(Clone)]
pub struct LinkHandler {
    /// Handlers with higher values win; on a tie, the first contributed. Defaults to `0`.
    pub priority: Option<i32>,
    /// Whether this handler opens the link (`match` in `registries.ts`).
    pub matches: LinkMatchFn,
    /// Opens a link `matches` accepted.
    pub open: LinkOpenFn,
    /// Whether the link's target exists. Absent means false.
    pub exists: Option<LinkExistsFn>,
}

impl LinkHandler {
    pub fn effective_priority(&self) -> i32 {
        self.priority.unwrap_or(0)
    }

    pub fn is_match(&self, link: &Link) -> bool {
        (self.matches)(link)
    }

    pub fn open_link(&self, link: &Link) {
        (self.open)(link);
    }

    /// Returns the typed registry token (`LinkHandler` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        LINK_HANDLER_REGISTRY.clone()
    }
}

/// Selects the highest-priority matching [`LinkHandler`]; on a tie, the first contributed wins.
pub fn select_link_handler<'a>(
    handlers: &'a [LinkHandler],
    link: &Link,
) -> Option<&'a LinkHandler> {
    let mut best: Option<&'a LinkHandler> = None;
    for handler in handlers {
        if !handler.is_match(link) {
            continue;
        }
        let replace = match best {
            None => true,
            Some(current) => handler.effective_priority() > current.effective_priority(),
        };
        if replace {
            best = Some(handler);
        }
    }
    best
}

/// The registry of handlers that open local links, such as file paths in messages.
pub static LINK_HANDLER_REGISTRY: LazyLock<Registry<LinkHandler>> =
    LazyLock::new(|| Registry::define("link-handler"));

// ---------------------------------------------------------------------------
// TitlebarItem
// ---------------------------------------------------------------------------

/// Where a [`TitlebarItem`] shows (`"titlebar" | "channel"`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitlebarPlacement {
    #[default]
    Titlebar,
    Channel,
}

pub type TitlebarRunFn = Arc<dyn Fn() + Send + Sync>;

/// A titlebar pill, or the dev channel badge as a toggle.
#[derive(Clone)]
pub struct TitlebarItem {
    /// The item's id; the host keeps the pill's element while the id stays.
    pub id: String,
    /// Where the item shows. Defaults to [`TitlebarPlacement::Titlebar`].
    pub placement: Option<TitlebarPlacement>,
    /// The visible label.
    pub label: String,
    /// Accessible name when it differs from the visible label.
    pub title: Option<String>,
    /// The pill's icon. Defaults to a download arrow.
    pub icon: Option<String>,
    /// Shows a spinner and disables the pill.
    pub busy: bool,
    /// Shows the pill pressed.
    pub pressed: bool,
    /// Runs when the user clicks the pill or channel badge.
    pub run: Option<TitlebarRunFn>,
}

impl TitlebarItem {
    pub fn effective_placement(&self) -> TitlebarPlacement {
        self.placement.unwrap_or_default()
    }

    /// Returns the typed registry token (`TitlebarItem` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        TITLEBAR_ITEM_REGISTRY.clone()
    }
}

/// The registry of titlebar pills, and of the toggle the dev channel badge runs.
pub static TITLEBAR_ITEM_REGISTRY: LazyLock<Registry<TitlebarItem>> =
    LazyLock::new(|| Registry::define("titlebar-item"));

// ---------------------------------------------------------------------------
// SlotMap & Slot
// ---------------------------------------------------------------------------

/// Placement for `"session.surface"` slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionSurfacePlacement {
    Center,
    Workspace,
}

/// Layout mode returned by `"session.workspace"` slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionWorkspaceLayout {
    Focus,
    Split,
}

/// Input for `"window.bottom"` slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBottomSlotInput {}

/// Input for `"session.surface"` slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSurfaceSlotInput {
    pub session: MountedSession,
    pub placement: SessionSurfacePlacement,
}

/// Input for `"session.header"` slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionHeaderSlotInput {
    pub screen: SessionScreen,
    pub session: MountedSession,
    pub active: bool,
}

/// Input for `"session.panel.end"` slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPanelEndSlotInput {
    pub screen: SessionScreen,
    pub session: MountedSession,
}

/// Input for `"session.panel.sidebar"` slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPanelSidebarSlotInput {
    pub screen: SessionScreen,
    pub session: MountedSession,
}

/// Input for `"session.workspace"` slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWorkspaceSlotInput {
    pub screen: SessionScreen,
    pub session: MountedSession,
}

/// The places a [`Slot`] renders, with the input each passes to `render` (`SlotMap` in `registries.ts`).
#[derive(Clone, Debug)]
pub struct SlotMap {
    pub window_bottom: WindowBottomSlotInput,
    pub session_surface: SessionSurfaceSlotInput,
    pub session_header: SessionHeaderSlotInput,
    pub session_panel_end: SessionPanelEndSlotInput,
    pub session_panel_sidebar: SessionPanelSidebarSlotInput,
    pub session_workspace: SessionWorkspaceSlotInput,
}

pub type WindowBottomRenderFn = Arc<dyn Fn(&WindowBottomSlotInput) -> String + Send + Sync>;
pub type SessionSurfacePlacementFn =
    Arc<dyn Fn(&MountedSession) -> Option<SessionSurfacePlacement> + Send + Sync>;
pub type SessionSurfaceRenderFn = Arc<dyn Fn(&SessionSurfaceSlotInput) -> String + Send + Sync>;
pub type SessionHeaderRenderFn = Arc<dyn Fn(&SessionHeaderSlotInput) -> String + Send + Sync>;
pub type SessionPanelEndRenderFn = Arc<dyn Fn(&SessionPanelEndSlotInput) -> String + Send + Sync>;
pub type SessionPanelSidebarRenderFn =
    Arc<dyn Fn(&SessionPanelSidebarSlotInput) -> String + Send + Sync>;
pub type SessionWorkspaceRenderFn =
    Arc<dyn Fn(&SessionWorkspaceSlotInput) -> String + Send + Sync>;
pub type SessionWorkspaceLayoutFn =
    Arc<dyn Fn(&SessionWorkspaceSlotInput) -> Option<SessionWorkspaceLayout> + Send + Sync>;

/// Content for one of the host's slots, typed by `at`.
#[derive(Clone)]
pub enum Slot {
    WindowBottom {
        order: Option<i32>,
        render: WindowBottomRenderFn,
    },
    SessionSurface {
        placement: Option<SessionSurfacePlacementFn>,
        order: Option<i32>,
        render: SessionSurfaceRenderFn,
    },
    SessionHeader {
        order: Option<i32>,
        render: SessionHeaderRenderFn,
    },
    SessionPanelEnd {
        order: Option<i32>,
        render: SessionPanelEndRenderFn,
    },
    SessionPanelSidebar {
        order: Option<i32>,
        render: SessionPanelSidebarRenderFn,
    },
    SessionWorkspace {
        order: Option<i32>,
        render: SessionWorkspaceRenderFn,
        layout: SessionWorkspaceLayoutFn,
    },
}

impl Slot {
    pub const fn at(&self) -> &'static str {
        match self {
            Self::WindowBottom { .. } => "window.bottom",
            Self::SessionSurface { .. } => "session.surface",
            Self::SessionHeader { .. } => "session.header",
            Self::SessionPanelEnd { .. } => "session.panel.end",
            Self::SessionPanelSidebar { .. } => "session.panel.sidebar",
            Self::SessionWorkspace { .. } => "session.workspace",
        }
    }

    /// Slot contents render in ascending order. Defaults to `0`.
    pub fn order(&self) -> i32 {
        match self {
            Self::WindowBottom { order, .. }
            | Self::SessionSurface { order, .. }
            | Self::SessionHeader { order, .. }
            | Self::SessionPanelEnd { order, .. }
            | Self::SessionPanelSidebar { order, .. }
            | Self::SessionWorkspace { order, .. } => order.unwrap_or(0),
        }
    }

    /// Returns the typed registry token (`Slot` in `registries.ts`).
    pub fn registry() -> Registry<Self> {
        SLOT_REGISTRY.clone()
    }
}

/// The registry of content for the host's slots (`SlotMap`).
pub static SLOT_REGISTRY: LazyLock<Registry<Slot>> = LazyLock::new(|| Registry::define("slot"));

// ---------------------------------------------------------------------------
// Style & Review Registries
// ---------------------------------------------------------------------------

/// The registry of stylesheet payloads contributed while an extension item is active.
pub static STYLE_REGISTRY: LazyLock<Registry<String>> = LazyLock::new(|| Registry::define("style"));

/// Host registry backing `ctx.review.lens`.
pub static REVIEW_LENS_REGISTRY: LazyLock<Registry<ReviewLensContribution>> =
    LazyLock::new(|| Registry::define("review-lens"));

/// Host registry backing `ctx.review.annotations`.
pub static REVIEW_ANNOTATION_REGISTRY: LazyLock<Registry<ReviewAnnotationContribution>> =
    LazyLock::new(|| Registry::define("review-annotation"));

/// Host registry backing `ctx.review.action`.
pub static REVIEW_ACTION_REGISTRY: LazyLock<Registry<ReviewActionContribution>> =
    LazyLock::new(|| Registry::define("review-action"));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::icons::catalog::is_icon_name;
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn all_twelve_registries_have_exact_ts_ids_and_kind() {
        assert_eq!(COMMAND_REGISTRY.kind, "registry");
        assert_eq!(COMMAND_REGISTRY.id, "command");
        assert_eq!(Command::registry().id, "command");

        assert_eq!(MENU_ITEM_REGISTRY.id, "menu-item");
        assert_eq!(MenuItem::registry().id, "menu-item");

        assert_eq!(PANEL_REGISTRY.id, "panel");
        assert_eq!(Panel::registry().id, "panel");

        assert_eq!(SETTINGS_PAGE_REGISTRY.id, "settings-page");
        assert_eq!(SettingsPage::registry().id, "settings-page");

        assert_eq!(SERVER_REGISTRY.id, "server");
        assert_eq!(Server::registry().id, "server");

        assert_eq!(LINK_HANDLER_REGISTRY.id, "link-handler");
        assert_eq!(LinkHandler::registry().id, "link-handler");

        assert_eq!(TITLEBAR_ITEM_REGISTRY.id, "titlebar-item");
        assert_eq!(TitlebarItem::registry().id, "titlebar-item");

        assert_eq!(SLOT_REGISTRY.id, "slot");
        assert_eq!(Slot::registry().id, "slot");

        assert_eq!(STYLE_REGISTRY.id, "style");
        assert_eq!(REVIEW_LENS_REGISTRY.id, "review-lens");
        assert_eq!(REVIEW_ANNOTATION_REGISTRY.id, "review-annotation");
        assert_eq!(REVIEW_ACTION_REGISTRY.id, "review-action");
    }

    #[test]
    fn reexports_icon_name_from_ui_catalog() {
        let icon: IconName = "folder";
        assert!(is_icon_name(icon));
    }

    #[test]
    fn command_and_menu_item_defaults_and_discriminants_match_ts() {
        let cmd = Command {
            id: "toggle".to_owned(),
            title: "Toggle Terminal".to_owned(),
            description: None,
            group: None,
            section: None,
            bind: Some("mod+shift+t".to_owned()),
            slash: Some(CommandSlash {
                name: "term".to_owned(),
                arguments: true,
                after: Some("open".to_owned()),
            }),
            hidden: false,
            suggested: None,
            featured: false,
            enabled: None,
            scope: None,
            editable: false,
            run: Arc::new(|_: Option<String>| Box::pin(async { Ok(()) }) as CommandRunFuture),
        };
        assert_eq!(cmd.published_id("terminal"), "terminal.toggle");
        assert!(cmd.is_enabled());
        assert_eq!(cmd.effective_section(), CommandSection::General);

        let items = [
            MenuItem::SessionPanel(SessionPanelMenuItem {
                id: "open".to_owned(),
                title: "Open".to_owned(),
                order: None,
                icon: Some("folder".to_owned()),
                keybind: Some("file.open".to_owned()),
                run: Arc::new(|| {}),
            }),
            MenuItem::ServerAdd(ServerAddMenuItem {
                id: "ssh".to_owned(),
                title: "SSH".to_owned(),
                order: Some(10),
                run: Arc::new(|_: Option<ServerAddRunOptions>| {}),
            }),
            MenuItem::ServerRow(ServerRowMenuItem {
                id: "edit".to_owned(),
                title: "Edit".to_owned(),
                order: Some(-1),
                when: None,
                enabled: None,
                run: Arc::new(|_: &str| {}),
            }),
            MenuItem::Project(ProjectMenuItem {
                id: "reveal".to_owned(),
                title: "Reveal".to_owned(),
                order: Some(5),
                run: Arc::new(|_: &str, _: &str| {}),
            }),
        ];
        assert_eq!(
            items.iter().map(MenuItem::menu).collect::<Vec<_>>(),
            vec!["session.panel", "server.add", "server.row", "project"]
        );
        assert_eq!(
            items.iter().map(MenuItem::order).collect::<Vec<_>>(),
            vec![0, 10, -1, 5]
        );
    }

    #[test]
    fn panel_tab_closable_and_server_state_serde_round_trip() {
        assert_eq!(
            serde_json::to_value(PanelTabClosable::Compact).unwrap(),
            json!("compact")
        );
        assert_eq!(
            serde_json::to_value(PanelTabClosable::Hover).unwrap(),
            json!("hover")
        );
        assert_eq!(
            serde_json::to_value(PanelTabClosable::Disabled).unwrap(),
            json!(false)
        );
        assert_eq!(
            serde_json::from_value::<PanelTabClosable>(json!("compact")).unwrap(),
            PanelTabClosable::Compact
        );
        assert_eq!(
            serde_json::from_value::<PanelTabClosable>(json!(false)).unwrap(),
            PanelTabClosable::Disabled
        );
        assert!(serde_json::from_value::<PanelTabClosable>(json!(true)).is_err());

        for state in [
            ServerState::Stopped,
            ServerState::Starting,
            ServerState::Auth,
            ServerState::Ready,
            ServerState::Failed,
            ServerState::Incompatible,
        ] {
            let encoded = serde_json::to_value(state).unwrap();
            assert_eq!(serde_json::from_value::<ServerState>(encoded).unwrap(), state);
        }
    }

    #[test]
    fn select_link_handler_prefers_highest_priority_and_first_on_tie() {
        let opened = Arc::new(Mutex::new(Vec::<&'static str>::new()));

        let make = |priority: Option<i32>, tag: &'static str, suffix: &'static str| {
            let log = Arc::clone(&opened);
            LinkHandler {
                priority,
                matches: Arc::new(move |link: &Link| link.href.ends_with(suffix)),
                open: Arc::new(move |_: &Link| log.lock().unwrap().push(tag)),
                exists: None,
            }
        };

        let handlers = vec![
            make(None, "first-zero", ".md"),
            make(Some(0), "second-zero", ".md"),
            make(Some(5), "high-first", ".md"),
            make(Some(5), "high-second", ".md"),
            make(Some(10), "ts-only", ".ts"),
        ];

        let md_link = Link {
            href: "README.md".to_owned(),
            ..Default::default()
        };
        let winner = select_link_handler(&handlers, &md_link).expect("should match .md");
        winner.open_link(&md_link);

        let tie_handlers = vec![
            make(None, "first-default", ".md"),
            make(Some(0), "second-default", ".md"),
        ];
        select_link_handler(&tie_handlers, &md_link)
            .expect("should match on tie")
            .open_link(&md_link);

        let rs_link = Link {
            href: "lib.rs".to_owned(),
            ..Default::default()
        };
        assert!(select_link_handler(&handlers, &rs_link).is_none());

        assert_eq!(
            opened.lock().unwrap().as_slice(),
            &["high-first", "first-default"]
        );
    }

    #[test]
    fn slot_variants_report_exact_slot_names_and_default_orders() {
        let slots = [
            Slot::WindowBottom {
                order: None,
                render: Arc::new(|_: &WindowBottomSlotInput| "bottom".to_owned()),
            },
            Slot::SessionSurface {
                placement: Some(Arc::new(|_: &MountedSession| {
                    Some(SessionSurfacePlacement::Center)
                })),
                order: Some(1),
                render: Arc::new(|_: &SessionSurfaceSlotInput| "surface".to_owned()),
            },
            Slot::SessionHeader {
                order: Some(2),
                render: Arc::new(|_: &SessionHeaderSlotInput| "header".to_owned()),
            },
            Slot::SessionPanelEnd {
                order: Some(3),
                render: Arc::new(|_: &SessionPanelEndSlotInput| "panel-end".to_owned()),
            },
            Slot::SessionPanelSidebar {
                order: Some(4),
                render: Arc::new(|_: &SessionPanelSidebarSlotInput| "panel-sidebar".to_owned()),
            },
            Slot::SessionWorkspace {
                order: Some(5),
                render: Arc::new(|_: &SessionWorkspaceSlotInput| "workspace".to_owned()),
                layout: Arc::new(|_: &SessionWorkspaceSlotInput| {
                    Some(SessionWorkspaceLayout::Split)
                }),
            },
        ];

        assert_eq!(
            slots.iter().map(Slot::at).collect::<Vec<_>>(),
            vec![
                "window.bottom",
                "session.surface",
                "session.header",
                "session.panel.end",
                "session.panel.sidebar",
                "session.workspace",
            ]
        );
        assert_eq!(
            slots.iter().map(Slot::order).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5]
        );
    }
}
