//! 1:1 port of `packages/app/src/workspaces/files/tree-store.ts`.

use crate::runtime::server::types::{FileNode, FileNodeType};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectoryState {
    pub expanded: bool,
    pub loaded: Option<bool>,
    pub loading: Option<bool>,
    pub error: Option<String>,
    pub children: Option<Vec<String>>,
}

pub type ListDirFuture = Pin<Box<dyn Future<Output = Result<Vec<FileNode>, String>> + Send>>;

pub struct TreeStoreOptions {
    pub scope: Box<dyn Fn() -> String + Send + Sync>,
    pub normalize_dir: Box<dyn Fn(&str) -> String + Send + Sync>,
    pub list: Box<dyn Fn(String) -> ListDirFuture + Send + Sync>,
    pub on_error: Box<dyn Fn(&str) + Send + Sync>,
}

struct TreeInner {
    node: HashMap<String, FileNode>,
    dir: HashMap<String, DirectoryState>,
    inflight: HashMap<String, broadcast::Sender<()>>,
}

impl TreeInner {
    fn new() -> Self {
        let mut dir = HashMap::new();
        dir.insert(
            String::new(),
            DirectoryState {
                expanded: true,
                ..Default::default()
            },
        );
        Self {
            node: HashMap::new(),
            dir,
            inflight: HashMap::new(),
        }
    }

    fn ensure_dir(&mut self, path: &str) {
        self.dir.entry(path.to_string()).or_insert_with(|| DirectoryState {
            expanded: false,
            ..Default::default()
        });
    }
}

pub struct FileTreeStore {
    options: Arc<TreeStoreOptions>,
    inner: Arc<Mutex<TreeInner>>,
}

impl FileTreeStore {
    pub fn reset(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.inflight.clear();
        inner.node.clear();
        inner.dir.clear();
        inner.dir.insert(
            String::new(),
            DirectoryState {
                expanded: true,
                ..Default::default()
            },
        );
    }

    pub async fn list_dir(&self, input: &str, force: bool) {
        let dir = (self.options.normalize_dir)(input);

        let rx = {
            let mut inner = self.inner.lock().unwrap();
            inner.ensure_dir(&dir);
            if !force && inner.dir.get(&dir).and_then(|d| d.loaded) == Some(true) {
                return;
            }
            if let Some(tx) = inner.inflight.get(&dir) {
                Some(tx.subscribe())
            } else {
                let (tx, _) = broadcast::channel(1);
                inner.inflight.insert(dir.clone(), tx);
                if let Some(entry) = inner.dir.get_mut(&dir) {
                    entry.loading = Some(true);
                    entry.error = None;
                }
                None
            }
        };

        if let Some(mut rx) = rx {
            let _ = rx.recv().await;
            return;
        }

        let directory = (self.options.scope)();
        let res = (self.options.list)(dir.clone()).await;

        let error_to_report = {
            let mut inner = self.inner.lock().unwrap();
            let err = if (self.options.scope)() != directory {
                None
            } else {
                match res {
                    Ok(nodes) => {
                        let prev_children = inner
                            .dir
                            .get(&dir)
                            .and_then(|d| d.children.clone())
                            .unwrap_or_default();
                        let next_children: Vec<String> =
                            nodes.iter().map(|n| n.path.clone()).collect();
                        let next_set: HashSet<&str> =
                            next_children.iter().map(String::as_str).collect();

                        let mut removed_dirs = Vec::new();
                        for child in &prev_children {
                            if next_set.contains(child.as_str()) {
                                continue;
                            }
                            if let Some(existing) = inner.node.remove(child)
                                && existing.kind == FileNodeType::Directory
                            {
                                removed_dirs.push(child.clone());
                            }
                        }

                        if !removed_dirs.is_empty() {
                            inner.node.retain(|key, _| {
                                !removed_dirs
                                    .iter()
                                    .any(|removed| key.starts_with(&format!("{removed}/")))
                            });
                        }

                        for node in nodes {
                            inner.node.insert(node.path.clone(), node);
                        }

                        if let Some(entry) = inner.dir.get_mut(&dir) {
                            entry.loaded = Some(true);
                            entry.loading = Some(false);
                            entry.children = Some(next_children);
                        }
                        None
                    }
                    Err(message) => {
                        if let Some(entry) = inner.dir.get_mut(&dir) {
                            entry.loading = Some(false);
                            entry.error = Some(message.clone());
                        }
                        Some(message)
                    }
                }
            };

            if let Some(tx) = inner.inflight.remove(&dir) {
                let _ = tx.send(());
            }
            err
        };

        if let Some(message) = error_to_report {
            (self.options.on_error)(&message);
        }
    }

    /// `list = false` marks a directory expanded without fetching its children, for
    /// trees whose nodes are synthesized from a filter.
    pub fn expand_dir(&self, input: &str, list: bool) -> Option<impl Future<Output = ()> + '_> {
        let dir = (self.options.normalize_dir)(input);
        {
            let mut inner = self.inner.lock().unwrap();
            inner.ensure_dir(&dir);
            if let Some(entry) = inner.dir.get_mut(&dir) {
                entry.expanded = true;
            }
        }
        if list {
            Some(async move {
                self.list_dir(&dir, false).await;
            })
        } else {
            None
        }
    }

    pub fn collapse_dir(&self, input: &str) {
        let dir = (self.options.normalize_dir)(input);
        let mut inner = self.inner.lock().unwrap();
        inner.ensure_dir(&dir);
        if let Some(entry) = inner.dir.get_mut(&dir) {
            entry.expanded = false;
        }
    }

    pub fn dir_state(&self, input: &str) -> Option<DirectoryState> {
        let dir = (self.options.normalize_dir)(input);
        self.inner.lock().unwrap().dir.get(&dir).cloned()
    }

    pub fn children(&self, input: &str) -> Vec<FileNode> {
        let dir = (self.options.normalize_dir)(input);
        let inner = self.inner.lock().unwrap();
        let Some(ids) = inner.dir.get(&dir).and_then(|d| d.children.as_ref()) else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|id| inner.node.get(id).cloned())
            .collect()
    }

    pub fn node(&self, path: &str) -> Option<FileNode> {
        self.inner.lock().unwrap().node.get(path).cloned()
    }

    pub fn is_loaded(&self, path: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .dir
            .get(path)
            .and_then(|d| d.loaded)
            .unwrap_or(false)
    }
}

pub fn create_file_tree_store(options: TreeStoreOptions) -> FileTreeStore {
    FileTreeStore {
        options: Arc::new(options),
        inner: Arc::new(Mutex::new(TreeInner::new())),
    }
}
