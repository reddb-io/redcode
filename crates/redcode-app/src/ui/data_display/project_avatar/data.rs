//! 1:1 port of `packages/ui/src/data-display/project-avatar/data.ts`.

pub const PROJECT_AVATAR_VARIANTS: [&str; 9] = [
    "orange", "yellow", "cyan", "green", "red", "pink", "blue", "purple", "gray",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectAvatarVariant {
    Orange,
    Yellow,
    Cyan,
    Green,
    Red,
    Pink,
    Blue,
    Purple,
    Gray,
}

impl ProjectAvatarVariant {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Cyan => "cyan",
            Self::Green => "green",
            Self::Red => "red",
            Self::Pink => "pink",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Gray => "gray",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectAvatarStyle {
    Variant(ProjectAvatarVariant),
    Outline,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectAvatarIcon<'a> {
    pub color: Option<&'a str>,
    pub url: Option<&'a str>,
    pub r#override: Option<&'a str>,
}

const OPENCODE_PROJECT_ID: &str = "4b0ea68d7af9a6031a7ffda7ad66e0cb83315750";

pub fn get_project_avatar_source<'a>(
    id: Option<&str>,
    icon: Option<&ProjectAvatarIcon<'a>>,
) -> Option<&'a str> {
    if id == Some(OPENCODE_PROJECT_ID) {
        return Some("https://opencode.ai/favicon.svg");
    }
    let icon = icon?;
    if let Some(ov) = icon.r#override
        && !ov.is_empty()
    {
        return Some(ov);
    }
    if let Some(color) = icon.color
        && !color.is_empty()
    {
        return None;
    }
    icon.url.filter(|u| !u.is_empty())
}

pub fn get_project_avatar_variant(key: Option<&str>) -> ProjectAvatarVariant {
    match key {
        Some("mint" | "cyan") => ProjectAvatarVariant::Cyan,
        Some("lime" | "green") => ProjectAvatarVariant::Green,
        Some("orange") => ProjectAvatarVariant::Orange,
        Some("yellow") => ProjectAvatarVariant::Yellow,
        Some("red") => ProjectAvatarVariant::Red,
        Some("pink") => ProjectAvatarVariant::Pink,
        Some("blue") => ProjectAvatarVariant::Blue,
        Some("purple") => ProjectAvatarVariant::Purple,
        _ => ProjectAvatarVariant::Gray,
    }
}

pub fn display_name(name: Option<&str>, worktree: &str) -> String {
    if let Some(n) = name
        && !n.is_empty()
    {
        return n.to_owned();
    }
    let trimmed = worktree.trim_end_matches(['/', '\\']);
    let filename = match trimmed.rfind(['/', '\\']) {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    };
    if !filename.is_empty() {
        filename.to_owned()
    } else {
        worktree.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_project_avatar_variants_sources_and_display_names() {
        assert_eq!(get_project_avatar_variant(Some("mint")), ProjectAvatarVariant::Cyan);
        assert_eq!(get_project_avatar_variant(Some("lime")), ProjectAvatarVariant::Green);
        assert_eq!(get_project_avatar_variant(Some("purple")), ProjectAvatarVariant::Purple);
        assert_eq!(get_project_avatar_variant(Some("unknown")), ProjectAvatarVariant::Gray);
        assert_eq!(
            get_project_avatar_source(Some(OPENCODE_PROJECT_ID), None),
            Some("https://opencode.ai/favicon.svg")
        );
        assert_eq!(
            get_project_avatar_source(
                None,
                Some(&ProjectAvatarIcon {
                    color: Some("red"),
                    url: Some("https://example.com/a.png"),
                    r#override: None,
                })
            ),
            None
        );
        assert_eq!(display_name(None, "C:\\Users\\filip\\redcode\\"), "redcode");
        assert_eq!(display_name(Some("RedCode"), "/repo/redcode"), "RedCode");
        assert_eq!(display_name(None, "/"), "/");
    }
}
