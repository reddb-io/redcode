//! 1:1 port of `packages/schema/src/session-fork.ts`.

use crate::schema::session_message;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Boundary {
    Before {
        #[serde(rename = "messageID")]
        message_id: session_message::ID,
    },
    Through {
        #[serde(rename = "messageID")]
        message_id: session_message::ID,
    },
}
