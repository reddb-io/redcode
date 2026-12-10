//! 1:1 port of `packages/util/src/task-tree.ts`.

use std::collections::{HashMap, HashSet};

pub trait TaskNode {
    fn id(&self) -> Option<&str>;
    fn parent_id(&self) -> Option<&str>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskTreeRow<T> {
    pub task: T,
    pub depth: usize,
}

/// Stable pre-order projection for a flat task graph. Orphans stay visible as roots.
pub fn task_tree<T: TaskNode>(tasks: &[T]) -> Vec<TaskTreeRow<&T>> {
    let indexed: HashSet<&str> = tasks
        .iter()
        .filter_map(|task| task.id().filter(|id| !id.is_empty()))
        .collect();
    let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();

    for (idx, task) in tasks.iter().enumerate() {
        let parent = task
            .parent_id()
            .filter(|pid| !pid.is_empty() && indexed.contains(pid));
        match parent {
            None => roots.push(idx),
            Some(pid) => children.entry(pid).or_default().push(idx),
        }
    }

    let mut rows: Vec<TaskTreeRow<&T>> = Vec::with_capacity(tasks.len());
    let mut seen = vec![false; tasks.len()];

    fn visit<'a, T: TaskNode>(
        idx: usize,
        depth: usize,
        tasks: &'a [T],
        children: &HashMap<&str, Vec<usize>>,
        seen: &mut [bool],
        rows: &mut Vec<TaskTreeRow<&'a T>>,
    ) {
        if seen[idx] {
            return;
        }
        seen[idx] = true;
        let task = &tasks[idx];
        rows.push(TaskTreeRow { task, depth });
        if let Some(id) = task.id().filter(|id| !id.is_empty())
            && let Some(kids) = children.get(id)
        {
            for &child in kids {
                visit(child, depth + 1, tasks, children, seen, rows);
            }
        }
    }

    for idx in roots {
        visit(idx, 0, tasks, &children, &mut seen, &mut rows);
    }
    for idx in 0..tasks.len() {
        visit(idx, 0, tasks, &children, &mut seen, &mut rows);
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SimpleTask {
        id: &'static str,
        parent_id: Option<&'static str>,
    }

    impl TaskNode for SimpleTask {
        fn id(&self) -> Option<&str> {
            Some(self.id)
        }
        fn parent_id(&self) -> Option<&str> {
            self.parent_id
        }
    }

    #[test]
    fn keeps_input_order_while_nesting_descendants() {
        let tasks = [
            SimpleTask {
                id: "root",
                parent_id: None,
            },
            SimpleTask {
                id: "sibling",
                parent_id: None,
            },
            SimpleTask {
                id: "child",
                parent_id: Some("root"),
            },
            SimpleTask {
                id: "grandchild",
                parent_id: Some("child"),
            },
        ];
        let projected: Vec<(&str, usize)> = task_tree(&tasks)
            .into_iter()
            .map(|row| (row.task.id, row.depth))
            .collect();
        assert_eq!(
            projected,
            vec![("root", 0), ("child", 1), ("grandchild", 2), ("sibling", 0)]
        );
    }

    #[test]
    fn keeps_an_orphan_visible_and_bounds_malformed_cycles() {
        let tasks = [
            SimpleTask {
                id: "orphan",
                parent_id: Some("missing"),
            },
            SimpleTask {
                id: "one",
                parent_id: Some("two"),
            },
            SimpleTask {
                id: "two",
                parent_id: Some("one"),
            },
        ];
        let projected: Vec<(&str, usize)> = task_tree(&tasks)
            .into_iter()
            .map(|row| (row.task.id, row.depth))
            .collect();
        assert_eq!(projected, vec![("orphan", 0), ("one", 0), ("two", 1)]);
    }
}
