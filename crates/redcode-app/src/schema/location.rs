//! 1:1 port of `packages/schema/src/location.ts`.

use crate::schema::project_id::ProjectID;
use crate::schema::schema::AbsolutePath;
use crate::schema::workspace_id::WorkspaceID;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub directory: AbsolutePath,
    #[serde(rename = "workspaceID", skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<WorkspaceID>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicRef {
    pub directory: AbsolutePath,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRef {
    pub id: ProjectID,
    pub directory: AbsolutePath,
    pub canonical: AbsolutePath,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub directory: AbsolutePath,
    #[serde(rename = "workspaceID", skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<WorkspaceID>,
    pub project: ProjectRef,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicInfo {
    pub directory: AbsolutePath,
    pub project: ProjectRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationResponse<T> {
    pub location: PublicRef,
    pub data: T,
}

pub fn response<T>(location: PublicRef, data: T) -> LocationResponse<T> {
    LocationResponse { location, data }
}
