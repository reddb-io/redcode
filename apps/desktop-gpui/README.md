# Redcode Desktop (Rust / GPUI)

Native GPU-accelerated desktop client for Redcode powered by `@reddb-io/design-system` (`reddb-io-design-system-gpui` `v2026.12.22`) and `crates/redcode-client`.

## Architecture

- **Engine daemon:** Connects to an existing `redcode serve --service` (`~/.red/code/service.json`, default `http://127.0.0.1:35555`) or any remote Redcode server over LAN/VPN (`--url` or `REDCODE_URL`).
- **Live updates:** Subscribes to `GET /api/event` (SSE) on a background Tokio runtime and updates threads, session diffs, pending permissions/forms/checkpoints, workers, and harnesses without blocking the GPUI render thread.
- **Included surfaces:**
  - **Threads (Timeline, Changes & Terminal):** Project-grouped session sidebar (`+ Session` & `+ PR Review`), Markdown + `CodeBlock` + automatic `ReviewReport` card rendering, native `Diff` view (`GET /api/session/:id/diff`), integrated **Terminal** (`data::TerminalSession` over `/api/shell` with live output streaming & kill), interactive docks for **Permission** (`Approve` / `Always allow` / `Deny`), **Checkpoint** (`checklist`, `files`, optional note, `Approve` / `Request changes` / `Reject`), and **Decision / `ask_form`** (`string` options with `★` recommended markers, `boolean`, `number`/`integer`, `multiselect`, `external` URLs, `Submit` / `Cancel`), plus live `InputState` composer (`Ctrl+Enter` to send, `Esc` to interrupt).
  - **Command Palette (`Ctrl+K` / `Cmd+K`):** Native DS `CommandPalette` with fuzzy search across pages, thread tabs, sessions, theme toggle, and daemon controls.
  - **Workers & K8s:** Live fleet status (`online`, `Reverse tunnel` badges, latency), concurrent batches list, and one-click generator for `redcode workers connect --standalone` K8s/NAT tunnel invitations.
  - **Harnesses (ACP):** Status of `claude`, `codex`, and `acp` providers and active delegated runs.
  - **Server & Appearance:** Local daemon discovery (`:35555`), one-click **Start Local Daemon** (`redcode serve --service`), custom remote URL + password, Light/Dark scheme toggle, and live global **Density** (`Tiny | Compact | Comfortable | Spacious`) and **Motion** (`Calm | Tactile | Expressive | Playful`) controls from `@reddb-io/design-system v2026.12.22`.

## Running locally

```powershell
# 1. Start the Redcode daemon (if not already running)
redcode serve --service

# 2. Launch the native GPUI desktop client
cargo run -p redcode-desktop-gpui --bin redcode-desktop

# Or connect to a remote server
cargo run -p redcode-desktop-gpui --bin redcode-desktop -- --url http://192.168.1.10:35555
```

## Verification

```powershell
cargo test --workspace --offline
cargo clippy --workspace --offline --all-targets
```
