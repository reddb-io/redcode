//! 1:1 port of `packages/app/src/shell/commands/desktop-menu.ts`.

use crate::runtime::i18n::desktop_native::DesktopNativeKey;
use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopMenuSeparator {
    pub platforms: Option<&'static [DesktopMenuPlatform]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopMenuEntry {
    Item(DesktopMenuItem),
    Separator(DesktopMenuSeparator),
}

impl DesktopMenuEntry {
    pub const fn platforms(&self) -> Option<&'static [DesktopMenuPlatform]> {
        match self {
            Self::Item(item) => item.platforms,
            Self::Separator(sep) => sep.platforms,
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
const SEPARATOR: DesktopMenuEntry =
    DesktopMenuEntry::Separator(DesktopMenuSeparator { platforms: None });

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
        DesktopMenuEntry::Separator(_) => None,
        DesktopMenuEntry::Item(item) => item
            .command
            .or_else(|| item.action.map(DesktopMenuAction::as_str))
            .or_else(|| item.role.map(DesktopMenuRole::as_str)),
    }
}

pub trait DesktopMenuExtensionItem {
    fn id(&self) -> &str;
    fn after(&self) -> Option<&str>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedDesktopMenuEntry<Entry> {
    pub key: Option<String>,
    pub entry: Entry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopMenuCombinedEntry<Entry, Extra> {
    Base(Entry),
    Extra(Extra),
}

/// Places extension items after the entry their `after` names, or at the end of the menu.
pub fn desktop_menu_with_extensions<Entry, Extra>(
    base: &[KeyedDesktopMenuEntry<Entry>],
    extra: &[Extra],
) -> Vec<KeyedDesktopMenuEntry<DesktopMenuCombinedEntry<Entry, Extra>>>
where
    Entry: Clone,
    Extra: DesktopMenuExtensionItem + Clone,
{
    let mut list: Vec<KeyedDesktopMenuEntry<DesktopMenuCombinedEntry<Entry, Extra>>> = base
        .iter()
        .map(|item| KeyedDesktopMenuEntry {
            key: item.key.clone(),
            entry: DesktopMenuCombinedEntry::Base(item.entry.clone()),
        })
        .collect();

    for item in extra {
        let next = KeyedDesktopMenuEntry {
            key: Some(item.id().to_owned()),
            entry: DesktopMenuCombinedEntry::Extra(item.clone()),
        };
        let index = item
            .after()
            .filter(|after| !after.is_empty())
            .and_then(|after| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestExtra {
        id: String,
        after: Option<String>,
    }

    impl DesktopMenuExtensionItem for TestExtra {
        fn id(&self) -> &str {
            &self.id
        }

        fn after(&self) -> Option<&str> {
            self.after.as_deref()
        }
    }

    #[test]
    fn filters_menus_and_items_by_platform() {
        let mac_menus: Vec<&str> = DESKTOP_MENU
            .iter()
            .filter(|m| desktop_menu_visible(m.platforms, DesktopMenuPlatform::Macos))
            .map(|m| m.id)
            .collect();
        assert_eq!(
            mac_menus,
            vec!["app", "file", "edit", "view", "go", "window", "help"]
        );

        let win_menus: Vec<&str> = DESKTOP_MENU
            .iter()
            .filter(|m| desktop_menu_visible(m.platforms, DesktopMenuPlatform::Windows))
            .map(|m| m.id)
            .collect();
        assert_eq!(
            win_menus,
            vec!["file", "edit", "view", "go", "window", "help"]
        );

        let file_menu = DESKTOP_MENU.iter().find(|m| m.id == "file").unwrap();
        let file_mac_keys: Vec<Option<&str>> = file_menu
            .items
            .iter()
            .filter(|e| desktop_menu_visible(e.platforms(), DesktopMenuPlatform::Macos))
            .map(desktop_menu_key)
            .collect();
        assert_eq!(
            file_mac_keys,
            vec![
                Some("session.new"),
                Some("project.open"),
                Some("window.new"),
                None,
                Some("window.close"),
            ]
        );

        let file_win_keys: Vec<Option<&str>> = file_menu
            .items
            .iter()
            .filter(|e| desktop_menu_visible(e.platforms(), DesktopMenuPlatform::Windows))
            .map(desktop_menu_key)
            .collect();
        assert_eq!(
            file_win_keys,
            vec![
                Some("session.new"),
                Some("project.open"),
                Some("settings.open"),
                Some("window.new"),
                None,
                Some("window.close"),
            ]
        );
    }

    #[test]
    fn desktop_menu_key_prefers_command_then_action_then_role() {
        let app_menu = DESKTOP_MENU.iter().find(|m| m.id == "app").unwrap();
        assert_eq!(desktop_menu_key(&app_menu.items[0]), Some("about"));
        assert_eq!(
            desktop_menu_key(&app_menu.items[1]),
            Some("app.installCli")
        );
        assert_eq!(desktop_menu_key(&app_menu.items[2]), Some("settings.open"));
        assert_eq!(desktop_menu_key(&app_menu.items[6]), None);
    }

    #[test]
    fn inserts_extension_items_after_anchor_or_at_end_and_chains_anchors() {
        let base = vec![
            KeyedDesktopMenuEntry {
                key: Some("a".to_owned()),
                entry: "A",
            },
            KeyedDesktopMenuEntry {
                key: None,
                entry: "---",
            },
            KeyedDesktopMenuEntry {
                key: Some("b".to_owned()),
                entry: "B",
            },
        ];

        let extra = vec![
            TestExtra {
                id: "ext.1".to_owned(),
                after: Some("a".to_owned()),
            },
            TestExtra {
                id: "ext.2".to_owned(),
                after: Some("ext.1".to_owned()),
            },
            TestExtra {
                id: "ext.tail".to_owned(),
                after: Some("missing".to_owned()),
            },
            TestExtra {
                id: "ext.end".to_owned(),
                after: None,
            },
        ];

        let merged = desktop_menu_with_extensions(&base, &extra);
        let keys: Vec<Option<&str>> = merged.iter().map(|e| e.key.as_deref()).collect();
        assert_eq!(
            keys,
            vec![
                Some("a"),
                Some("ext.1"),
                Some("ext.2"),
                None,
                Some("b"),
                Some("ext.tail"),
                Some("ext.end"),
            ]
        );
    }
}
