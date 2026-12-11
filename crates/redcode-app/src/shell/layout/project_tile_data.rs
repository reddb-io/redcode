//! 1:1 port of `packages/app/src/shell/layout/project-tile-data.ts`.

fn series_role(color: &str) -> Option<u32> {
    match color {
        "blue" => Some(1),
        "orange" => Some(2),
        "cyan" | "mint" | "green" | "lime" => Some(3),
        "purple" => Some(4),
        "yellow" => Some(5),
        "pink" | "red" => Some(6),
        _ => None,
    }
}

/// A stable series role (1-6) for a project that never picked a color.
pub fn project_tone(key: &str) -> u32 {
    let hash = key.chars().fold(7u32, |value, ch| {
        let mut utf16 = [0u16; 2];
        let code = ch.encode_utf16(&mut utf16)[0] as u32;
        value.wrapping_mul(31).wrapping_add(code)
    });
    (hash % 6) + 1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProjectTileInput<'a> {
    pub id: Option<&'a str>,
    pub worktree: &'a str,
    pub icon_color: Option<&'a str>,
}

pub fn project_tile_tone(project: ProjectTileInput<'_>) -> String {
    if project.icon_color == Some("gray") {
        return "ink".to_owned();
    }
    if let Some(series) = project.icon_color.and_then(series_role) {
        return series.to_string();
    }
    project_tone(project.id.unwrap_or(project.worktree)).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_named_colors_to_ds_series_roles_and_gray_to_ink() {
        let cases = [
            ("blue", "1"),
            ("orange", "2"),
            ("cyan", "3"),
            ("mint", "3"),
            ("green", "3"),
            ("lime", "3"),
            ("purple", "4"),
            ("yellow", "5"),
            ("pink", "6"),
            ("red", "6"),
            ("gray", "ink"),
        ];

        for (color, expected) in cases {
            assert_eq!(
                project_tile_tone(ProjectTileInput {
                    id: Some("prj_1"),
                    worktree: "/repo",
                    icon_color: Some(color),
                }),
                expected,
                "color={color}"
            );
        }
    }

    #[test]
    fn hashes_project_tone_stably_into_1_through_6() {
        // Empty string: initial seed 7 => (7 % 6) + 1 = 2.
        assert_eq!(project_tone(""), 2);
        // "a": (7 * 31 + 97) = 314 => (314 % 6) + 1 = 3.
        assert_eq!(project_tone("a"), 3);

        for key in ["prj_1", "/repo/redcode", "workspace-alpha", "🚀"] {
            let tone = project_tone(key);
            assert!((1..=6).contains(&tone), "key={key} tone={tone}");
            assert_eq!(tone, project_tone(key));
        }
    }

    #[test]
    fn falls_back_to_id_then_worktree_when_color_missing_or_unknown() {
        assert_eq!(
            project_tile_tone(ProjectTileInput {
                id: Some("a"),
                worktree: "/repo",
                icon_color: None,
            }),
            "3"
        );
        assert_eq!(
            project_tile_tone(ProjectTileInput {
                id: None,
                worktree: "a",
                icon_color: Some("unknown"),
            }),
            "3"
        );
        // Matches JS `??`: empty id does not fall back to worktree.
        assert_eq!(
            project_tile_tone(ProjectTileInput {
                id: Some(""),
                worktree: "a",
                icon_color: None,
            }),
            "2"
        );
    }
}
