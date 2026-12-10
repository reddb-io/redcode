//! 1:1 port of `packages/schema/src/session-transfer.ts`.

use crate::schema::session;
use crate::schema::session_message;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Data {
    pub info: session::Info,
    pub messages: Vec<session_message::Info>,
}
