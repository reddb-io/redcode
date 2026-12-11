//! 1:1 port of `packages/app/src/home/projects/file-manager.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileManagerOs {
    Macos,
    Windows,
    Linux,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileManagerApp {
    pub label: &'static str,
    pub action_label: &'static str,
    pub icon: &'static str,
}

pub const fn file_manager_app(os: FileManagerOs) -> FileManagerApp {
    match os {
        FileManagerOs::Macos => FileManagerApp {
            label: "session.header.open.finder",
            action_label: "session.header.reveal.finder",
            icon: "finder",
        },
        FileManagerOs::Windows => FileManagerApp {
            label: "session.header.open.fileExplorer",
            action_label: "session.header.reveal.fileExplorer",
            icon: "file-explorer",
        },
        FileManagerOs::Linux | FileManagerOs::Unknown => FileManagerApp {
            label: "session.header.open.fileManager",
            action_label: "session.header.reveal.containingFolder",
            icon: "finder",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_platform_specific_file_manager_labels_and_icons() {
        assert_eq!(
            file_manager_app(FileManagerOs::Macos),
            FileManagerApp {
                label: "session.header.open.finder",
                action_label: "session.header.reveal.finder",
                icon: "finder",
            }
        );

        assert_eq!(
            file_manager_app(FileManagerOs::Windows),
            FileManagerApp {
                label: "session.header.open.fileExplorer",
                action_label: "session.header.reveal.fileExplorer",
                icon: "file-explorer",
            }
        );

        for os in [FileManagerOs::Linux, FileManagerOs::Unknown] {
            assert_eq!(
                file_manager_app(os),
                FileManagerApp {
                    label: "session.header.open.fileManager",
                    action_label: "session.header.reveal.containingFolder",
                    icon: "finder",
                }
            );
        }
    }

    #[test]
    fn serializes_file_manager_os_matching_ts_literals() {
        assert_eq!(
            serde_json::to_string(&FileManagerOs::Macos).unwrap(),
            "\"macos\""
        );
        assert_eq!(
            serde_json::to_string(&FileManagerOs::Windows).unwrap(),
            "\"windows\""
        );
        assert_eq!(
            serde_json::to_string(&FileManagerOs::Linux).unwrap(),
            "\"linux\""
        );
        assert_eq!(
            serde_json::to_string(&FileManagerOs::Unknown).unwrap(),
            "\"unknown\""
        );
    }
}
