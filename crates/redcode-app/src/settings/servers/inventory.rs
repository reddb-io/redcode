//! 1:1 port of `packages/app/src/settings/servers/inventory.ts`.

use crate::runtime::extension::servers::{ExtensionServer, ServerEntryState};
use crate::runtime::server::registry::{
    ServerConnection, ServerConnectionAny, ServerConnectionKey, server_name,
};
use crate::runtime::server::types::Project;
use crate::workspaces::path_key::path_key;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsProject {
    #[serde(flatten)]
    pub project: Project,
    pub expanded: bool,
}

pub struct SettingsProjectsInput<'a> {
    pub tracked: &'a [SettingsProject],
    pub closed: &'a [String],
    pub sync_projects: &'a [Project],
}

pub fn settings_projects(input: SettingsProjectsInput<'_>) -> Vec<SettingsProject> {
    let paths: HashSet<String> = input
        .tracked
        .iter()
        .map(|p| path_key(&p.project.worktree))
        .collect();
    let closed: HashSet<String> = input.closed.iter().map(|p| path_key(p)).collect();

    let mut result = input.tracked.to_vec();
    // Inventory reads must not allocate directory stores: async cache hydration can trigger an eviction/reload loop.
    for project in input.sync_projects {
        let key = path_key(&project.worktree);
        if !paths.contains(&key) && !closed.contains(&key) {
            result.push(SettingsProject {
                project: project.clone(),
                expanded: false,
            });
        }
    }
    result
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsServer {
    pub key: ServerConnectionKey,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<ServerConnectionAny>,
    /// The extension entry of a contributed server, e.g. SSH or WSL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ExtensionServer>,
}

pub fn settings_servers(
    connections: &[ServerConnectionAny],
    sources: &[ExtensionServer],
) -> Vec<SettingsServer> {
    let by_key: HashMap<&str, &ExtensionServer> =
        sources.iter().map(|item| (item.key.as_str(), item)).collect();
    let mut connected = HashSet::with_capacity(connections.len());
    let mut result = Vec::with_capacity(connections.len() + sources.len());

    for connection in connections {
        let key = ServerConnection::key(connection);
        connected.insert(key.as_str().to_string());
        let source = by_key.get(key.as_str()).copied();

        let name = if let Some(src) = source {
            src.entry.name.clone()
        } else {
            let derived = server_name(Some(connection), false);
            if derived.is_empty() {
                key.as_str().to_string()
            } else {
                derived
            }
        };

        let live_connection = match source {
            Some(src) if src.entry.state != ServerEntryState::Ready => None,
            _ => Some(connection.clone()),
        };

        result.push(SettingsServer {
            key,
            name,
            connection: live_connection,
            source: source.cloned(),
        });
    }

    for item in sources {
        if !connected.contains(item.key.as_str()) {
            result.push(SettingsServer {
                key: ServerConnectionKey::make(item.key.clone()),
                name: item.entry.name.clone(),
                connection: None,
                source: Some(item.clone()),
            });
        }
    }

    result
}

/// A restored settings route must not be redirected against a partial list: contributed servers load asynchronously.
pub fn settings_servers_loaded(servers_hydrated: bool, extensions_ready: bool) -> bool {
    servers_hydrated && extensions_ready
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::extension::servers::ServerEntry;
    use crate::runtime::server::persistence::ServerHttpBase;
    use crate::runtime::server::registry::ServerExtension;
    use crate::runtime::server::types::ProjectTime;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn ssh_source(state: ServerEntryState) -> ExtensionServer {
        ExtensionServer {
            key: "ssh:build".to_string(),
            extension: "ssh".to_string(),
            entry: ServerEntry {
                id: "build".to_string(),
                name: "Build server".to_string(),
                state,
                label: None,
                listed: None,
                http: None,
            },
        }
    }

    fn ssh_connection() -> ServerConnectionAny {
        ServerConnectionAny::Extension(ServerExtension {
            key: "ssh:build".to_string(),
            extension: "ssh".to_string(),
            state: "stopped".to_string(),
            connecting: false,
            authentication_required: false,
            managed: true,
            display_name: Some("Build server".to_string()),
            label: None,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4000".to_string(),
                password: Some("secret".to_string()),
            },
        })
    }

    #[test]
    fn settings_project_inventory_reads_metadata_without_acquiring_directory_stores() {
        let projects: Vec<Project> = (0..40)
            .map(|index| {
                let mut extra = BTreeMap::new();
                extra.insert("icon".to_string(), json!({ "color": "orange" }));
                extra.insert("commands".to_string(), json!({ "start": "bun install" }));
                Project {
                    id: format!("project-{index}"),
                    worktree: format!("/projects/{index}"),
                    name: Some(format!("Project {index}")),
                    vcs: None,
                    time: Some(ProjectTime {
                        created: 1.0,
                        updated: 1.0,
                        active: Some(1.0),
                        initialized: None,
                    }),
                    sandboxes: Vec::new(),
                    worktrees: Vec::new(),
                    extra,
                }
            })
            .collect();

        let mut tracked_project = projects[0].clone();
        tracked_project
            .extra
            .insert("icon".to_string(), json!({ "override": "local-icon" }));
        let tracked = SettingsProject {
            project: tracked_project,
            expanded: true,
        };

        let closed = vec![projects[1].worktree.clone()];
        let inventory = settings_projects(SettingsProjectsInput {
            tracked: std::slice::from_ref(&tracked),
            closed: &closed,
            sync_projects: &projects,
        });

        assert_eq!(inventory.len(), 39);
        assert_eq!(inventory[0], tracked);
        assert!(!inventory.iter().any(|p| p.project.id == projects[1].id));
        assert_eq!(
            inventory[1],
            SettingsProject {
                project: projects[2].clone(),
                expanded: false,
            }
        );
        assert_eq!(
            inventory[38],
            SettingsProject {
                project: projects[39].clone(),
                expanded: false,
            }
        );
    }

    #[test]
    fn includes_contributed_servers_before_they_connect() {
        let ssh = ssh_source(ServerEntryState::Stopped);
        assert_eq!(
            settings_servers(&[], std::slice::from_ref(&ssh)),
            vec![SettingsServer {
                key: ServerConnectionKey::make("ssh:build"),
                name: "Build server".to_string(),
                connection: None,
                source: Some(ssh),
            }]
        );
    }

    #[test]
    fn joins_a_ready_contributed_server_to_its_live_connection_and_withholds_it_while_disconnected()
    {
        let connection = ssh_connection();
        let ssh = ssh_source(ServerEntryState::Stopped);
        let ready = ssh_source(ServerEntryState::Ready);

        assert_eq!(
            settings_servers(std::slice::from_ref(&connection), std::slice::from_ref(&ready)),
            vec![SettingsServer {
                key: ServerConnectionKey::make("ssh:build"),
                name: "Build server".to_string(),
                connection: Some(connection.clone()),
                source: Some(ready),
            }]
        );

        let disconnected = settings_servers(&[connection], &[ssh]);
        assert_eq!(disconnected[0].connection, None);
    }
}
