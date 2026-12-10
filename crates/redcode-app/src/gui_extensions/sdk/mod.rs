//! Types-first declarations from `packages/gui-extensions/src/sdk/index.ts`.

pub use crate::runtime::server::types::FileNode;

pub trait Files {
    fn resolve(&self, path: &str) -> String;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live<T> {
    Active { value: T, generation: u64 },
    Pending,
    Inactive { reason: String },
}
