//! 1:1 port of `packages/app/src/workspaces/inventory.ts`.

use crate::runtime::server::scope::ServerScope;
use crate::runtime::server::types::{Project, WorktreeDirectory};
use crate::util::path::same_directory;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub fn worktree_inventory_key(scope: &ServerScope, project_id: &str) -> (String, &'static str, String) {
    (scope.as_str().to_string(), "worktree", project_id.to_string())
}

pub fn worktree_inventory_view_key(
    scope: &ServerScope,
    project_id: Option<&str>,
) -> (String, &'static str, Option<String>) {
    (
        scope.as_str().to_string(),
        "settings-workspace-inventory",
        project_id.map(str::to_string),
    )
}

/// Project metadata arrives without worktrees; a loaded inventory supplies the workspace list.
pub fn with_worktree_inventory(
    project: &Project,
    worktrees: Option<&[WorktreeDirectory]>,
) -> Project {
    let Some(worktrees) = worktrees else {
        return project.clone();
    };

    let sandboxes = worktrees
        .iter()
        .map(|item| item.directory.clone())
        .filter(|directory| !same_directory(&project.worktree, directory))
        .collect();

    Project {
        worktrees: worktrees.to_vec(),
        sandboxes,
        ..project.clone()
    }
}

pub trait WorktreeInventoryApi: Send + Sync {
    type Error: Send;

    fn list(
        &self,
        project_id: &str,
    ) -> impl Future<Output = Result<Vec<WorktreeDirectory>, Self::Error>> + Send;

