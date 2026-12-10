//! 1:1 port of `packages/schema/src/session-metadata.ts`.

use serde_json::{Map, Value};

/// Host-supplied session annotations, durable and opaque to core. Keys are arbitrary; values must
/// be JSON-serializable. Children and forks inherit the parent's current metadata unless the
/// creator supplies its own.
pub type SessionMetadata = Map<String, Value>;
