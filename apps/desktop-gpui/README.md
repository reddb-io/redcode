# Redcode Desktop (Rust / GPUI)

Native GPU-accelerated desktop client for Redcode powered by `@reddb-io/design-system` (`reddb-io-design-system-gpui` `v2026.12.22`) and `crates/redcode-client`.

## Architecture

- **Engine daemon:** Connects to an existing `redcode serve --service` (`~/.red/code/service.json`, default `http://127.0.0.1:35555`) or any remote Redcode server over LAN/VPN (`--url` or `REDCODE_URL`).
- **Live updates:** Subscribes to `GET /api/event` (SSE) on a background Tokio runtime and updates threads, pending permissions/checkpoints, workers, and harnesses without blocking the GPUI render thread.
- **Included surfaces (Phase 2):**
  - **Threads:** Project-grouped session sidebar, live timeline (`ChatMessage`, `ToolActivity`), native `ApprovalPrompt` docks for permissions & `checkpoint` cards, and interactive `InputState` composer (`Ctrl+Enter` to send, `Esc` to interrupt).
  - **Workers & K8s:** Live fleet status (`online`, `Reverse tunnel` badges, latency) + one-click generator for `redcode workers connect --standalone` K8s/NAT tunnel invitations.
  - **Harnesses (ACP):** Status of `claude`, `codex`, and `acp` providers and active delegated runs.
  - **Server Connection:** Local daemon discovery (`:35555`) or custom remote URL + password, plus Light/Dark scheme toggle.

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
```
