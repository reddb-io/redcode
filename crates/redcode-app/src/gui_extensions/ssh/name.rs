//! 1:1 port of `packages/gui-extensions/src/ssh/name.ts`.

use serde::{Deserialize, Serialize};

/// Where a contributed server stands, matching `ServerState` in `packages/gui-extensions/src/sdk/registries.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerState {
    Stopped,
    Starting,
    Auth,
    Ready,
    Failed,
    Incompatible,
}

/// SSH connection stage matching `SshStage` in `packages/gui-extensions/src/ssh/contract.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SshStage {
    Disconnected,
    Connecting,
    Checking,
    Downloading,
    Uploading,
    Starting,
    Ready,
    Authentication,
    Incompatible,
    Failed,
}

/// Subset of `SshConfig` needed by `ssh_name` (`Pick<SshConfig, "name" | "target">`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshNameConfig {
    pub name: String,
    pub target: String,
}

/// Subset of `SshItem` needed by `ssh_server_state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshServerItem {
    pub stage: SshStage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authenticating_elsewhere: Option<bool>,
}

pub fn ssh_hostname(target: &str) -> String {
    // Accepted SSH targets end with a hostname or user@hostname, never a remote
    // command. Strip shell quoting for display only; keep the saved target intact.
    let last = target.split_whitespace().next_back().unwrap_or("");
    let cleaned: String = last
        .chars()
        .filter(|&c| !matches!(c, '"' | '\'' | '\\'))
        .collect();
    cleaned.rsplit('@').next().unwrap_or("").to_owned()
}

pub fn ssh_name(config: &SshNameConfig) -> String {
    if !config.name.is_empty() {
        config.name.clone()
    } else {
        ssh_hostname(&config.target)
    }
}

pub fn is_ssh_connecting(stage: SshStage) -> bool {
    matches!(
        stage,
        SshStage::Connecting
            | SshStage::Checking
            | SshStage::Downloading
            | SshStage::Uploading
            | SshStage::Starting
    )
}

/// Another window answering the challenge reads as connecting here, not as a prompt of its own.
pub fn ssh_server_state(item: &SshServerItem) -> ServerState {
    if is_ssh_connecting(item.stage) || item.authenticating_elsewhere == Some(true) {
        return ServerState::Starting;
    }

    match item.stage {
        SshStage::Authentication => ServerState::Auth,
        SshStage::Ready => ServerState::Ready,
        SshStage::Failed => ServerState::Failed,
        SshStage::Incompatible => ServerState::Incompatible,
        _ => ServerState::Stopped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_hostname_extracts_display_host_from_targets() {
        assert_eq!(ssh_hostname("prod.example.com"), "prod.example.com");
        assert_eq!(ssh_hostname("user@prod.example.com"), "prod.example.com");
        assert_eq!(
            ssh_hostname("  ssh -p 2222 -i ~/.ssh/id_ed25519 alice@dev.internal  "),
            "dev.internal"
        );
        assert_eq!(
            ssh_hostname("ssh -l ops 'bob'@'quoted.host'"),
            "quoted.host"
        );
        assert_eq!(
            ssh_hostname("ssh \"alice@escaped\\.host\""),
            "escaped.host"
        );
        assert_eq!(ssh_hostname("user@"), "");
        assert_eq!(ssh_hostname("   "), "");
        assert_eq!(ssh_hostname(""), "");
    }

    #[test]
    fn ssh_name_prefers_configured_name_and_falls_back_to_hostname() {
        assert_eq!(
            ssh_name(&SshNameConfig {
                name: "Production".to_owned(),
                target: "ssh deploy@10.0.0.4".to_owned(),
            }),
            "Production"
        );
        assert_eq!(
            ssh_name(&SshNameConfig {
                name: String::new(),
                target: "ssh -p 2200 deploy@10.0.0.4".to_owned(),
            }),
            "10.0.0.4"
        );
    }

    #[test]
    fn is_ssh_connecting_matches_every_progress_stage() {
        for stage in [
            SshStage::Connecting,
            SshStage::Checking,
            SshStage::Downloading,
            SshStage::Uploading,
            SshStage::Starting,
        ] {
            assert!(is_ssh_connecting(stage), "expected connecting for {stage:?}");
        }

        for stage in [
            SshStage::Disconnected,
            SshStage::Ready,
            SshStage::Authentication,
            SshStage::Incompatible,
            SshStage::Failed,
        ] {
            assert!(
                !is_ssh_connecting(stage),
                "expected not connecting for {stage:?}"
            );
        }
    }

    #[test]
    fn ssh_server_state_maps_stages_and_authenticating_elsewhere() {
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Connecting,
                authenticating_elsewhere: None,
            }),
            ServerState::Starting
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Authentication,
                authenticating_elsewhere: Some(true),
            }),
            ServerState::Starting
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Authentication,
                authenticating_elsewhere: Some(false),
            }),
            ServerState::Auth
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Authentication,
                authenticating_elsewhere: None,
            }),
            ServerState::Auth
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Ready,
                authenticating_elsewhere: None,
            }),
            ServerState::Ready
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Failed,
                authenticating_elsewhere: None,
            }),
            ServerState::Failed
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Incompatible,
                authenticating_elsewhere: None,
            }),
            ServerState::Incompatible
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Disconnected,
                authenticating_elsewhere: None,
            }),
            ServerState::Stopped
        );
        assert_eq!(
            ssh_server_state(&SshServerItem {
                stage: SshStage::Disconnected,
                authenticating_elsewhere: Some(true),
            }),
            ServerState::Starting
        );
    }
}
