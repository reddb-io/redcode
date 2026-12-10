//! 1:1 port of `packages/app/src/workspaces/create.ts`.

use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationProject {
    pub id: String,
    pub directory: String,
    pub canonical: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationInfo {
    pub directory: String,
    pub project: LocationProject,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCreateParams {
    #[serde(rename = "projectID")]
    pub project_id: String,
    pub from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeCreateResult {
    pub directory: String,
}

pub trait WorktreeCreateApi: Send + Sync {
    type Error: Send;

    fn get_location(
        &self,
        directory: &str,
    ) -> impl Future<Output = Result<LocationInfo, Self::Error>> + Send;

    fn create_worktree(
        &self,
        params: WorktreeCreateParams,
    ) -> impl Future<Output = Result<WorktreeCreateResult, Self::Error>> + Send;
}

pub trait WorktreeLocationData: Send + Sync {
    type Error: Send;

    fn sync_info(
        &self,
        directory: &str,
    ) -> impl Future<Output = Result<LocationInfo, Self::Error>> + Send;
}

pub struct CreateWorktreeInput<'a, A, D> {
    pub api: &'a A,
    pub data: &'a D,
    pub directory: &'a str,
    pub project: Option<LocationProject>,
    pub branch: Option<String>,
}

pub async fn create_worktree<A, D, E>(input: CreateWorktreeInput<'_, A, D>) -> Result<String, E>
where
    A: WorktreeCreateApi<Error = E>,
    D: WorktreeLocationData<Error = E>,
{
    let project = match input.project {
        Some(project) => project,
        None => input.api.get_location(input.directory).await?.project,
    };

    let created = input
        .api
        .create_worktree(WorktreeCreateParams {
            project_id: project.id,
            from: project.canonical,
            branch: input.branch,
        })
        .await?;

    // Populate the client cache before the destination session mounts.
    input.data.sync_info(&created.directory).await?;

    Ok(created.directory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ApiError {
        reason: &'static str,
        status: u16,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum RecordedRequest {
        GetLocation(String),
        PostWorktree(WorktreeCreateParams),
    }

    struct MockServer {
        project: LocationProject,
        fail_status: Option<u16>,
        requests: Mutex<Vec<RecordedRequest>>,
    }

    impl WorktreeCreateApi for MockServer {
        type Error = ApiError;

        async fn get_location(&self, directory: &str) -> Result<LocationInfo, ApiError> {
            self.requests
                .lock()
                .unwrap()
                .push(RecordedRequest::GetLocation(directory.to_string()));
            if let Some(status) = self.fail_status {
                return Err(ApiError {
                    reason: "UnexpectedStatus",
                    status,
                });
            }
            Ok(LocationInfo {
                directory: directory.to_string(),
                project: self.project.clone(),
            })
        }

        async fn create_worktree(
            &self,
            params: WorktreeCreateParams,
        ) -> Result<WorktreeCreateResult, ApiError> {
            self.requests
                .lock()
                .unwrap()
                .push(RecordedRequest::PostWorktree(params));
            if let Some(status) = self.fail_status {
                return Err(ApiError {
                    reason: "UnexpectedStatus",
                    status,
                });
            }
            Ok(WorktreeCreateResult {
                directory: "/created".to_string(),
            })
        }
    }

    struct MockData {
        api: Arc<MockServer>,
        cache: Mutex<HashMap<String, LocationInfo>>,
    }

    impl MockData {
        fn info(&self, directory: &str) -> Option<LocationInfo> {
            self.cache.lock().unwrap().get(directory).cloned()
        }
    }

    impl WorktreeLocationData for MockData {
        type Error = ApiError;

        async fn sync_info(&self, directory: &str) -> Result<LocationInfo, ApiError> {
            if let Some(existing) = self.cache.lock().unwrap().get(directory).cloned() {
                return Ok(existing);
            }
            let fetched = self.api.get_location(directory).await?;
            self.cache
                .lock()
                .unwrap()
                .insert(directory.to_string(), fetched.clone());
            Ok(fetched)
        }
    }

    #[tokio::test]
    async fn uses_the_server_destination_and_clone_local_main_for_all_clone_layouts() {
        let cases = [
            ("clone", "/copies/repo", "/copies/repo", "/copies/repo"),
            (
                "clone subdirectory",
                "/copies/repo/packages/app",
                "/copies/repo",
                "/copies/repo",
            ),
            (
                "linked worktree subdirectory",
                "/linked/task/packages/app",
                "/linked/task",
                "/copies/repo",
            ),
            (
                "Windows clone",
                r"C:\copies\repo\packages\app",
                r"C:\copies\repo",
                r"C:\copies\repo",
            ),
        ];

        for (_name, directory, root, canonical) in cases {
            for cached in [true, false] {
                let project = LocationProject {
                    id: "proj_clone".to_string(),
                    directory: root.to_string(),
                    canonical: canonical.to_string(),
                };
                let api = Arc::new(MockServer {
                    project: project.clone(),
                    fail_status: None,
                    requests: Mutex::new(Vec::new()),
                });
                let data = MockData {
                    api: Arc::clone(&api),
                    cache: Mutex::new(HashMap::new()),
                };

                let created = create_worktree(CreateWorktreeInput {
                    api: api.as_ref(),
                    data: &data,
                    directory,
                    project: cached.then(|| project.clone()),
                    branch: Some("clone-only".to_string()),
                })
                .await
                .unwrap();

                assert_eq!(created, "/created");

                let reqs = api.requests.lock().unwrap().clone();
                let post = reqs.iter().find_map(|r| match r {
                    RecordedRequest::PostWorktree(p) => Some(p.clone()),
                    _ => None,
                });
                assert_eq!(
                    post,
                    Some(WorktreeCreateParams {
                        project_id: project.id.clone(),
                        from: canonical.to_string(),
                        branch: Some("clone-only".to_string()),
                    })
                );

                let gets: Vec<&str> = reqs
                    .iter()
                    .filter_map(|r| match r {
                        RecordedRequest::GetLocation(dir) => Some(dir.as_str()),
                        _ => None,
                    })
                    .collect();
                let expected_gets: Vec<&str> = if cached {
                    vec!["/created"]
                } else {
                    vec![directory, "/created"]
                };
                assert_eq!(gets, expected_gets);

                assert_eq!(
                    data.info("/created"),
                    Some(LocationInfo {
                        directory: "/created".to_string(),
                        project: project.clone(),
                    })
                );

                let count_before = api.requests.lock().unwrap().len();
                let _ = data.sync_info("/created").await.unwrap();
                assert_eq!(api.requests.lock().unwrap().len(), count_before);
            }
        }
    }

    #[tokio::test]
    async fn does_not_fall_back_to_a_shared_project_when_location_lookup_fails() {
        let project = LocationProject {
            id: "proj_clone".to_string(),
            directory: "/copies/repo".to_string(),
            canonical: "/copies/repo".to_string(),
        };
        let api = Arc::new(MockServer {
            project,
            fail_status: Some(503),
            requests: Mutex::new(Vec::new()),
        });
        let data = MockData {
            api: Arc::clone(&api),
            cache: Mutex::new(HashMap::new()),
        };

        let err = create_worktree(CreateWorktreeInput {
            api: api.as_ref(),
            data: &data,
            directory: "/copies/repo",
            project: None,
            branch: None,
        })
        .await
        .unwrap_err();

        assert_eq!(
            err,
            ApiError {
                reason: "UnexpectedStatus",
                status: 503,
            }
        );
        assert_eq!(
            *api.requests.lock().unwrap(),
            vec![RecordedRequest::GetLocation("/copies/repo".to_string())]
        );
    }
}
