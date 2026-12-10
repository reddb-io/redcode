//! 1:1 port of `packages/app/src/runtime/polyfills.ts`.
//!
//! In JavaScript (Safari < 17.4 / < 18.2), this module side-effect-imports `Map.groupBy`,
//! `Promise.withResolvers`, and `Promise.try`. In Rust, grouping (`HashMap`/`BTreeMap`),
//! one-shot channels (`tokio::sync::oneshot`), and fallible closures (`Result`) are built in.

/// Ensures runtime polyfills are initialized (no-op in native Rust).
pub fn install_polyfills() {}
