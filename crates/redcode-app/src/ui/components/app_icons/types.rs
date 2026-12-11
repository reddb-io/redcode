//! 1:1 port of `packages/ui/src/components/app-icons/types.ts`.
//!
//! Generated app icon identifiers used by the app-icon spritesheet.

pub const ICON_NAMES: &[&str] = &[
    "vscode",
    "cursor",
    "zed",
    "file-explorer",
    "finder",
    "terminal",
    "iterm2",
    "ghostty",
    "warp",
    "xcode",
    "android-studio",
    "antigravity",
    "textmate",
    "powershell",
    "sublime-text",
];

pub type IconName = &'static str;

pub fn is_app_icon_name(name: &str) -> bool {
    ICON_NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn contains_all_generated_app_icon_names_in_exact_order() {
        assert_eq!(ICON_NAMES.len(), 15);
        assert_eq!(
            ICON_NAMES,
            &[
                "vscode",
                "cursor",
                "zed",
                "file-explorer",
                "finder",
                "terminal",
                "iterm2",
                "ghostty",
                "warp",
                "xcode",
                "android-studio",
                "antigravity",
                "textmate",
                "powershell",
                "sublime-text",
            ]
        );
        let unique: HashSet<&str> = ICON_NAMES.iter().copied().collect();
        assert_eq!(unique.len(), ICON_NAMES.len());
    }

    #[test]
    fn recognizes_valid_and_rejects_unknown_app_icon_names() {
        for &name in ICON_NAMES {
            assert!(is_app_icon_name(name));
        }
        assert!(!is_app_icon_name(""));
        assert!(!is_app_icon_name("neovim"));
        assert!(!is_app_icon_name("VSCode"));
    }
}