    fn refresh(&self, project_id: &str) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

type InventoryKey = (String, &'static str, String);
type InFlightMap = HashMap<InventoryKey, broadcast::Sender<Option<Vec<WorktreeDirectory>>>>;

/// Reads use saved inventory; explicit demand also discovers external worktree changes.
pub struct WorktreeInventory<A, U> {
    scope: ServerScope,
    api: Arc<A>,
    updated: Arc<U>,
    cache: Arc<Mutex<HashMap<InventoryKey, Vec<WorktreeDirectory>>>>,
    in_flight: Arc<Mutex<InFlightMap>>,
}

impl<A, U> WorktreeInventory<A, U>
where
    A: WorktreeInventoryApi,
    U: Fn(&str, &[WorktreeDirectory]) + Send + Sync,
{
    pub fn cached(&self, project_id: &str) -> Option<Vec<WorktreeDirectory>> {
        let key = worktree_inventory_key(&self.scope, project_id);
        self.cache.lock().unwrap().get(&key).cloned()
    }

    pub fn clear(&self) {
        self.cache.lock().unwrap().clear();
        self.in_flight.lock().unwrap().clear();
    }

    pub async fn list(&self, project_id: &str) -> Option<Vec<WorktreeDirectory>> {
        let key = worktree_inventory_key(&self.scope, project_id);

        let rx = {
            let mut map = self.in_flight.lock().unwrap();
            if let Some(tx) = map.get(&key) {
                Some(tx.subscribe())
            } else {
                let (tx, _) = broadcast::channel(1);
                map.insert(key.clone(), tx);
                None
            }
        };

        if let Some(mut rx) = rx {
            return rx.recv().await.ok().flatten();
        }

        let result = match self.api.list(project_id).await {
            Ok(items) => {
                (self.updated)(project_id, &items);
                self.cache.lock().unwrap().insert(key.clone(), items.clone());
                Some(items)
            }
            Err(_) => None,
        };

        if let Some(tx) = self.in_flight.lock().unwrap().remove(&key) {
            let _ = tx.send(result.clone());
        }

        result
    }

    pub async fn refresh(&self, project_id: &str) {
        let _ = self.api.refresh(project_id).await;
    }
}

pub fn create_worktree_inventory<A, U>(
    scope: ServerScope,
    api: Arc<A>,
    updated: U,
) -> WorktreeInventory<A, U>
where
    A: WorktreeInventoryApi,
    U: Fn(&str, &[WorktreeDirectory]) + Send + Sync,
{
    WorktreeInventory {
        scope,
        api,
        updated: Arc::new(updated),
        cache: Arc::new(Mutex::new(HashMap::new())),
        in_flight: Arc::new(Mutex::new(HashMap::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::global_sync::utils::{
        CurrentProject, ProjectInfoInput, normalize_project_info, update_project_info,
    };
    use crate::runtime::server::types::ProjectTime;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::sync::Notify;

    fn wt(directory: &str, branch: Option<&str>) -> WorktreeDirectory {
        WorktreeDirectory {
            directory: directory.to_string(),
            branch: branch.map(str::to_string),
        }
    }

    struct MockWorktreeApi {
        calls: Mutex<Vec<String>>,
        refreshes: Mutex<Vec<String>>,
        rows: Mutex<Vec<WorktreeDirectory>>,
        fail: AtomicBool,
        gate: Option<Arc<Notify>>,
        refresh_gate: Option<Arc<Notify>>,
        append_feature: bool,
    }

    impl WorktreeInventoryApi for MockWorktreeApi {
        type Error = String;

        async fn list(&self, project_id: &str) -> Result<Vec<WorktreeDirectory>, String> {
            self.calls.lock().unwrap().push(project_id.to_string());
            if let Some(ref gate) = self.gate {
                gate.notified().await;
            }
            if self.fail.load(Ordering::SeqCst) {
                return Err("Location unavailable".to_string());
            }
            let fixed = self.rows.lock().unwrap().clone();
            if !fixed.is_empty() {
                return Ok(fixed);
            }
            let mut out = vec![wt(project_id, None)];
            if self.append_feature {
                out.push(wt(&format!("{project_id}/feature"), Some("git")));
            }
            Ok(out)
        }

        async fn refresh(&self, project_id: &str) -> Result<(), String> {
            self.refreshes.lock().unwrap().push(project_id.to_string());
            if let Some(ref gate) = self.refresh_gate {
                gate.notified().await;
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn lists_a_project_shares_in_flight_work_and_publishes_each_result() {
        let gate = Arc::new(Notify::new());
        let api = Arc::new(MockWorktreeApi {
            calls: Mutex::new(Vec::new()),
            refreshes: Mutex::new(Vec::new()),
            rows: Mutex::new(Vec::new()),
            fail: AtomicBool::new(false),
            gate: Some(Arc::clone(&gate)),
            refresh_gate: None,
            append_feature: true,
        });
        let updates = Arc::new(Mutex::new(Vec::<(String, Vec<WorktreeDirectory>)>::new()));
        let updates_cb = Arc::clone(&updates);
        let inventory = Arc::new(create_worktree_inventory(
            ServerScope::local(),
            Arc::clone(&api),
            move |dir: &str, items: &[WorktreeDirectory]| {
                updates_cb
                    .lock()
                    .unwrap()
                    .push((dir.to_string(), items.to_vec()));
            },
        ));

        let inv1 = Arc::clone(&inventory);
        let inv2 = Arc::clone(&inventory);
        let first = tokio::spawn(async move { inv1.list("/repo").await });
        while api.calls.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        let second = tokio::spawn(async move { inv2.list("/repo").await });
        tokio::task::yield_now().await;

        assert_eq!(*api.calls.lock().unwrap(), vec!["/repo"]);
        gate.notify_waiters();
        assert_eq!(first.await.unwrap().unwrap().len(), 2);
        assert_eq!(second.await.unwrap().unwrap().len(), 2);

        let inv3 = Arc::clone(&inventory);
        let third = tokio::spawn(async move { inv3.list("/repo").await });
        while api.calls.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }
        gate.notify_waiters();
        assert_eq!(third.await.unwrap().unwrap().len(), 2);

        assert_eq!(*api.calls.lock().unwrap(), vec!["/repo", "/repo"]);
        let expected_items = vec![wt("/repo", None), wt("/repo/feature", Some("git"))];
        assert_eq!(
            *updates.lock().unwrap(),
            vec![
                ("/repo".to_string(), expected_items.clone()),
                ("/repo".to_string(), expected_items),
            ]
        );
        assert_eq!(inventory.cached("/repo").unwrap().len(), 2);
        assert!(api.refreshes.lock().unwrap().is_empty());
        inventory.clear();
    }

    #[tokio::test]
    async fn list_reads_saved_inventory_without_discovery() {
        let api = Arc::new(MockWorktreeApi {
            calls: Mutex::new(Vec::new()),
            refreshes: Mutex::new(Vec::new()),
            rows: Mutex::new(Vec::new()),
            fail: AtomicBool::new(false),
            gate: None,
            refresh_gate: None,
            append_feature: false,
        });
        let inventory = create_worktree_inventory(ServerScope::local(), Arc::clone(&api), |_, _| {});
        let _ = inventory.list("/opened").await;
        assert_eq!(*api.calls.lock().unwrap(), vec!["/opened"]);
        assert!(api.refreshes.lock().unwrap().is_empty());
        inventory.clear();
    }

    #[tokio::test]
    async fn a_failed_list_is_not_cached_and_never_rejects_the_caller() {
        let api = Arc::new(MockWorktreeApi {
            calls: Mutex::new(Vec::new()),
            refreshes: Mutex::new(Vec::new()),
            rows: Mutex::new(Vec::new()),
            fail: AtomicBool::new(true),
            gate: None,
            refresh_gate: None,
            append_feature: false,
        });
        let inventory = create_worktree_inventory(ServerScope::local(), Arc::clone(&api), |_, _| {});
        assert_eq!(inventory.list("/repo").await, None);
        assert_eq!(inventory.cached("/repo"), None);

        api.fail.store(false, Ordering::SeqCst);
        assert_eq!(inventory.list("/repo").await, Some(vec![wt("/repo", None)]));
        assert_eq!(*api.calls.lock().unwrap(), vec!["/repo", "/repo"]);
        inventory.clear();
    }

    #[test]
    fn keys_are_partitioned_by_server_and_use_opaque_project_ids() {
        let remote = ServerScope::make("https://remote.example");
        assert_ne!(
            worktree_inventory_key(&ServerScope::local(), "project"),
            worktree_inventory_key(&ServerScope::local(), "project/")
        );
        assert_ne!(
            worktree_inventory_key(&ServerScope::local(), "/repo"),
            worktree_inventory_key(&remote, "/repo")
        );
    }

    #[tokio::test]
    async fn refresh_discovers_without_changing_cached_inventory_until_next_list() {
        let refresh_gate = Arc::new(Notify::new());
        let api = Arc::new(MockWorktreeApi {
            calls: Mutex::new(Vec::new()),
            refreshes: Mutex::new(Vec::new()),
            rows: Mutex::new(vec![wt("/repo", None)]),
            fail: AtomicBool::new(false),
            gate: None,
            refresh_gate: Some(Arc::clone(&refresh_gate)),
            append_feature: false,
        });
        let inventory = Arc::new(create_worktree_inventory(
            ServerScope::local(),
            Arc::clone(&api),
            |_, _| {},
        ));
        assert_eq!(
            inventory.list("project").await,
            Some(vec![wt("/repo", None)])
        );

        let inv = Arc::clone(&inventory);
        let pending = tokio::spawn(async move { inv.refresh("project").await });
        while api.refreshes.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        api.rows.lock().unwrap().push(wt("/external", None));
        assert_eq!(inventory.cached("project"), Some(vec![wt("/repo", None)]));

        refresh_gate.notify_waiters();
        pending.await.unwrap();
        assert_eq!(*api.calls.lock().unwrap(), vec!["project"]);
        assert_eq!(*api.refreshes.lock().unwrap(), vec!["project"]);
        assert_eq!(
            inventory.list("project").await,
            Some(vec![wt("/repo", None), wt("/external", None)])
        );
        inventory.clear();
    }

    #[test]
    fn with_worktree_inventory_derives_workspace_list_and_survives_metadata_updates() {
        let metadata = CurrentProject {
            id: "project".to_string(),
            canonical: "/repo".to_string(),
            name: Some("Before".to_string()),
            vcs: None,
            time: Some(ProjectTime {
                created: 1.0,
                updated: 1.0,
                active: Some(1.0),
                initialized: None,
            }),
            sandboxes: Vec::new(),
            extra: Default::default(),
        };

        let worktrees = vec![
            wt("/repo/", None),
            wt("/repo/feature", Some("git")),
            wt("/elsewhere", None),
        ];
        let normalized = normalize_project_info(ProjectInfoInput::Current(metadata.clone()));
        let derived = with_worktree_inventory(&normalized, Some(&worktrees));
        assert_eq!(derived.worktree, "/repo");
        assert_eq!(derived.sandboxes, vec!["/repo/feature", "/elsewhere"]);
        assert_eq!(derived.worktrees, worktrees);

        assert_eq!(with_worktree_inventory(&normalized, None), normalized);

        let cached = vec![wt("/repo", None), wt("/repo/feature", Some("git"))];
        let mut stale = with_worktree_inventory(&normalized, Some(&cached));
        stale.worktree = "/old-repo".to_string();

        let mut next_meta = metadata;
        next_meta.name = Some("After".to_string());
        let updated = update_project_info(&stale, next_meta);
        assert_eq!(updated.worktree, "/repo");
        assert_eq!(updated.worktrees, cached);

        let final_proj = with_worktree_inventory(&updated, Some(&cached));
        assert_eq!(final_proj.name.as_deref(), Some("After"));
        assert_eq!(final_proj.sandboxes, vec!["/repo/feature"]);
    }
}
