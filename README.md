<div align="center">

<img src="docs/hero.svg" alt="Redcode — terminal and desktop coding agent" width="100%" />

<p>
  <a href="https://www.npmjs.com/package/@reddb-io/redcode"><img src="https://img.shields.io/npm/v/%40reddb-io%2Fredcode?style=for-the-badge&label=npm&color=ff2056&labelColor=0d1117" alt="npm version"></a>
  <a href="https://github.com/reddb-io/redcode/actions/workflows/redcode.yml"><img src="https://img.shields.io/github/actions/workflow/status/reddb-io/redcode/redcode.yml?branch=main&style=for-the-badge&label=CI&labelColor=0d1117" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=for-the-badge&labelColor=0d1117" alt="License"></a>
</p>

<strong>Redcode is an open-source AI coding assistant and a fork of <a href="https://github.com/anomalyco/opencode">OpenCode</a>.</strong><br>
Open a project, describe the work and review the changes.

<p><a href="#desktop">Desktop</a> · <a href="#cli--tui">CLI</a> · <a href="#session-modes">Modes</a> · <a href="#features">Features</a> · <a href="#infrastructure">Servers & workers</a> · <a href="#console">Console</a></p>

</div>

## Get started

<img src="docs/sections/get-started.svg" alt="01: Get started — choose Desktop or the terminal" width="100%" />

Choose the interface you prefer. Both work with your project's files and the model provider you connect.

### Desktop

**The visual app:** conversations, sessions, subagents and Design review in one workspace.

On desktop, hold **Ctrl+Tab** to preview recently visited tabs. **Ctrl+Shift+Tab** cycles
backwards. Release Ctrl to open the selected conversation, or press **Esc** to cancel.
Use **Ctrl+Alt+Left/Right** on Windows to follow the tab strip instead. After reading a long
history, **Jump to latest** releases older pages. Scroll up to load them again.

In **Agent Command Center**, choose **Hide children** to fold a run. The parent still shows
the most urgent pending decision below it. Search or choose **Needs input** to reveal matching
children and their parents without changing which runs you folded.

