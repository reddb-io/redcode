//! 1:1 port of `packages/app/src/workspaces/selection/policy.ts`.

use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectoryPickerKind {
    Native,
    Server,
}

pub fn directory_picker_kind(
    platform: PlatformKind,
    server: &ServerConnectionAny,
) -> DirectoryPickerKind {
    if platform == PlatformKind::Desktop && ServerConnection::local(Some(server)) {
        return DirectoryPickerKind::Native;
    }
    DirectoryPickerKind::Server
}
