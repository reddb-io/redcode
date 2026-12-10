//! 1:1 port of `packages/schema/src/attention.ts`.

use crate::schema::form;
use crate::schema::location;
use crate::schema::permission;
use crate::schema::schema::AbsolutePath;
use crate::schema::session;
use serde::{Deserialize, Serialize};

/// Requests still owned by a live Session, without loading its transcript or booting a Location.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub session: session::Info,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkout: Option<AbsolutePath>,
    pub permissions: Vec<permission::Request>,
    pub forms: Vec<form::Info>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub data: Vec<Entry>,
    /// Cached Locations that could not be inspected; an incomplete inbox is not an empty inbox.
    pub unavailable: Vec<location::Ref>,
}