Group the sidemenu **By attention** to see requests and ongoing work, or **By project** to browse
the project tree. **Delivery** beside the conversation follows its objective, agent lineage,
recorded task completion and verification, with access to change review.
Its **Resources** tab keeps PR references and explicitly linked Claude/Codex runs together;
**Skills** previews checkout instructions and loads a selected skill without starting execution.
**Hooks** reviews project lifecycle handlers and their approval; **Automations** schedules prompts
in the current conversation once, at an interval or by weekday and time zone, with pause,
manual execution and admission history.
**Monitors** inspects local observations and the native tasks of explicitly linked Claude/Codex
harnesses, preserving their reported identity and state. External runs can optionally expose a
bounded background wait tool, with its latest observation visible in the task inspector.
Choose **Dense**, **Compact** or **Comfortable** under **Settings → Appearance → Desktop density**.
Dense is the default on wider screens; the setting changes spacing and controls while keeping text sizes.
Under **Settings → Preferences → Conversation width**, choose a centered comfortable or wide column,
or use the full available width. Where the panel has room, session outputs stay beside the conversation.
[Session workspace](docs/agent-features.md#session-workspace).

On phones, the shared web workspace uses a header navigation menu and overlay sidemenus so the
conversation keeps the full screen width, with denser spacing and reading text from the design system.
Install it on your home screen through **Settings → Preferences → Install Redcode** or your browser's
install menu. **Settings → Preferences → HTTPS and mobile access** configures a relay connection and
generates a secure pairing QR code without manual certificate or reverse-proxy setup.
PWA installation requires HTTPS; a plain HTTP address on the local network remains a
browser shortcut. [Remote access and mobile installation](docs/remote-access.md#install-the-web-app-on-a-phone).

Open **Agents** in the siderail to follow sessions across hosts, answer requests in **Inbox**, inspect
**Hosts and resources**, or connect servers and manage their workers in **Servers & workers**. Host charts share a cursor and time window,
with thin CPU/RAM gauges and a bounded history collected while the view is open.
**Usage and costs** combines KPI trends, token distribution and daily charts by project,
with reported, estimated and unknown cost coverage. This workspace shows agent
metadata; opening a session loads its conversation. [Agents workspace](docs/agent-features.md#agents-workspace).

**Tasks** follows a session's shared objective, prerequisite acceptance and delegated contributions.
Tracked agents receive a versioned snapshot of that objective and its criteria. Inspect the version
each contribution used and the required results still awaiting acceptance before reconciling changes.
Inspect observed checks and overlapping changes, prepare a combined local Git candidate, then review
and explicitly apply it after the session has verified and accepted that exact candidate.

**Executors** starts native Redcode sessions by default, with installed Claude Code and Codex as
explicit alternatives on the selected host. **Servers & workers** guides remote connection, inspection and
worker registration. **Worktrees** can enable an existing checkout as a native batch slot on its own
server, without entering that server's password. Each checkout runs one batch task at a time;
parallel tasks require separate checkouts. Worktrees also creates isolated checkouts, reviews and
commits results, integrates a reviewed commit and archives/restores detached worktrees.
Configuration is available in the app; **Settings → Servers** links to each host's tools.
[External agents and worktree workflow](docs/external-harnesses.md).

**Project environments** saves tested setup recipes and runs preparation, services and validation on
the selected host. Recipes are shared by project, with separate execution state for each worktree.
Configure them in **Agents → Project environments**, `/environments` or `redcode environments`.
[Environment setup and lifecycle](docs/project-environments.md).

**Settings → Agent tools** configures optional Rift snapshots, browser control, terminal control and
computer use on the selected execution host. Installation and enablement are explicit; CLI and TUI
share those settings. [Capabilities and setup](docs/agent-tools.md).

The agent server uses **Code Mode** in every Desktop, web and CLI session: a compact tool
catalog and on-demand search help the agent find tools from connected MCP servers. Tool permissions
still apply. [Tool discovery](docs/agent-features.md#tool-discovery).

With mise installed, run:

```sh
mise use -g github:reddb-io/redcode@latest
redcode desktop
```

Or download a **full native archive** from [Releases](https://github.com/reddb-io/redcode/releases).
Open your project and use **Connect provider** to add a model.

Full desktop archives for Windows, macOS and Linux glibc ship **Rune** and **GPUI**.
Windows includes a [per-user Rust installer](apps/desktop-setup/README.md). Extract the complete
archive before starting `redcode desktop`. Rune opens by default.
Both clients use the Redcode service and keep separate window layouts. Rune is a preview.
GPUI still has Redcode-specific tools that have not moved to Rune yet.

| Command | Result |
| --- | --- |
| `redcode desktop --rune` | Open the Rust desktop built with Rune. |
| `redcode desktop --rune --path` | Check the Rune executable without starting it. |
| `redcode desktop --default rune` | Save the installed Rune client as the default. |
| `redcode desktop --native` | Open the GPUI beta. |
| `redcode desktop --default native` | Save the installed GPUI beta as the default. |
| `redcode desktop --refresh` | Install or repair Windows registration, or register the selected Linux launcher. |

A one-time flag takes precedence over `REDCODE_DESKTOP_ENGINE` and the saved preference.
Native archives never fall back to Electron. They leave an older Electron preference
intact for compatible installations. `--electron` remains available with a separate Electron build.
Developers can [build Rune](apps/desktop-rune/README.md) with `bun run build:rune` or build
GPUI with `cargo build --release -p redcode-desktop-gpui`. To use an external build, set
`REDCODE_DESKTOP_RUNE_APP` or `REDCODE_DESKTOP_NATIVE_APP` respectively.

Model providers require a saved connection or explicit configuration. Environment variables alone
do not activate or configure them. User-declared references such as `{env:MY_API_KEY}` remain
supported. [Provider configuration](docs/provider-configuration.md).

**Sign in with ChatGPT** loads models from the selected account and keeps a separate
cache for each saved connection. Desktop and TUI show catalog status and offer
**Update model list**, including diagnostics when an update fails.

<details>
<summary>See the Desktop / web workspace</summary>

<img src="docs/screenshots/workspace.png" alt="Redcode web workspace showing a demo planning conversation, session tabs and the composer" width="100%" />

_The web workspace shared with Desktop, with a demonstration conversation._

</details>

### CLI / TUI

**The terminal app:** the interactive coding conversation runs inside your terminal.

```sh
npm install -g @reddb-io/redcode
cd your-project
redcode
```

Inside the TUI, use `/connect` to add a model provider, then describe your task.
Use `/agent-tools` or `redcode tools` to configure the host's optional browser, terminal, desktop and
snapshot capabilities. [Agent tools](docs/agent-tools.md).
The npm package includes the coding engine and Design; Desktop uses the full distribution above.

Inside [Herdr](https://herdr.dev), Redcode reports activity and pending approvals or questions for
the selected session and its subagents. Herdr can restore that session after restarting; no OpenCode
plugin is required. [Herdr integration](docs/clients.md#herdr).

Use `redcode stats --cost --models` to inspect costs and token usage. Estimates, incomplete subtotals
and records without cost provenance are marked in the report. [Statistics](docs/clients.md#cli).

Use `redcode session archive <session-id>` to archive finished work and
`redcode session archive <session-id> --restore` to restore it without starting execution.
`redcode session list --archived only` lists archived sessions. The TUI session picker and
Desktop Home expose the same actions.

Older configuration, display preferences, themes and SQLite history require explicit conversion.
`redcode migrate inspect <source> --kind config --json` inspects without printing file values;
`redcode migrate convert <source> --kind config --output <new-file>` writes a new file and preserves
the source. Use `history`, `theme` or `display` for the other formats.
[Conversion and runtime contracts](docs/consolidation.md).

[Installation and platforms](docs/installation.md) · [Client commands and history imports](docs/clients.md)

## Session modes

<img src="docs/sections/session-modes.svg" alt="02: Session modes — choose the agent's job" width="100%" />

A mode defines what the agent does in your conversation.

<table>
<tr>
<td width="50%">
<a id="build"></a>
<img src="docs/features/build.svg" alt="Build mode" width="100%" />
<p><strong>Build</strong> edits files, runs commands and implements the task.</p>
</td>
<td width="50%">
<a id="plan"></a>
<img src="docs/features/plan.svg" alt="Plan mode" width="100%" />
<p><strong>Plan</strong> explores the project and writes a plan before implementation.</p>
</td>
</tr>
<tr>
<td width="50%">
<a id="design"></a>
<img src="docs/features/design.svg" alt="Design mode" width="100%" />
<p><strong>Design</strong> creates a prototype for you to review before changing product code.</p>
</td>
<td width="50%">
<a id="question"></a>
<img src="docs/features/question.svg" alt="Question mode" width="100%" />
<p><strong>Question</strong> investigates the codebase using read-only tools.</p>
</td>
</tr>
</table>

In the TUI, `Tab` cycles modes and `Shift+Tab` goes back. [Mode details](docs/agent-features.md#modes).

---

## Features

<img src="docs/sections/features.svg" alt="03: Features — explore individual capabilities" width="100%" />

Expand a feature to learn where it runs and how to use it.

<a id="vault"></a>
<a id="secrets-and-safeguards"></a>

<details open>
<summary><strong>Vault</strong> — project secrets through references</summary>

<img src="docs/features/vault.svg" alt="Per-project secret vault" width="100%" />

**Session engine · CLI/TUI management.** The model uses references such as `{vault:github-token}`;
tools resolve the value when needed and redact known secrets from output. Secrets belong to the project.
Use `/vault` or `redcode vault`. [Behavior and storage](docs/agent-features.md#vault).

</details>

<a id="goal"></a>
<a id="autonomy-and-monitoring"></a>

<details>
<summary><strong>Goal</strong> — keep working toward a verified outcome</summary>

<img src="docs/features/goal.svg" alt="Autonomous goals with completion criteria" width="100%" />

**Session engine · Desktop and TUI.** `/goal` pursues an outcome across steps with verification gates and
stopping conditions. Use `/goal pause`, `/goal resume` or `/goal drop` to control it.
[Goal contract](docs/agent-features.md#goal).

</details>

<a id="prototyping-and-review"></a>
<a id="design-mode"></a>
<a id="prototyping-and-integrations"></a>

<details>
<summary><strong>Prototyping and review</strong> — review a prototype beside your conversation</summary>

<img src="docs/features/design-flow.svg" alt="Design workflow: describe, prototype, review, plan and build" width="100%" />

**Design mode · Desktop/browser review.** Design web pages, mobile screens, slides or static
creatives using the project's design system. Annotate elements, compare revisions and send queued
feedback with **Send to Agent**. Mobile frames, slides and creative canvases support zoom, fit and
optional pan, keeping notes attached to their elements. **Design assessment** reviews the selected revision with your S1;
optional image analysis adds rendered captures. Creative canvases export PNG and PDF; slides export
PDF. Approval records decisions for Plan and Build.

**Creator mode · Functional artifacts.** Create interactive 3D, visualizations, simulations and
media with verified previews, files or installed project components. Author Redcode plugins, skills
and MCP servers with explicit extension contracts and installation instructions. Designer owns the product
experience; Creator owns the working artifact. Both can define versioned delivery contracts and
hand off the same document in the same conversation, preserving files, feedback and revisions.
Creator edits the artifact workspace; Build owns product implementation. In **Creator components**,
use **Create with Creator** to describe a visual component or server plugin using the conversation's
selected model. Preview visual revisions before installation, or review, install and test server plugins
before activation, from the same panel. [Contracts and handoff](docs/creator-designer.md).

<img src="docs/features/design-review.svg" alt="Standalone Design review with annotation pins and queued feedback" width="100%" />

Desktop embeds the review beside the chat. Standalone browser review includes its conversation panel.
[Complete workflow](docs/agent-features.md#design-mode).

</details>

<a id="s1--s2-dual-reasoning"></a>

<details>
<summary><strong>S1 · S2 dual reasoning</strong> — optional feedback from a second model</summary>

<img src="docs/features/intelligence.svg" alt="S1 and S2 dual reasoning" width="100%" />

**Session engine · Desktop and TUI controls.** S2 does the work; optional S1 evaluates candidates and provides feedback.
Configure under **Settings → Models** or with `/dual`, and inspect with `/intelligence`. Coding studies have not demonstrated an accuracy
or speed gain. [Roles](docs/system-one.md) · [Measurements](docs/evaluations/reasoning-0.71.3-2026-10-02.md).

</details>

<a id="monitors"></a>

<details>
<summary><strong>Monitors</strong> — watch files, processes and HTTP endpoints</summary>

<img src="docs/features/monitors.svg" alt="Session background monitors" width="100%" />

**Session engine · TUI controls.** Observes HTTP endpoints, files or processes while the session works.
Completion can wake the agent while respecting newer instructions and paused goals. `/monitors` shows
the observations. [Monitor behavior](docs/agent-features.md#monitors).

</details>

<a id="compaction"></a>
<a id="context-and-sessions"></a>

<details>
<summary><strong>Compaction</strong> — retain key decisions as context grows</summary>

<img src="docs/features/compaction.svg" alt="Focused compaction with preserved anchors" width="100%" />

**Session engine.** TUI `/compact` accepts a focus and retains important messages and decisions.
Summaries use the vault's redaction; `/restricted` manages restricted content.
Git sessions also retain the active worktree's branch and changed-file counts; outside Git, nothing is added.
Summary compaction can use a separately configured model; an explicit S2 transformations model takes priority.
[Compaction details](docs/agent-features.md#compaction).

</details>

<a id="worktrees-and-the-background-service"></a>

<details>
<summary><strong>Worktrees and the background service</strong> — separate checkouts and retain sessions</summary>

<img src="docs/features/worktrees.svg" alt="Git worktrees and the background agent service" width="100%" />

**CLI/TUI · agent server.** `redcode --tmp` starts in a temporary Git worktree; `/worktrees` or
`redcode worktrees` manages checkouts. New managed checkouts use `~/.red/worktrees/<repository>-<clone-hash>/<YYYY-MM-DD>-<name>` on the server host (UTC creation date). Existing worktrees keep their paths. Explicit directories and `--tmp` still take precedence. Run `redcode worktrees list --all` from any folder for a read-only inventory of local repositories, including older Git-linked checkouts. Add `--json` for machine-readable paths, activity timestamps and space estimates. The reclaimable estimate counts registered, clean, merged Git checkouts with no running or recently used session. It sums logical file sizes, skipping shared hard links. A partial measurement is marked with ≥. The background server retains sessions when the terminal closes.
Inspect it with `redcode service`. [Worktrees and service](docs/agent-features.md#worktrees-and-the-background-service).

Agents can also create, list and remove worktrees through their tools, subject to permissions.
Subagent completion and cancellation remain tracked when the server unloads a project's runtime.

Histories from OpenCode, Claude Code, Codex, Pi and oh-my-pi can be imported through Desktop or CLI.
Import preserves the source history. [Import commands](docs/clients.md#desktop).

</details>

<a id="stop-loss-and-loop-guard"></a>

<details>
<summary><strong>Stop-loss and loop guard</strong> — detect loops and spending without progress</summary>

<img src="docs/features/stop-loss.svg" alt="Stop-loss and loop guard" width="100%" />

**Session engine.** Detects repeated tool results and spending without progress. TUI `/budget` adds an
optional spend/token limit; no cost limit is imposed by default. [Session guards](docs/agent-features.md#stop-loss-and-loop-guard).

</details>

<a id="redrouter"></a>

<details>
<summary><strong>RedRouter</strong> — connect an optional model gateway</summary>

<img src="docs/features/router.svg" alt="RedRouter provider connections" width="100%" />

**Optional model provider · agent server.** Offers a key-scoped model catalog, automatic routing,
pinned offers and MCP tools. TUI `/connect` manages provider connections; `/dual` selects S2 and optional S1.
[Provider behavior](docs/agent-features.md#redrouter).

</details>

<a id="worker-pool"></a>

<details>
<summary><strong>Worker pool</strong> — dispatch work to connected Redcode servers</summary>

<img src="docs/features/workers.svg" alt="Redcode worker pool" width="100%" />

**CLI / Desktop / web · agent server.** Register execution machines, dispatch tasks and collect results
through **Agents → Servers & workers** or `redcode workers`. Each worker owns its checkout, sessions and
provider configuration. [Connect workers to a coordinator](#add-workers-to-the-coordinator).

In Rune and GPUI, open [Task Planner](docs/distributed-workers.md#task-planner) to have a connected
model split a goal across workers and adjust assignments as results arrive. Review the strategy
before dispatch and the combined Git diff before applying it. Offline planning is also available.

</details>

<a id="dictation"></a>

<details>
<summary><strong>Dictation</strong> — voice input for Desktop and the terminal</summary>

<img src="docs/features/voice.svg" alt="Structured voice dictation" width="100%" />

**Desktop / web / CLI / TUI.** Record with the composer microphone, or use `/voice` in the terminal
to open a local browser recorder. Choose your transcription provider, model and saved API-key
connection in **Voice settings**, `/voice-settings` in the TUI, or `redcode voice --setup`; an OpenAI-compatible local endpoint
can run without a key. Transcripts stay editable and never submit the composer. The separate
global F9 workflow in dit remains available, alongside the TUI's Unix structured-input socket.
[Voice input](docs/voice-input.md).

</details>

<a id="remote-execution"></a>

## Infrastructure

<img src="docs/sections/infrastructure.svg" alt="04: Infrastructure — servers execute, workers receive tasks, Console manages access" width="100%" />

Use these options for remote coding, distributed tasks or shared access.
For local terminal use, Redcode manages the agent server in the background automatically.

Desktop, CLI and browser are clients: they display conversations and let you control execution.
The **agent server** owns the sessions, project files, tools and provider connections on its machine.
That same server becomes a **coordinator** when you register workers with it. It can run your coding
session locally and dispatch independent batch tasks to registered checkouts on itself or other machines.
**Console** manages identities and access to these resources.

<a id="components"></a>

| Component        | Purpose                                                                       |
| ---------------- | ----------------------------------------------------------------------------- |
| **Clients**      | Desktop, CLI and browser connect to the machine where you want work to run.   |
| **Agent server** | Runs the agent and tools, and owns sessions and project files on its machine. |
| **Coordinator**  | An agent server that dispatches batches to its registered worker checkouts.   |
| **Workers**      | Agent servers that execute assigned tasks in their own checkouts.             |
| **Console**      | Administers accounts, organizations, authentication and resource access.      |

### Agent server

Your conversation executes on the server you connect to. To run an explicit server:

```sh
redcode serve --hostname 127.0.0.1 --port 4096
```

For a headless host, choose a `redcode-server-<target>` archive from [Releases](https://github.com/reddb-io/redcode/releases).
To access the CLI's managed background server from another device, run `redcode pair --remote`
on its host and open the one-time link.
First-time remote pairing lets you choose a self-hosted relay or the external hosted OpenTunnel
service. A configured relay is remembered by `redcode pair`; use
`redcode pair --remote --relay https://relay.example.org` for your own OpenTunnel-compatible endpoint.
The first remote setup asks you to accept trusted access to the host; headless setup requires `--yes`.
[Remote access setup](docs/remote-access.md).

### Remote coding over LAN or VPN

A laptop can control a stronger PC at home, which executes work itself or coordinates additional
workers. For offsite access, the connection follows this path:

**Your client → router VPN → agent server/coordinator → execution there or on its workers.**

1. Connect your router VPN so the PC's address and SSH service are reachable. On the same LAN,
   connect directly. The execution host must already have SSH available.
2. In Desktop, open **Agents → Servers & workers → Connect a server → Add server → Add SSH server**. Enter the host or SSH
   alias, such as `user@10.0.0.50`. Complete authentication in the dialog; Desktop manages server
   setup and forwarding. **Username, port and SSH key** provides optional connection fields;
   passwords and key passphrases are requested during authentication and are not saved.
3. Continue to **Check access** and choose **Check server**. Then choose a remote project or
   **Browse this machine** and select **Check project**. These checks verify access without running
   an agent. In **Use server**, choose **Code in this project on this machine** to open a session there.
4. Choose **Manage this server** to control its pool. In **Agents → Servers & workers**,
   register reachable workers and send a batch. To include execution on the coordinator in a batch,
   register an independent checkout on that machine as a worker too.

Worker addresses must be reachable **from the coordinator**. A tunnel on your laptop only connects
your client to the server; the server does not yet manage its own SSH tunnels to workers. Keep
Desktop running while its SSH forward is in use. Closing the client leaves remote sessions and the
coordinator running. Each machine owns its checkout; changes return as patches for review rather
than automatic repository synchronization.
[Remote connection guide](docs/remote-access.md#connect-desktop-over-your-lan-or-router-vpn).

<a id="add-workers-to-the-coordinator"></a>

### Workers

A **coordinator** is an agent server with registered workers. Workers run the same `redcode serve`
command, each with its own checkout and model configuration.

In Desktop connected to the coordinator:

1. Open **Agents → Servers & workers → Invite worker** and copy the invitation link or command
   to the worker. Run it there with Redcode installed, choose a checkout and supply the worker's
   reachable URL. The invitation expires after ten minutes and can be revoked. The coordinator
   verifies the connection before the worker appears in its list. Manual registration is also available.
   Tasks can require capability tags and CPU/RAM budgets. Unsatisfied requirements keep the task queued with a reason; native harness controls let you steer, queue instructions or interrupt assigned work.
2. Add independent tasks and send a batch.
   Search or filter tasks by status, then open **Execution details** to inspect the saved assignment
   and control its execution.
3. Collect and review the resulting patches.

[Worker setup and commands](docs/distributed-workers.md) · [Raspberry Pi prerequisites](docs/distributed-workers.md#raspberry-pi-prerequisites) · [Docker lab](docs/distributed-workers.md#docker-acceptance-lab)

<details>
<summary>See the architecture and current worker boundaries</summary>

<img src="docs/architecture.svg" alt="Desktop and CLI connect to an agent server; its coordinator dispatches to independent workers; Console optionally authorizes access" width="100%" />

Each checkout is one execution slot. Different slots run concurrently; tasks within one slot run sequentially.
The coordinator continues when Desktop closes and accepts one unfinished batch at a time.
Checkouts are not synchronized automatically; ambiguous tasks recover on the original worker.
Physical Raspberry Pi ARM64 execution still needs device acceptance.

The CLI worker registry, permanent coordinator pool and Console resource inventory are separate.
The Cloudflare `workerd` runtime profile is separate from Redcode's worker pool.
See the [worker guide](docs/distributed-workers.md) for setup, credentials and recovery.

Pairing grants trusted host access; enabling the HTTPS tunnel can restart the managed service.
See [remote access](docs/remote-access.md) for pairing and SSH setup.

Configure numeric execution reports in **Desktop → Settings → Usage reporting** for each coding server.
Signed webhooks and RedDB queues receive tokens, cache, S1/S2 usage, durations and session counters;
conversation content is excluded. [Usage reporting](docs/clients.md#usage-reporting).

</details>

### Console

The administration UI is a separate process from the coding server:

```sh
redcode console serve --port 35556
```

Open `http://127.0.0.1:35556`. First-run onboarding asks for the setup code printed in your terminal.
Use Console to manage infrastructure owners, organizations, workspace access and OIDC providers.

[Ownership and permissions](docs/console-infrastructure.md) · [Organization, owner and global authentication](docs/console-federation.md)

<details>
<summary>Console access scopes and implementation status</summary>

Infrastructure administrators manage servers, workers and resource grants. Organization owners/admins
manage their members and workspaces; organization roles do not grant infrastructure authority.
Console resource registration does not add workers to the coordinator's pool.

Configure a compatible OIDC provider in onboarding or settings: global, infrastructure-owner or
organization-specific. Login redirects to the selected provider; membership still follows invitation
and identity-linking rules. Local use requires no domain.

Delegated batches and dedicated container workspaces are supported. Prepare public Git checkouts,
set enforced resource limits and register isolated workers through **Agents → Isolated workspaces**.
Tenant-scoped interactive terminals, virtual machine isolation and full hosted SaaS services remain
incomplete. [Worker setup and isolation](docs/distributed-workers.md) · [Implementation status](docs/opencode-parity-ledger.json).

</details>

<a id="guides"></a>

## Documentation

<img src="docs/sections/guides.svg" alt="05: Documentation — choose your next task" width="100%" />

| Task                                          | Guide                                                                                                                                          |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Install Desktop, CLI or a headless host       | [Installation](docs/installation.md)                                                                                                           |
| Use commands or import conversation histories | [Clients](docs/clients.md)                                                                                                                     |
| Learn modes, Design and session features      | [Agent features](docs/agent-features.md)                                                                                                       |
| Connect from another computer                 | [Remote access](docs/remote-access.md)                                                                                                         |
| Add workers and collect their changes         | [Distributed workers](docs/distributed-workers.md)                                                                                             |
| Reuse a project's development setup           | [Project environments](docs/project-environments.md)                                                                                           |
| Manage resource ownership and access          | [Console infrastructure](docs/console-infrastructure.md)                                                                                       |
| Configure authentication                      | [Console federation](docs/console-federation.md)                                                                                               |
| Follow OpenCode adoption and remaining work   | [Adopted changes](docs/upstream-adoption.md) · [Migration notes](docs/migration-parity.md) · [Parity ledger](docs/opencode-parity-ledger.json) |

<a id="contributing"></a>

<details>
<summary>Contributing, development and releases</summary>

| Repository area           | Packages                                                   |
| ------------------------- | ---------------------------------------------------------- |
| **Agent runtime and API** | `core`, `server`, `protocol`, `schema`, `client`           |
| **Clients and Design**    | `cli`, `tui`, `app`, `desktop`, `design-app`, `session-ui` |
| **Distribution**          | `redcode`, `rpc-sidecar`                                   |

Internal `@opencode/*` names preserve the upstream architecture; development happens on `main`.
Use the Bun version in `package.json`, run `bun install`, then `bun run check`. Run tests from package
directories. Public API changes require `bun run generate` in `packages/client`.

SVG artwork comes from `bun script/readme/banners.ts`; edit the generator. Releases use Changesets
and the [Redcode workflow](https://github.com/reddb-io/redcode/actions/workflows/redcode.yml).
[Build and publishing guide](docs/ci-cd.md) · [Screenshot maintenance](docs/screenshots/README.md).

</details>

Redcode is licensed under MIT.
See [LICENSE](LICENSE) and [NOTICE](NOTICE).
