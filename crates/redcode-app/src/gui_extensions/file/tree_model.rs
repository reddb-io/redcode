//! 1:1 port of `packages/gui-extensions/src/file/tree-model.ts`.

use crate::gui_extensions::sdk::FileNode;
use crate::runtime::server::types::FileNodeType;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTreeV2Node {
    pub name: String,
    pub path: String,
    pub absolute: String,
    #[serde(rename = "type")]
    pub kind: FileNodeType,
    pub ignored: bool,
    pub original_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileTreeV2Model {
    pub children: HashMap<String, Vec<FileTreeV2Node>>,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTreeV2Row {
    pub node: FileTreeV2Node,
    pub level: usize,
}

pub fn normalize_file_tree_v2_path(value: &str) -> String {
    let slashes = value.replace('\\', "/");
    let trimmed = slashes.trim_matches('/');
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_slash = false;
    for ch in trimmed.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    out
}

pub fn build_file_tree_v2_model<S: AsRef<str>>(paths: &[S]) -> FileTreeV2Model {
    let mut nodes: BTreeMap<String, FileTreeV2Node> = BTreeMap::new();

    for value in paths {
        let raw = value.as_ref();
        let file = normalize_file_tree_v2_path(raw);
        if file.is_empty() {
            continue;
        }

        let parts: Vec<&str> = file.split('/').collect();
        for (index, &name) in parts.iter().enumerate() {
            let path = parts[..=index].join("/");
            if nodes.contains_key(&path) {
                continue;
            }
            let is_leaf = index == parts.len() - 1;
            nodes.insert(
                path.clone(),
                FileTreeV2Node {
                    name: name.to_string(),
                    path: path.clone(),
                    absolute: path.clone(),
                    kind: if is_leaf {
                        FileNodeType::File
                    } else {
                        FileNodeType::Directory
                    },
                    ignored: false,
                    original_path: if is_leaf { raw.to_string() } else { path },
                },
            );
        }
    }

    let total = nodes.len();
    let mut children: HashMap<String, Vec<FileTreeV2Node>> = HashMap::new();
    for node in nodes.into_values() {
        let parent = match node.path.rfind('/') {
            Some(idx) => node.path[..idx].to_string(),
            None => String::new(),
        };
        children.entry(parent).or_default().push(node);
    }

    for list in children.values_mut() {
        list.sort_by(|a, b| {
            if a.kind != b.kind {
                return if a.kind == FileNodeType::Directory {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
    }

    FileTreeV2Model { children, total }
}

pub fn flatten_file_tree_v2<F>(model: &FileTreeV2Model, mut expanded: F) -> Vec<FileTreeV2Row>
where
    F: FnMut(&str) -> bool,
{
    let mut rows = Vec::new();
    let mut stack: Vec<FileTreeV2Row> = model
        .children
        .get("")
        .map(|roots| {
            roots
                .iter()
                .rev()
                .map(|node| FileTreeV2Row {
                    node: node.clone(),
                    level: 0,
                })
                .collect()
        })
        .unwrap_or_default();

    while let Some(row) = stack.pop() {
        let is_dir = row.node.kind == FileNodeType::Directory;
        let path = row.node.path.clone();
        let level = row.level;
        rows.push(row);

        if !is_dir || !expanded(&path) {
            continue;
        }
        if let Some(kids) = model.children.get(&path) {
            for child in kids.iter().rev() {
                stack.push(FileTreeV2Row {
                    node: child.clone(),
                    level: level + 1,
                });
            }
        }
    }

    rows
}

fn to_live_node(node: &FileNode) -> FileTreeV2Node {
    FileTreeV2Node {
        name: node.name.clone(),
        path: normalize_file_tree_v2_path(&node.path),
        absolute: node.absolute.clone(),
        kind: node.kind,
        ignored: node.ignored,
        original_path: node.path.clone(),
    }
}

pub fn flatten_live_file_tree_v2<C, E>(mut children: C, mut expanded: E) -> Vec<FileTreeV2Row>
where
    C: FnMut(&str) -> Vec<FileNode>,
    E: FnMut(&str) -> bool,
{
    let mut rows = Vec::new();
    let mut stack: Vec<FileTreeV2Row> = children("")
        .iter()
        .rev()
        .map(|node| FileTreeV2Row {
            node: to_live_node(node),
            level: 0,
        })
        .collect();

    while let Some(row) = stack.pop() {
        let is_dir = row.node.kind == FileNodeType::Directory;
        let path = row.node.path.clone();
        let orig = row.node.original_path.clone();
        let level = row.level;
        rows.push(row);

        if !is_dir || !expanded(&path) {
            continue;
        }
        let nested = children(&orig);
        for child in nested.iter().rev() {
            stack.push(FileTreeV2Row {
                node: to_live_node(child),
                level: level + 1,
            });
        }
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_sorted_tree_and_flattens_expanded_directories() {
        let model = build_file_tree_v2_model(&[
            "src/z.ts",
            "src/lib/b.ts",
            "src/lib/a.ts",
            "README.md",
            "docs/guide.md",
        ]);

        assert_eq!(model.total, 8);
        let rows = flatten_file_tree_v2(&model, |_| true);
        let summary: Vec<(&str, FileNodeType, usize)> = rows
            .iter()
            .map(|r| (r.node.path.as_str(), r.node.kind, r.level))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("docs", FileNodeType::Directory, 0),
                ("docs/guide.md", FileNodeType::File, 1),
                ("src", FileNodeType::Directory, 0),
                ("src/lib", FileNodeType::Directory, 1),
                ("src/lib/a.ts", FileNodeType::File, 2),
                ("src/lib/b.ts", FileNodeType::File, 2),
                ("src/z.ts", FileNodeType::File, 1),
                ("README.md", FileNodeType::File, 0),
            ]
        );
    }

    #[test]
    fn normalizes_duplicate_and_messy_paths() {
        let model =
            build_file_tree_v2_model(&["src\\lib\\a.ts", "src/lib/a.ts", "/src//lib/b.ts/"]);
        let rows = flatten_file_tree_v2(&model, |_| true);
        let paths: Vec<&str> = rows.iter().map(|r| r.node.path.as_str()).collect();
        assert_eq!(paths, vec!["src", "src/lib", "src/lib/a.ts", "src/lib/b.ts"]);
        assert_eq!(
            rows.iter()
                .find(|r| r.node.path == "src/lib/a.ts")
                .map(|r| r.node.original_path.as_str()),
            Some("src\\lib\\a.ts")
        );
    }

    #[test]
    fn flattens_live_children_using_original_paths_for_nested_lookups() {
        let mut nodes: HashMap<&str, Vec<FileNode>> = HashMap::new();
        nodes.insert(
            "",
            vec![
                FileNode {
                    name: "src".to_string(),
                    path: "src".to_string(),
                    absolute: "/repo/src".to_string(),
                    kind: FileNodeType::Directory,
                    ignored: false,
                },
                FileNode {
                    name: "README.md".to_string(),
                    path: "README.md".to_string(),
                    absolute: "/repo/README.md".to_string(),
                    kind: FileNodeType::File,
                    ignored: false,
                },
            ],
        );
        nodes.insert(
            "src",
            vec![
                FileNode {
                    name: "a.ts".to_string(),
                    path: "src/a.ts".to_string(),
                    absolute: "/repo/src/a.ts".to_string(),
                    kind: FileNodeType::File,
                    ignored: false,
                },
                FileNode {
                    name: "lib".to_string(),
                    path: "src/lib".to_string(),
                    absolute: "/repo/src/lib".to_string(),
                    kind: FileNodeType::Directory,
                    ignored: false,
                },
            ],
        );
        nodes.insert(
            "src/lib",
            vec![FileNode {
                name: "b.ts".to_string(),
                path: "src/lib/b.ts".to_string(),
                absolute: "/repo/src/lib/b.ts".to_string(),
                kind: FileNodeType::File,
                ignored: false,
            }],
        );

        let rows = flatten_live_file_tree_v2(
            |path| nodes.get(path).cloned().unwrap_or_default(),
            |path| path == "src",
        );
        let summary: Vec<(&str, &str, usize)> = rows
            .iter()
            .map(|r| (r.node.path.as_str(), r.node.original_path.as_str(), r.level))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("src", "src", 0),
                ("src/a.ts", "src/a.ts", 1),
                ("src/lib", "src/lib", 1),
                ("README.md", "README.md", 0),
            ]
        );
    }
}
