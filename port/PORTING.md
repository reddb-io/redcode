# RedCode TypeScript -> Rust Porting Conventions (`crates/redcode-app`)

This crate is a 1:1 `rustify`-tracked port of `packages/app/src` (`@opencode/app`) and its workspace helper modules, consumed by `apps/desktop-gpui`.

## Core Rules
1. **Pure Logic First:** Port pure TypeScript helpers, data models, parsers, and state machines bottom-up (leaf modules first). Every exported function/type keeps identical semantics, edge cases, and user-visible strings.
2. **Error Handling:** Use `anyhow::Result<T>` for fallible I/O or boundary operations and typed domain `enum`s (`thiserror`/manual `Display`) for structured state-machine errors. Never panic on untrusted input.
3. **Async Runtime:** Use `tokio` (already in workspace). Pure synchronous state transitions stay synchronous (`fn`) and deterministic.
4. **Naming:** Mirror TypeScript file paths to Rust module paths (`kebab-case.ts` -> `snake_case.rs`). Convert `camelCase` functions/fields to `snake_case` (`#[serde(rename_all = "camelCase")]` on wire types) and record any renamed exports via `rustify done --map`.
5. **1:1 Tests:** Port every `*.test.ts` case one-for-one as a Rust `#[test]` inside the corresponding module (or `#[cfg(test)] mod tests`) with the same scenario and assertions.
6. **Design System Exclusivo (Zero Componentes Customizados & Zero Cores Hardcoded):** Toda a UI em `apps/desktop-gpui` (e qualquer tela/painel portado) MUST usar **exclusivamente** os componentes e tokens do nosso Design System (`reddb-io-design-system-gpui` — botões, inputs, selects, tabs, menus, dialogs, cards, badges, tooltips, tokens `Appearance`, `Palette`, `SeriesRole`, `WorkspaceColors`). **É proibido criar componentes de UI customizados** (sem reimplementar controles ou widgets na mão) e proibido hardcodar `rgb()`/`rgba()`. Se algum componente parecer ausente, consultar `vendor/design-system-gpui/rust/reddb-io-design-system-gpui` primeiro e alinhar antes de qualquer contorno.
7. **Verification Gate:** Every ported batch must pass:
   - `cargo test -p redcode-app --offline`
   - `cargo clippy --workspace --offline --all-targets -- -D warnings`
   - `rustify done <files> --test <tests>` and `rustify check`
8. **English-Only (No Translations / Non-English Locales):** RedCode Rust/GPUI ships strictly in English (`en`). All non-English locale files (`**/i18n/{am,ar,...,zht}.ts`) are excluded in `rustify.toml`; do not port translation loaders or non-English dictionaries — resolve UI copy directly from English (`en`) strings.
