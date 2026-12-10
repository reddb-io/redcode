//! 1:1 port of `packages/app/src/servers/registry/controller.ts`.

use crate::runtime::server::health::ServerHealth;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny, ServerConnectionKey};
use std::collections::HashMap;

fn health_rank(value: Option<&ServerHealth>) -> u8 {
    match value {
        Some(health) if health.healthy => 0,
        Some(_) => 2,
        None => 1,
    }
}

pub fn sort_server_connections(
    servers: &[ServerConnectionAny],
    health: &HashMap<String, ServerHealth>,
) -> Vec<ServerConnectionAny> {
    let mut indexed: Vec<(usize, &ServerConnectionAny)> = servers.iter().enumerate().collect();
    indexed.sort_by(|(idx_a, a), (idx_b, b)| {
        let rank_a = health_rank(health.get(ServerConnection::key(a).as_str()));
        let rank_b = health_rank(health.get(ServerConnection::key(b).as_str()));
        rank_a.cmp(&rank_b).then_with(|| idx_a.cmp(idx_b))
    });
    indexed.into_iter().map(|(_, item)| item.clone()).collect()
}

pub struct ServerActionsController {
    pub servers: Vec<ServerConnectionAny>,
    pub visible_count: usize,
    pub hidden_keys: Vec<ServerConnectionKey>,
}

impl ServerActionsController {
    pub fn can_hide(&self, key: &ServerConnectionKey) -> bool {
        if self.visible_count <= 1 {
            return false;
        }
        self.servers
            .iter()
            .find(|item| &ServerConnection::key(item) == key)
            .is_some_and(ServerConnection::builtin)
    }

    pub fn is_hidden(&self, key: &ServerConnectionKey) -> bool {
        self.hidden_keys.contains(key)
    }
}

pub struct ServerCollectionController {
    pub items: Vec<ServerConnectionAny>,
    pub health: HashMap<String, ServerHealth>,
    pub actions: ServerActionsController,
}

impl ServerCollectionController {
    pub fn sorted_items(&self) -> Vec<ServerConnectionAny> {
        sort_server_connections(&self.items, &self.health)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};

    fn http_server(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: url.to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    #[test]
    fn orders_by_health_and_preserves_insertion_ordering() {
        let first = http_server("http://first");
        let offline = http_server("http://offline");
        let unknown = http_server("http://unknown");

        let mut health = HashMap::new();
        health.insert(
            ServerConnection::key(&first).as_str().to_string(),
            ServerHealth {
                healthy: true,
                ..Default::default()
            },
        );
        health.insert(
            ServerConnection::key(&offline).as_str().to_string(),
            ServerHealth {
                healthy: false,
                ..Default::default()
            },
        );

        let result = sort_server_connections(
            &[first.clone(), offline.clone(), unknown.clone()],
            &health,
        );
        assert_eq!(result, vec![first, unknown, offline]);
    }
}
