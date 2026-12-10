//! 1:1 port of `packages/app/src/workspaces/files/view-cache.ts`.

use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::scoped_cache::{ScopedCache, ScopedCacheOptions, create_scoped_cache};
use crate::workspaces::files::types::{FileViewState, SelectedLineRange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const WORKSPACE_KEY: &str = "__workspace__";
const MAX_FILE_VIEW_SESSIONS: usize = 20;
const MAX_VIEW_FILES: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileViewsSchema {
    #[serde(default)]
    pub file: BTreeMap<String, FileViewState>,
}

fn normalize_selected_lines(range: SelectedLineRange) -> SelectedLineRange {
    if range.start <= range.end {
        return range;
    }

    let start_side = range.side;
    let end_side = range.end_side.or(start_side);

    SelectedLineRange {
        start: range.end,
        end: range.start,
        side: end_side,
        end_side: if start_side != end_side {
            start_side
        } else {
            None
        },
    }
}

fn equal_selected_lines(
    a: Option<SelectedLineRange>,
    b: Option<SelectedLineRange>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(left), Some(right)) => {
            let l = normalize_selected_lines(left);
            let r = normalize_selected_lines(right);
            l.start == r.start && l.end == r.end && l.side == r.side && l.end_side == r.end_side
        }
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct FileViewSession {
    pub scope: ServerScope,
    pub directory: String,
    pub session_id: Option<String>,
    pub ready: bool,
    view: FileViewsSchema,
    insertion_order: Vec<String>,
}

impl FileViewSession {
    pub fn new(scope: ServerScope, directory: String, session_id: Option<String>) -> Self {
        Self {
            scope,
            directory,
            session_id,
            ready: true,
            view: FileViewsSchema::default(),
            insertion_order: Vec::new(),
        }
    }

    fn ensure_entry(&mut self, path: &str) -> &mut FileViewState {
        if !self.view.file.contains_key(path) {
            self.insertion_order.push(path.to_string());
        }
        self.view.file.entry(path.to_string()).or_default()
    }

    fn prune_view(&mut self, keep: Option<&str>) {
        if self.insertion_order.len() <= MAX_VIEW_FILES {
            return;
        }
        let excess = self.insertion_order.len() - MAX_VIEW_FILES;
        let drop_keys: Vec<String> = self
            .insertion_order
            .iter()
            .filter(|k| keep != Some(k.as_str()))
            .take(excess)
            .cloned()
            .collect();
        for key in &drop_keys {
            self.view.file.remove(key);
        }
        self.insertion_order.retain(|k| !drop_keys.contains(k));
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn scroll_top(&self, path: &str) -> Option<f64> {
        self.view.file.get(path).and_then(|f| f.scroll_top)
    }

    pub fn scroll_left(&self, path: &str) -> Option<f64> {
        self.view.file.get(path).and_then(|f| f.scroll_left)
    }

    pub fn selected_lines(&self, path: &str) -> Option<SelectedLineRange> {
        self.view
            .file
            .get(path)
            .and_then(|f| f.selected_lines.flatten())
    }

    pub fn set_scroll_top(&mut self, path: &str, top: f64) {
        let entry = self.ensure_entry(path);
        if entry.scroll_top == Some(top) {
            return;
        }
        entry.scroll_top = Some(top);
        self.prune_view(Some(path));
    }

    pub fn set_scroll_left(&mut self, path: &str, left: f64) {
        let entry = self.ensure_entry(path);
        if entry.scroll_left == Some(left) {
            return;
        }
        entry.scroll_left = Some(left);
        self.prune_view(Some(path));
    }

    pub fn set_selected_lines(&mut self, path: &str, range: Option<SelectedLineRange>) {
        let next = range.map(normalize_selected_lines);
        let entry = self.ensure_entry(path);
        if equal_selected_lines(entry.selected_lines.flatten(), next) {
            return;
        }
        entry.selected_lines = Some(next);
        self.prune_view(Some(path));
    }
}

type ViewSessionFactory = Box<dyn FnMut(&str) -> FileViewSession + Send>;

pub struct FileViewCache {
    cache: ScopedCache<FileViewSession, ViewSessionFactory>,
}

impl FileViewCache {
    pub fn load(&mut self, dir: &str, id: Option<&str>) -> &FileViewSession {
        let key = format!("{dir}\n{}", id.unwrap_or(WORKSPACE_KEY));
        self.cache.get(&key)
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }
}

pub fn create_file_view_cache(scope: ServerScope) -> FileViewCache {
    let factory: ViewSessionFactory = Box::new(move |key: &str| {
        let (dir, id) = match key.rfind('\n') {
            Some(split) => (&key[..split], &key[split + 1..]),
            None => (key, WORKSPACE_KEY),
        };
        FileViewSession::new(
            scope.clone(),
            dir.to_string(),
            if id == WORKSPACE_KEY {
                None
            } else {
                Some(id.to_string())
            },
        )
    });

    let cache = create_scoped_cache(
        factory,
        ScopedCacheOptions {
            max_entries: Some(MAX_FILE_VIEW_SESSIONS),
            ..Default::default()
        },
    );

    FileViewCache { cache }
}
