# Desktop activity and Computer Use · 2026-12-15

## What ships in this preview

A fresh Rune profile starts on Redcode Home. The user can compare activity across periods, narrow sessions by model and status, inspect process and server resources and open Agents. A new session starts with the minimal composer. The [native dashboard](../../apps/desktop-rune/dashboard.rs) consumes read-only service data. It neither starts a run nor asks an agent to operate a device.

| Question | Source | Interpretation |
| --- | --- | --- |
| How busy was this project? | `GET /api/experimental/session/stats` with UTC bounds and project scope | Historical activity. The [period calculations](../../apps/shared/home_metrics.rs) also drive GPUI. |
| Which sessions need attention? | The current client's session list and status marks | Live session filters. These can differ from period totals. |
| Which process is using memory? | Desktop resident memory, `/api/resources`, `/api/system` | The desktop runs locally. The server and host can be remote. Never sum these values. The first CPU sample can be unavailable. |
| Where is work running? | `/api/workers`, `/api/performance`, `/api/harness` | Service-wide load and run bindings. A bound host does not prove a mouse move, a keystroke or even that a tool call is in progress. |

The [snapshot parser](../../apps/desktop-rune/insights.rs) projects responses into display values. Rune keeps a bounded history of 48 resource samples. The five-second resource cadence and thirty-second aggregate cadence are scoped to visible Home. Filters reuse the session list. No polling is needed to show the composer. The [smoke harness](../../apps/desktop-rune/home-smoke.ts) injects two example host bindings, including a closed run that must be excluded. The named workstation in the preview images is fictional.

### Session list compatibility

In the isolated service, activity initially reported one session while the recent list was empty. The pinned client sent `archived=false`. The [Redcode query schema](../../packages/protocol/src/groups/session.ts) accepts `exclude`, `include` and `only`. The [native patch](../../apps/desktop-rune/home.patch) now requests `exclude` for the recent index, project lists and mentions, and `only` for the archived inbox. The update payload still uses a boolean. The Home test checks the request, visible count and imported title against a real Redcode service.

## Upstream changes worth keeping

