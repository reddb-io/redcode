//! 1:1 port of `packages/app/src/shell/commands/entries.ts`.

use crate::runtime::server::registry::ServerConnectionKey;
use crate::shell::commands::command::CommandOption;
use crate::shell::state::layout::LocalProject;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandPaletteEntryType {
    Command,
    File,
    Session,
}

#[derive(Clone, Debug)]
pub struct CommandPaletteEntry {
    pub id: String,
    pub entry_type: CommandPaletteEntryType,
    pub title: String,
    pub description: Option<String>,
    pub keybind: Option<String>,
    pub category: String,
    pub option: Option<CommandOption>,
    pub path: Option<String>,
    pub directory: Option<String>,
    pub session_id: Option<String>,
    pub server: Option<ServerConnectionKey>,
    pub project: Option<LocalProject>,
    pub archived: Option<i64>,
    pub updated: Option<i64>,
}

pub fn unique_command_palette_entries(
    items: Vec<CommandPaletteEntry>,
) -> Vec<CommandPaletteEntry> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| seen.insert(item.id.clone()))
        .collect()
}

pub fn create_command_palette_file_entry(
    path: impl Into<String>,
    category: impl Into<String>,
) -> CommandPaletteEntry {
    let path = path.into();
    CommandPaletteEntry {
        id: format!("file:{path}"),
        entry_type: CommandPaletteEntryType::File,
        title: path.clone(),
        description: None,
        keybind: None,
        category: category.into(),
        option: None,
        path: Some(path),
        directory: None,
        session_id: None,
        server: None,
        project: None,
        archived: None,
        updated: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_entry(id: &str, title: &str) -> CommandPaletteEntry {
        CommandPaletteEntry {
            id: id.to_owned(),
            entry_type: CommandPaletteEntryType::Command,
            title: title.to_owned(),
            description: None,
            keybind: None,
            category: "Commands".to_owned(),
            option: None,
            path: None,
            directory: None,
            session_id: None,
            server: None,
            project: None,
            archived: None,
            updated: None,
        }
    }

    #[test]
    fn creates_file_entry_with_prefixed_id_and_matching_title_and_path() {
        let entry = create_command_palette_file_entry("src/main.rs", "Files");
        assert_eq!(entry.id, "file:src/main.rs");
        assert_eq!(entry.entry_type, CommandPaletteEntryType::File);
        assert_eq!(entry.title, "src/main.rs");
        assert_eq!(entry.category, "Files");
        assert_eq!(entry.path.as_deref(), Some("src/main.rs"));
        assert!(entry.description.is_none());
        assert!(entry.option.is_none());
        assert!(entry.session_id.is_none());
    }

    #[test]
    fn deduplicates_entries_keeping_first_occurrence_in_order() {
        let items = vec![
            command_entry("a", "First A"),
            create_command_palette_file_entry("src/lib.rs", "Files"),
            command_entry("a", "Duplicate A"),
            create_command_palette_file_entry("src/lib.rs", "Recent"),
            command_entry("b", "Only B"),
        ];

        let unique = unique_command_palette_entries(items);
        let ids_and_titles: Vec<(&str, &str, &str)> = unique
            .iter()
            .map(|e| (e.id.as_str(), e.title.as_str(), e.category.as_str()))
            .collect();

        assert_eq!(
            ids_and_titles,
            vec![
                ("a", "First A", "Commands"),
                ("file:src/lib.rs", "src/lib.rs", "Files"),
                ("b", "Only B", "Commands"),
            ]
        );
    }

    #[test]
    fn handles_empty_entry_list() {
        assert!(unique_command_palette_entries(Vec::new()).is_empty());
    }
}
