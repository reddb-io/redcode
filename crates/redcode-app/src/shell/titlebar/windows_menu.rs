//! 1:1 port of `packages/app/src/shell/titlebar/windows-menu.tsx`
//! (with desktop menu model definitions from `packages/app/src/shell/commands/desktop-menu.ts`).

use crate::runtime::i18n::desktop_native::{DESKTOP_NATIVE_ENGLISH, DesktopNativeKey};
use crate::shell::commands::command::{
    CommandController, Keybind, KeyboardEvent, match_keybind, parse_keybind,
};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopMenuPlatform {
    Macos,
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DesktopMenuAction {
    #[serde(rename = "app.installCli")]
    AppInstallCli,
    #[serde(rename = "app.relaunch")]
    AppRelaunch,
    #[serde(rename = "edit.undo")]
    EditUndo,
    #[serde(rename = "edit.redo")]
    EditRedo,
    #[serde(rename = "edit.cut")]
    EditCut,
    #[serde(rename = "edit.copy")]
    EditCopy,
    #[serde(rename = "edit.paste")]
    EditPaste,
    #[serde(rename = "edit.delete")]
    EditDelete,
    #[serde(rename = "edit.selectAll")]
    EditSelectAll,
    #[serde(rename = "view.reload")]
    ViewReload,
    #[serde(rename = "view.toggleDevTools")]
    ViewToggleDevTools,
    #[serde(rename = "view.resetZoom")]
    ViewResetZoom,
    #[serde(rename = "view.zoomIn")]
    ViewZoomIn,
    #[serde(rename = "view.zoomOut")]
    ViewZoomOut,
    #[serde(rename = "view.toggleFullscreen")]
    ViewToggleFullscreen,
    #[serde(rename = "window.new")]
    WindowNew,
    #[serde(rename = "window.close")]
    WindowClose,
    #[serde(rename = "window.minimize")]
    WindowMinimize,
    #[serde(rename = "window.toggleMaximize")]
    WindowToggleMaximize,
}

impl DesktopMenuAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AppInstallCli => "app.installCli",
            Self::AppRelaunch => "app.relaunch",
            Self::EditUndo => "edit.undo",
            Self::EditRedo => "edit.redo",
            Self::EditCut => "edit.cut",
            Self::EditCopy => "edit.copy",
            Self::EditPaste => "edit.paste",
            Self::EditDelete => "edit.delete",
            Self::EditSelectAll => "edit.selectAll",
            Self::ViewReload => "view.reload",
            Self::ViewToggleDevTools => "view.toggleDevTools",
            Self::ViewResetZoom => "view.resetZoom",
            Self::ViewZoomIn => "view.zoomIn",
            Self::ViewZoomOut => "view.zoomOut",
            Self::ViewToggleFullscreen => "view.toggleFullscreen",
            Self::WindowNew => "window.new",
            Self::WindowClose => "window.close",
            Self::WindowMinimize => "window.minimize",
            Self::WindowToggleMaximize => "window.toggleMaximize",
        }
    }

    pub fn is_edit(self) -> bool {
        self.as_str().starts_with("edit.")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DesktopMenuRole {
    #[serde(rename = "about")]
    About,
    #[serde(rename = "close")]
    Close,
    #[serde(rename = "copy")]
    Copy,
    #[serde(rename = "cut")]
    Cut,
    #[serde(rename = "hide")]
    Hide,
    #[serde(rename = "hideOthers")]
    HideOthers,
    #[serde(rename = "paste")]
    Paste,
    #[serde(rename = "quit")]
    Quit,
    #[serde(rename = "redo")]
    Redo,
    #[serde(rename = "reload")]
    Reload,
    #[serde(rename = "resetZoom")]
    ResetZoom,
    #[serde(rename = "selectAll")]
    SelectAll,
    #[serde(rename = "toggleDevTools")]
    ToggleDevTools,
    #[serde(rename = "togglefullscreen")]
    ToggleFullscreen,
    #[serde(rename = "undo")]
    Undo,
    #[serde(rename = "unhide")]
    Unhide,
    #[serde(rename = "windowMenu")]
    WindowMenu,
    #[serde(rename = "zoomIn")]
    ZoomIn,
    #[serde(rename = "zoomOut")]
    ZoomOut,
}

impl DesktopMenuRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::About => "about",
            Self::Close => "close",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Hide => "hide",
            Self::HideOthers => "hideOthers",
            Self::Paste => "paste",
            Self::Quit => "quit",
            Self::Redo => "redo",
            Self::Reload => "reload",
            Self::ResetZoom => "resetZoom",
            Self::SelectAll => "selectAll",
            Self::ToggleDevTools => "toggleDevTools",
            Self::ToggleFullscreen => "togglefullscreen",
            Self::Undo => "undo",
            Self::Unhide => "unhide",
            Self::WindowMenu => "windowMenu",
            Self::ZoomIn => "zoomIn",
            Self::ZoomOut => "zoomOut",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopMenuAccelerator {
    pub macos: Option<&'static str>,
    pub windows: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopMenuItem {
    pub label_key: Option<DesktopNativeKey>,
    pub command: Option<&'static str>,
    pub action: Option<DesktopMenuAction>,
    pub role: Option<DesktopMenuRole>,
    pub href: Option<&'static str>,
    pub accelerator: Option<DesktopMenuAccelerator>,
    pub platforms: Option<&'static [DesktopMenuPlatform]>,
}

impl DesktopMenuItem {
    const fn empty() -> Self {
        Self {
            label_key: None,
            command: None,
            action: None,
            role: None,
            href: None,
            accelerator: None,
            platforms: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopMenuEntry {
    Item(DesktopMenuItem),
    Separator {
        platforms: Option<&'static [DesktopMenuPlatform]>,
    },
}

impl DesktopMenuEntry {
    pub const fn platforms(&self) -> Option<&'static [DesktopMenuPlatform]> {
        match self {
            Self::Item(item) => item.platforms,
            Self::Separator { platforms } => *platforms,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopMenu {
    pub id: &'static str,
    pub label_key: DesktopNativeKey,
    pub role: Option<DesktopMenuRole>,
    pub items: &'static [DesktopMenuEntry],
    pub platforms: Option<&'static [DesktopMenuPlatform]>,
}

const MACOS_ONLY: &[DesktopMenuPlatform] = &[DesktopMenuPlatform::Macos];
const WINDOWS_ONLY: &[DesktopMenuPlatform] = &[DesktopMenuPlatform::Windows];
const SEPARATOR: DesktopMenuEntry = DesktopMenuEntry::Separator { platforms: None };

pub const DESKTOP_MENU: &[DesktopMenu] = &[
    DesktopMenu {
        id: "app",
        label_key: "desktop.menu.app",
        role: None,
        platforms: Some(MACOS_ONLY),
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                role: Some(DesktopMenuRole::About),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.installCli"),
                action: Some(DesktopMenuAction::AppInstallCli),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.settings"),
                command: Some("settings.open"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+,"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.reloadWebview"),
                action: Some(DesktopMenuAction::ViewReload),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.restart"),
                action: Some(DesktopMenuAction::AppRelaunch),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.exportLogs"),
                command: Some("logs.export"),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                role: Some(DesktopMenuRole::Hide),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                role: Some(DesktopMenuRole::HideOthers),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                role: Some(DesktopMenuRole::Unhide),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                role: Some(DesktopMenuRole::Quit),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "file",
        label_key: "desktop.menu.file",
        role: None,
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.newSession"),
                command: Some("session.new"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Shift+Cmd+S"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.openProject"),
                command: Some("project.open"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+O"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.settings"),
                command: Some("settings.open"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+,"),
                }),
                platforms: Some(WINDOWS_ONLY),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.newWindow"),
                action: Some(DesktopMenuAction::WindowNew),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+Shift+N"),
                    windows: Some("Ctrl+Shift+N"),
                }),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.closeWindow"),
                action: Some(DesktopMenuAction::WindowClose),
                role: Some(DesktopMenuRole::Close),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "edit",
        label_key: "desktop.menu.edit",
        role: None,
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.undo"),
                action: Some(DesktopMenuAction::EditUndo),
                role: Some(DesktopMenuRole::Undo),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+Z"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.redo"),
                action: Some(DesktopMenuAction::EditRedo),
                role: Some(DesktopMenuRole::Redo),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+Y"),
                }),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.cut"),
                action: Some(DesktopMenuAction::EditCut),
                role: Some(DesktopMenuRole::Cut),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+X"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.copy"),
                action: Some(DesktopMenuAction::EditCopy),
                role: Some(DesktopMenuRole::Copy),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+C"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.paste"),
                action: Some(DesktopMenuAction::EditPaste),
                role: Some(DesktopMenuRole::Paste),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+V"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.delete"),
                action: Some(DesktopMenuAction::EditDelete),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.selectAll"),
                action: Some(DesktopMenuAction::EditSelectAll),
                role: Some(DesktopMenuRole::SelectAll),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+A"),
                }),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "view",
        label_key: "desktop.menu.view",
        role: None,
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.toggleSidebar"),
                command: Some("sidebar.toggle"),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.toggleTerminal"),
                command: Some("terminal.toggle"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Ctrl+`"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.toggleFileTree"),
                command: Some("fileTree.toggle"),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.reload"),
                action: Some(DesktopMenuAction::ViewReload),
                role: Some(DesktopMenuRole::Reload),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.toggleDeveloperTools"),
                action: Some(DesktopMenuAction::ViewToggleDevTools),
                role: Some(DesktopMenuRole::ToggleDevTools),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.actualSize"),
                action: Some(DesktopMenuAction::ViewResetZoom),
                role: Some(DesktopMenuRole::ResetZoom),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+0"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.zoomIn"),
                action: Some(DesktopMenuAction::ViewZoomIn),
                role: Some(DesktopMenuRole::ZoomIn),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl++"),
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.zoomOut"),
                action: Some(DesktopMenuAction::ViewZoomOut),
                role: Some(DesktopMenuRole::ZoomOut),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: None,
                    windows: Some("Ctrl+-"),
                }),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.toggleFullScreen"),
                action: Some(DesktopMenuAction::ViewToggleFullscreen),
                role: Some(DesktopMenuRole::ToggleFullscreen),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "go",
        label_key: "desktop.menu.go",
        role: None,
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.back"),
                command: Some("common.goBack"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+["),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.forward"),
                command: Some("common.goForward"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+]"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.previousSession"),
                command: Some("session.previous"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Option+Up"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.nextSession"),
                command: Some("session.next"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Option+Down"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.previousProject"),
                command: Some("project.previous"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+Option+Up"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.nextProject"),
                command: Some("project.next"),
                accelerator: Some(DesktopMenuAccelerator {
                    macos: Some("Cmd+Option+Down"),
                    windows: None,
                }),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "window",
        label_key: "desktop.menu.window",
        role: Some(DesktopMenuRole::WindowMenu),
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.minimize"),
                action: Some(DesktopMenuAction::WindowMinimize),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.maximize"),
                action: Some(DesktopMenuAction::WindowToggleMaximize),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.closeWindow"),
                action: Some(DesktopMenuAction::WindowClose),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
    DesktopMenu {
        id: "help",
        label_key: "desktop.menu.help",
        role: None,
        platforms: None,
        items: &[
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.documentation"),
                href: Some("https://opencode.ai/docs"),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.supportForum"),
                href: Some("https://discord.com/invite/opencode"),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.exportLogs"),
                command: Some("logs.export"),
                ..DesktopMenuItem::empty()
            }),
            SEPARATOR,
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.shareFeedback"),
                href: Some(
                    "https://github.com/anomalyco/opencode/issues/new?template=feature_request.yml",
                ),
                ..DesktopMenuItem::empty()
            }),
            DesktopMenuEntry::Item(DesktopMenuItem {
                label_key: Some("desktop.menu.reportBug"),
                href: Some(
                    "https://github.com/anomalyco/opencode/issues/new?template=bug_report.yml",
                ),
                ..DesktopMenuItem::empty()
            }),
        ],
    },
];

pub fn desktop_menu_visible(
    platforms: Option<&[DesktopMenuPlatform]>,
    platform: DesktopMenuPlatform,
) -> bool {
    platforms.is_none_or(|list| list.contains(&platform))
}

/// What a GUI extension's menubar item names in `after`: a built-in item's command, action, or role.
pub fn desktop_menu_key(entry: &DesktopMenuEntry) -> Option<&'static str> {
    match entry {
        DesktopMenuEntry::Separator { .. } => None,
        DesktopMenuEntry::Item(item) => item
            .command
            .or_else(|| item.action.map(DesktopMenuAction::as_str))
            .or_else(|| item.role.map(DesktopMenuRole::as_str)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionMenubarItem {
    pub id: String,
    pub menu: String,
    pub label: String,
    pub enabled: bool,
    pub after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuWithExtensionEntry {
    BuiltIn(DesktopMenuEntry),
    Extension(ExtensionMenubarItem),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedMenuEntry {
    pub key: Option<String>,
    pub entry: MenuWithExtensionEntry,
}

/// Places extension items after the entry their `after` names, or at the end of the menu.
pub fn desktop_menu_with_extensions(
    base: &[(Option<&str>, DesktopMenuEntry)],
    extra: &[ExtensionMenubarItem],
) -> Vec<KeyedMenuEntry> {
    let mut list: Vec<KeyedMenuEntry> = base
        .iter()
        .map(|(key, entry)| KeyedMenuEntry {
            key: key.map(str::to_owned),
            entry: MenuWithExtensionEntry::BuiltIn(*entry),
        })
        .collect();

    for item in extra {
        let next = KeyedMenuEntry {
            key: Some(item.id.clone()),
            entry: MenuWithExtensionEntry::Extension(item.clone()),
        };
        let index = item.after.as_deref().and_then(|after| {
            list.iter()
                .position(|entry| entry.key.as_deref() == Some(after))
        });
        match index {
            Some(i) => list.insert(i + 1, next),
            None => list.push(next),
        }
    }

    list
}

struct AcceleratorBinding {
    action: DesktopMenuAction,
    keybind: Vec<Keybind>,
}

static ACCELERATORS: LazyLock<Vec<AcceleratorBinding>> = LazyLock::new(|| {
    DESKTOP_MENU
        .iter()
        .flat_map(|menu| menu.items.iter())
        .filter_map(|entry| match entry {
            DesktopMenuEntry::Separator { .. } => None,
            DesktopMenuEntry::Item(item) => {
                let action = item.action?;
                let windows = item.accelerator.and_then(|accel| accel.windows)?;
                // Let the focused editor handle editing shortcuts without restoring stale menu focus.
                if action.is_edit() {
                    return None;
                }
                Some(AcceleratorBinding {
                    action,
                    keybind: parse_keybind(windows),
                })
            }
        })
        .collect()
});

pub fn windows_menu_accelerator(event: &KeyboardEvent) -> Option<DesktopMenuAction> {
    ACCELERATORS
        .iter()
        .find(|entry| match_keybind(&entry.keybind, event))
        .map(|entry| entry.action)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowsAppMenuAction {
    RunCommand(String),
    RunAction {
        action: DesktopMenuAction,
        restore_focus: bool,
    },
    OpenExternal(String),
    RunExtension(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowsMenuModelItem {
    BuiltIn {
        label: String,
        keybind: Option<String>,
        disabled: bool,
        entry: DesktopMenuItem,
    },
    Extension {
        id: String,
        label: String,
        disabled: bool,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsMenuSection {
    pub id: &'static str,
    pub label: String,
    pub items: Vec<WindowsMenuModelItem>,
}

fn default_english_label(key: &str) -> String {
    DESKTOP_NATIVE_ENGLISH
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| (*v).to_owned())
        .unwrap_or_default()
}

/// Headless controller for the Windows desktop application menu (`WindowsAppMenu`).
#[derive(Clone, Debug, Default)]
pub struct WindowsAppMenu {
    has_last_focused: bool,
}

impl WindowsAppMenu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remember_focus(&mut self, has_focused_element: bool) {
        self.has_last_focused = has_focused_element;
    }

    pub fn command_disabled(command: &CommandController, id: &str) -> bool {
        let options = command.options();
        match options.iter().find(|option| option.id == id) {
            None => true,
            Some(option) => option.disabled.unwrap_or(false),
        }
    }

    pub fn resolve_entry(
        &self,
        command: &CommandController,
        entry: &DesktopMenuEntry,
    ) -> Option<WindowsAppMenuAction> {
        let DesktopMenuEntry::Item(item) = entry else {
            return None;
        };

        if let Some(cmd_id) = item.command {
            if Self::command_disabled(command, cmd_id) {
                return None;
            }
            return Some(WindowsAppMenuAction::RunCommand(cmd_id.to_owned()));
        }

        if let Some(action) = item.action {
            return Some(WindowsAppMenuAction::RunAction {
                action,
                restore_focus: action.is_edit() && self.has_last_focused,
            });
        }

        item.href
            .map(|href| WindowsAppMenuAction::OpenExternal(href.to_owned()))
    }

    pub fn handle_key_down(&self, event: &mut KeyboardEvent) -> Option<WindowsAppMenuAction> {
        if event.default_prevented {
            return None;
        }
        let action = windows_menu_accelerator(event)?;
        event.default_prevented = true;
        Some(WindowsAppMenuAction::RunAction {
            action,
            restore_focus: action.is_edit() && self.has_last_focused,
        })
    }

    pub fn menus(
        &self,
        command: &CommandController,
        extension_items: &[ExtensionMenubarItem],
    ) -> Vec<WindowsMenuSection> {
        DESKTOP_MENU
            .iter()
            .filter(|menu| desktop_menu_visible(menu.platforms, DesktopMenuPlatform::Windows))
            .map(|menu| {
                let base: Vec<(Option<&str>, DesktopMenuEntry)> = menu
                    .items
                    .iter()
                    .filter(|entry| {
                        desktop_menu_visible(entry.platforms(), DesktopMenuPlatform::Windows)
                    })
                    .map(|entry| (desktop_menu_key(entry), *entry))
                    .collect();
                let extra: Vec<ExtensionMenubarItem> = extension_items
                    .iter()
                    .filter(|item| item.menu == menu.id)
                    .cloned()
                    .collect();

                let items = desktop_menu_with_extensions(&base, &extra)
                    .into_iter()
                    .map(|keyed| match keyed.entry {
                        MenuWithExtensionEntry::Extension(ext) => WindowsMenuModelItem::Extension {
                            id: ext.id,
                            label: ext.label,
                            disabled: !ext.enabled,
                        },
                        MenuWithExtensionEntry::BuiltIn(DesktopMenuEntry::Separator { .. }) => {
                            WindowsMenuModelItem::Separator
                        }
                        MenuWithExtensionEntry::BuiltIn(DesktopMenuEntry::Item(item)) => {
                            let label = item
                                .label_key
                                .map(default_english_label)
                                .unwrap_or_default();
                            let keybind = match item.command {
                                Some(cmd_id) => {
                                    let formatted = command.keybind(cmd_id);
                                    if formatted.is_empty() {
                                        None
                                    } else {
                                        Some(formatted)
                                    }
                                }
                                None => item
                                    .accelerator
                                    .and_then(|a| a.windows)
                                    .map(str::to_owned),
                            };
                            let disabled = item
                                .command
                                .is_some_and(|cmd_id| Self::command_disabled(command, cmd_id));
                            WindowsMenuModelItem::BuiltIn {
                                label,
                                keybind,
                                disabled,
                                entry: item,
                            }
                        }
                    })
                    .collect();

                WindowsMenuSection {
                    id: menu.id,
                    label: default_english_label(menu.label_key),
                    items,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_the_new_window_accelerator_only_with_its_modifiers() {
        assert_eq!(
            windows_menu_accelerator(&KeyboardEvent {
                key: "N".to_owned(),
                ctrl_key: true,
                shift_key: true,
                ..KeyboardEvent::default()
            }),
            Some(DesktopMenuAction::WindowNew)
        );
        assert_eq!(
            windows_menu_accelerator(&KeyboardEvent::new("N")),
            None
        );
    }

    #[test]
    fn leaves_ctrl_edit_keys_to_the_focused_editor() {
        for key in ["v", "c", "x", "a", "A", "z", "y"] {
            assert_eq!(
                windows_menu_accelerator(&KeyboardEvent {
                    key: key.to_owned(),
                    ctrl_key: true,
                    ..KeyboardEvent::default()
                }),
                None,
                "key={key}"
            );
        }
    }
}
