//! 1:1 port of `packages/app/src/workspaces/path-key.ts`.

use crate::util::path::comparable_path;

/// Branded path key used for directory comparisons.
pub type PathKey = String;

pub fn path_key(path: &str) -> PathKey {
    comparable_path(path)
}
