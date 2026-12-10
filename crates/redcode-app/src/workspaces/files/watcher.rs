//! 1:1 port of `packages/app/src/workspaces/files/watcher.ts`.

use crate::runtime::server::types::{FileNode, FileNodeType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilesystemEventKind {
    Add,
    Change,
    Unlink,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesystemChangedData {
    pub file: String,
    pub event: FilesystemEventKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatcherEvent {
    pub id: String,
    pub created: u64,
    pub data: FilesystemChangedData,
}

pub trait WatcherOps {
    fn normalize(&self, input: &str) -> String;
    fn has_file(&self, path: &str) -> bool;
    fn is_open(&self, _path: &str) -> bool {
        false
    }
    fn load_file(&mut self, path: &str);
    fn node(&self, path: &str) -> Option<FileNode>;
    fn is_dir_loaded(&self, path: &str) -> bool;
    fn refresh_dir(&mut self, path: &str);
}

pub fn invalidate_from_watcher<O: WatcherOps>(event: &WatcherEvent, ops: &mut O) {
    let path = ops.normalize(&event.data.file);
    if path.is_empty() {
        return;
    }
    if path.starts_with(".git/") {
        return;
    }

    if ops.has_file(&path) || ops.is_open(&path) {
        ops.load_file(&path);
    }

    if event.data.event == FilesystemEventKind::Change {
        if ops.node(&path).map(|n| n.kind) != Some(FileNodeType::Directory) {
            return;
        }
        if !ops.is_dir_loaded(&path) {
            return;
        }
        ops.refresh_dir(&path);
        return;
    }

    let parent = match path.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    };

    if !ops.is_dir_loaded(parent) {
        return;
    }

    ops.refresh_dir(parent);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filesystem_event(file: &str, event: FilesystemEventKind) -> WatcherEvent {
        WatcherEvent {
            id: format!("evt_{file}"),
            created: 1,
            data: FilesystemChangedData {
                file: file.to_string(),
                event,
            },
        }
    }

    struct MockWatcherOps<FHas, FOpen, FNode, FDir> {
        has_file_fn: FHas,
        is_open_fn: FOpen,
        node_fn: FNode,
        is_dir_loaded_fn: FDir,
        loads: Vec<String>,
        refreshes: Vec<String>,
        panic_on_load: bool,
    }

    impl<FHas, FOpen, FNode, FDir> WatcherOps for MockWatcherOps<FHas, FOpen, FNode, FDir>
    where
        FHas: Fn(&str) -> bool,
        FOpen: Fn(&str) -> bool,
        FNode: Fn(&str) -> Option<FileNode>,
        FDir: Fn(&str) -> bool,
    {
        fn normalize(&self, input: &str) -> String {
            input.to_string()
        }
        fn has_file(&self, path: &str) -> bool {
            (self.has_file_fn)(path)
        }
        fn is_open(&self, path: &str) -> bool {
            (self.is_open_fn)(path)
        }
        fn load_file(&mut self, path: &str) {
            if self.panic_on_load {
                panic!("should not load");
            }
            self.loads.push(path.to_string());
        }
        fn node(&self, path: &str) -> Option<FileNode> {
            (self.node_fn)(path)
        }
        fn is_dir_loaded(&self, path: &str) -> bool {
            (self.is_dir_loaded_fn)(path)
        }
        fn refresh_dir(&mut self, path: &str) {
            self.refreshes.push(path.to_string());
        }
    }

    #[test]
    fn reloads_open_files_and_refreshes_loaded_parent_on_add() {
        let mut ops = MockWatcherOps {
            has_file_fn: |p: &str| p == "src/new.ts",
            is_open_fn: |_: &str| false,
            node_fn: |_: &str| None,
            is_dir_loaded_fn: |p: &str| p == "src",
            loads: Vec::new(),
            refreshes: Vec::new(),
            panic_on_load: false,
        };

        invalidate_from_watcher(&filesystem_event("src/new.ts", FilesystemEventKind::Add), &mut ops);
        assert_eq!(ops.loads, vec!["src/new.ts"]);
        assert_eq!(ops.refreshes, vec!["src"]);
    }

    #[test]
    fn reloads_files_that_are_open_in_tabs() {
        let mut ops = MockWatcherOps {
            has_file_fn: |_: &str| false,
            is_open_fn: |p: &str| p == "src/open.ts",
            node_fn: |_: &str| {
                Some(FileNode {
                    path: "src/open.ts".to_string(),
                    kind: FileNodeType::File,
                    name: "open.ts".to_string(),
                    absolute: "/repo/src/open.ts".to_string(),
                    ignored: false,
                })
            },
            is_dir_loaded_fn: |_: &str| false,
            loads: Vec::new(),
            refreshes: Vec::new(),
            panic_on_load: false,
        };

        invalidate_from_watcher(
            &filesystem_event("src/open.ts", FilesystemEventKind::Change),
            &mut ops,
        );
        assert_eq!(ops.loads, vec!["src/open.ts"]);
    }

    #[test]
    fn refreshes_only_changed_loaded_directory_nodes() {
        let mut dir_ops = MockWatcherOps {
            has_file_fn: |_: &str| false,
            is_open_fn: |_: &str| false,
            node_fn: |_: &str| {
                Some(FileNode {
                    path: "src".to_string(),
                    kind: FileNodeType::Directory,
                    name: "src".to_string(),
                    absolute: "/repo/src".to_string(),
                    ignored: false,
                })
            },
            is_dir_loaded_fn: |p: &str| p == "src",
            loads: Vec::new(),
            refreshes: Vec::new(),
            panic_on_load: false,
        };
        invalidate_from_watcher(
            &filesystem_event("src", FilesystemEventKind::Change),
            &mut dir_ops,
        );

        let mut file_ops = MockWatcherOps {
            has_file_fn: |_: &str| false,
            is_open_fn: |_: &str| false,
            node_fn: |_: &str| {
                Some(FileNode {
                    path: "src/file.ts".to_string(),
                    kind: FileNodeType::File,
                    name: "file.ts".to_string(),
                    absolute: "/repo/src/file.ts".to_string(),
                    ignored: false,
                })
            },
            is_dir_loaded_fn: |_: &str| true,
            loads: Vec::new(),
            refreshes: Vec::new(),
            panic_on_load: false,
        };
        invalidate_from_watcher(
            &filesystem_event("src/file.ts", FilesystemEventKind::Change),
            &mut file_ops,
        );

        let mut refresh = dir_ops.refreshes;
        refresh.extend(file_ops.refreshes);
        assert_eq!(refresh, vec!["src"]);
    }

    #[test]
    fn ignores_invalid_or_git_watcher_updates() {
        let mut ops = MockWatcherOps {
            has_file_fn: |_: &str| true,
            is_open_fn: |_: &str| false,
            node_fn: |_: &str| None,
            is_dir_loaded_fn: |_: &str| true,
            loads: Vec::new(),
            refreshes: Vec::new(),
            panic_on_load: true,
        };
        invalidate_from_watcher(
            &filesystem_event(".git/index.lock", FilesystemEventKind::Change),
            &mut ops,
        );
        assert!(ops.refreshes.is_empty());
    }
}
