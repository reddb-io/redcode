//! Types-first declarations from `packages/gui-extensions/src/sdk/index.ts`.

pub trait Files {
    fn resolve(&self, path: &str) -> String;
}