The [Redcode pin](../../apps/desktop-rune/upstream.json) selects [OpenCode f7c44e8](https://github.com/anomalyco/opencode/tree/f7c44e81db503f0a68ad1a530b29fcf7496e8f40/packages/desktop). A merge in the TypeScript client does not upgrade the Rust client. The following comparisons distinguish upstream behavior from the current native delivery.

**December 9–15, UTC.** The new Claude and Chrome behavior merged on December 12. Native selection copying merged on December 13. The keyboard layout fix merged on December 15 at 15:13 UTC, after the 15:00 UTC snapshot. The other merges below provide context for how those features work.

| Interaction | What changed behind the view | Redcode decision |
| --- | --- | --- |
| [OpenCode background browser access](https://github.com/anomalyco/opencode/pull/65969) | The TypeScript browser state machine reattaches eligible running sessions in open tabs when the client is connected and loaded. It respects existing ownership on another desktop. | Exercise the native Rust attachment and worker lifecycle separately. Keep owner, disconnect, reconnect and second-window tests. A status badge cannot implement this lifecycle. |
| [OpenCode copy selection](https://github.com/anomalyco/opencode/pull/70774) and [keyboard layouts](https://github.com/anomalyco/opencode/pull/71329) | The CEF engine reads the selection in the focused frame. Shortcut routing accounts for keyboard layout. The selection change is present in the pinned sources. The keyboard change landed after the pin. | Keep focus and clipboard logic native. Test an iframe and a non-US keyboard before advertising support. |
| [OpenCode session links](https://github.com/anomalyco/opencode/pull/67580) | Session messages and tool results supply relevant URLs and pull requests. Cached metadata powers suggestions on a new browser tab. | Use a searchable list and an explicit open action. Keep suggestions separate from granting access to a browser profile. |
| [T3 Code tool activity](https://github.com/pingdotgg/t3code/pull/18865) | The client recognizes the Computer Use REPL before a result arrives. It preserves readable action titles and app identity across activity views. | Map known calls into an activity timeline with a fallback for unknown tools. Keep the raw call ID for correlation. |
| [T3 Code Claude and Chrome](https://github.com/pingdotgg/t3code/pull/52256) | Chrome integration for a new Claude run depends on configuration and host availability, including the browser extension. | Diagnose the machine running the agent. A browser installed on the UI machine says nothing about a remote runner. |
| [T3 Code browser access](https://github.com/pingdotgg/t3code/pull/7083), [annotations](https://github.com/pingdotgg/t3code/pull/9789) and [approvals](https://github.com/pingdotgg/t3code/pull/37104) | Browser capability, preview or annotation sharing, and supervised tool approvals have distinct state and lifetimes. | Keep preview, send context and allow control as separate actions. Preserve pending approval and revocation state when switching tabs. |

### A separate experiment in background control

[T3 Code #51076](https://github.com/pingdotgg/t3code/pull/51076) was an **open macOS proposal** at review time. The patch separates four MCP operations, `computer_status`, `computer_open`, `computer_snapshot` and `computer_action`. A worker reads accessibility state and targets an app window. Desktop draws a provider cursor in a window that ignores mouse events and stays inactive. The worker can run without the overlay. The overlay supplies feedback and never dispatches the input.

The design worth trying on Windows is the separation of permissions, execution and feedback. The proposal has an off-by-default device switch, app scope and a separate screen capture setting. A Windows implementation would need independent verification for keyboard focus, locked screens, scale factors, multiple displays and controls that only respond in the foreground. Do not claim background support from a successful foreground click.

[T3 issue #53676](https://github.com/pingdotgg/t3code/issues/53676) describes a December 11 failure in a delegated Codex run. Repeated acknowledgements of the same consent request consumed the interaction budget before the action completed. Treat this as a reported failure mode. Test duplicate consent, explicit denial, timeout, revoke during a call, and the absence of input after revoke. A replayed request must never create a broader grant.

## Three different execution paths

1. **Embedded browser.** The pinned Rust browser surface has its own attachment, worker, preview and annotation code under `apps/desktop/src/surfaces/browser`. Its CEF engine is distributed separately. The [native archive builder](../../packages/redcode/script/native-desktop.ts) does not include that engine. A working preview requires a compatible installed engine or a configured distribution source. A successful desktop build alone cannot establish this.
2. **External browser.** [Agent tools](../../packages/core/src/agent-tools.ts) describe `browser-control`, the browser-control package and its extension connection. The extension, the connected profile and the runner matter. This is distinct from an embedded tab.
3. **Operating system.** The same registry describes `computer-use` through `open-computer-use` and MCP. On the isolated Windows profile used for this review both tools reported platform support, with neither installed nor enabled. This says nothing about another user's profile.

The [harness](../../packages/server/src/harness.ts) checks host and capability against tool readiness before binding a run. Codex exposes dynamic tools, Claude uses MCP, and [ACP](../../packages/server/src/agent-runtime/acp-computer-use.ts) supplies a bridge for supported runners, including Antigravity. The [protocol](../../packages/protocol/src/groups/harness.ts) distinguishes one-use tickets, message delivery and revocation. A ticket expires after 60 seconds. Revoking cancels outstanding work, invalidates tickets, closes the bridge and removes the binding. Never put tickets, screenshots or raw input in a Home metric.

The [web harness settings](../../packages/app/src/shell/navigation/agents-harnesses.tsx) already expose readiness, explicit consent, diagnosis and revocation. [GPUI settings](../../apps/desktop-gpui/src/settings_deep.rs) list the tools. [Rune Agents](../../apps/desktop-rune/workbench.rs) and Home expose run context. This dashboard does not add device setup, live screen viewing or remote-control actions.

For example, the test workstation shows **1 bound** and **waiting**. A runner could be waiting for a model response or for approval. To display “Clicking a button in Calculator” the client would need a correlated action event, an app identity and an in-flight call. It should clear the label on completion, cancellation or loss of connection. Inferring a current action from a persistent host binding would be misleading.

## Design system and implementation order

The web and GPUI kits distribute components for different runtimes. [Rune token generation](../../apps/desktop-rune/home.ts) checks the web receipt and consumes GPUI spacing, typography, colors and chart series. Rune draws native controls. It cannot mount a React or GPUI view directly.

| Priority | Interaction and kit candidates | Behavior to verify in both desktops |
| --- | --- | --- |
| 1 | Host and permission row with Badge, Disclosure, ApprovalPrompt and AlertDialog | Show runner, host, capability, owner and readiness. Diagnose explicitly. Require consent and make revoke available during a pending call. Confirm revocation on the server. |
| 2 | ActivityTimeline with concise app and action titles | Correlate request, approval, result, cancellation and reconnect by call ID. Avoid duplicate rows and sensitive payloads. |
| 3 | Embedded browser with ExpandableToolbar and EmptyState | Detect the engine, show an actionable unavailable state, test tab ownership and keyboard focus. Opening a preview must not grant automation. |
| 4 | Monitor, MetricStrip, BarChart and sidebar filters | Compare the compact kit layout against the Rune implementation at narrow widths. Keep session search and New session reachable. |

### Checks

Run the native Home smoke test described in the [Rune README](../../apps/desktop-rune/README.md). Run `cargo test -p redcode-client --test home_metrics` for shared bounds and host parsing. From `packages/server`, run `bun test test/harness-tools-computer-use.test.ts test/harness.test.ts --test-name-pattern 'Computer Use|computer.use' --timeout 60000`. The bridge tests use simulated tools. A real opt-in device test and a packaged CEF test remain separate acceptance steps.
