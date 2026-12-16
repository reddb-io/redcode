# Redcode Desktop (Rust / GPUI)

Native GPU-accelerated desktop client for Redcode powered by `@reddb-io/design-system` (see the [pinned GPUI release](design-system.manifest.json)) and `crates/redcode-client`.

## Architecture

- **Engine daemon:** Connects to an existing `redcode serve --service` (`~/.red/code/service.json`, default `http://127.0.0.1:35555`) or any remote Redcode server over LAN/VPN (`--url` or `REDCODE_URL`).
- **Live updates:** Subscribes to `GET /api/event` (SSE) on a background Tokio runtime and updates threads, session diffs, pending permissions/forms/checkpoints, workers, and harnesses without blocking the GPUI render thread.
- **Included surfaces:**
  - **Threads (Timeline, Changes & Terminal):** Project-grouped session sidebar (`+ Session` & `+ PR Review`), Markdown + `CodeBlock` + automatic `ReviewReport` card rendering, native `Diff` view (`GET /api/session/:id/diff`), integrated **Terminal** (`data::TerminalSession` over `/api/shell` with live output streaming & kill), interactive docks for **Permission** (`Approve` / `Always allow` / `Deny`), **Checkpoint** (`checklist`, `files`, optional note, `Approve` / `Request changes` / `Reject`), and **Decision / `ask_form`** (`string` options with `★` recommended markers, `boolean`, `number`/`integer`, `multiselect`, `external` URLs, `Submit` / `Cancel`), plus live `InputState` composer (`Ctrl+Enter` to send, `Esc` to interrupt).
  - **Command Palette (`Ctrl+K` / `Cmd+K`):** Native DS `CommandPalette` with fuzzy search across pages, thread tabs, sessions, theme toggle, and daemon controls.
  - **Workers & K8s:** Live fleet status (`online`, `Reverse tunnel` badges, latency), concurrent batches list, and one-click generator for `redcode workers connect --standalone` K8s/NAT tunnel invitations.
  - **Agent runs** show provider status for Claude, Codex, ACP and Antigravity. Each run keeps its own draft. Queued input and steering respect the capabilities of the selected agent.
  - **Goals** show live progress and the turn budget for the selected conversation. Start a goal from the inspector or with `/goal`. Pause, resume or remove it in the inspector.
  - **Server & Appearance:** Local daemon discovery (`:35555`), one-click **Start Local Daemon** (`redcode serve --service`), custom remote URL + password, Light/Dark scheme toggle, and live global **Density** (`Tiny | Compact | Comfortable | Spacious`) and **Motion** (`Calm | Tactile | Expressive | Playful`) controls from `@reddb-io/design-system`.

### Project and worker operations

In **Agents → Project Envs**, create a Commands or Compose recipe, or edit the current revision. Enter Vault names for bindings. Saving and running are separate actions. Stop active environments before editing a recipe.

In **Git Worktrees**, inspect a clean managed checkout to archive the reviewed commit. **Restore** creates a new checkout from an archive and runs project setup. The archived reference remains available.

In **Workers & Batches**, open **Memory** on a worker to view process RSS, sample a process or capture the runtime. Cancel pending or running captures, download completed files to Downloads and delete finished captures. **Server memory** returns to the coordinator.

## Running locally

```powershell
# 1. Start the Redcode daemon (if not already running)
redcode serve --service

# 2. Launch the native GPUI desktop client
cargo run -p redcode-desktop-gpui --bin redcode-desktop

# Or connect to a remote server
cargo run -p redcode-desktop-gpui --bin redcode-desktop -- --url http://192.168.1.10:35555
```

## Compact release and Windows measurements

Run these commands at the repository root. The workspace release profile optimizes for size and strips symbols. Set `CARGO_TARGET_DIR` to an empty output directory to preserve an earlier build.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP "redcode-native-build"
cargo build --locked --release -p redcode-desktop-gpui --bin redcode-desktop
$current = Join-Path $env:CARGO_TARGET_DIR "release\redcode-desktop.exe"
python apps/desktop-gpui/scripts/bench-windows.py $previous $current --runs 5 --out comparison.json
```

Set `$previous` to the path of an earlier GPUI executable or omit that argument for a single build. The Python script needs Python 3.10 or newer, pywin32 and psutil. It uses a private desktop, disposable preferences and an HTTP server on loopback. The first sample of each build warms the caches. The script alternates subsequent samples and writes hashes, request paths, timings and process counters to JSON. Use `--delay-ms 20` to simulate 20 ms of server time per response. Add `--resume` to continue an interrupted comparison using the same runner version, delay and binary hashes.

## Verification

```powershell
cargo test --workspace --offline
cargo clippy --workspace --offline --all-targets
```
