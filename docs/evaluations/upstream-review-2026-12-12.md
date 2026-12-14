# Redcode upstream review · December 12, 2026

This review compares Redcode 0.93.0 at `f89244759` with the upstream releases and selected merges below. “Local” means a change in the working tree after that release. The GitHub sample contains 273 distinct T3 Code merges, 81 OpenCode merges and 80 completed issues per repository. Searches were capped and focused on ACP, Antigravity, Codex, Claude and recent changes. The assessment below covers the changes with the clearest impact on Redcode.

## Releases and merge status

| Source | Changes worth tracking |
| --- | --- |
| [T3 Code 0.1.16](https://github.com/pingdotgg/t3code/releases/tag/v0.1.16) | Released December 12 at `64fe9a6`, the same commit as the previous review's [nightly 6106](https://github.com/pingdotgg/t3code/releases/tag/v0.1.16-nightly.20261212.6106). Highlights include grouped threads, separate thread windows, a subagent panel, terminal search and file quotations. |
| [T3 Code 0.1.17 nightly 6120](https://github.com/pingdotgg/t3code/releases/tag/v0.1.17-nightly.20261212.6120) | Independent message queues for linked agents, draft undo across chats, optional full-size images and less Linux startup work. Treat these as preview features. |
| [OpenCode 2.5.0](https://github.com/anomalyco/opencode/releases/tag/v2.5.0) | Compatible remote MCP connections can be shared across directories. Home can search the entire server. Sharing depends on the negotiated protocol and configuration. |
| [OpenCode 2.5.1](https://github.com/anomalyco/opencode/releases/tag/v2.5.1) | Reduced per-tab work, synchronized model and agent selection, Claude plan-limit reporting, structured OpenAI refusals and MCP resource filtering. This was the latest stable CLI release listed at review time. |

The later merges below are tracked individually. A merged change can still be absent from the installed release.

## How the CLIs fit together

- **Antigravity.** Google documents [`agy acp` over stdio](https://antigravity.google/docs/cli/acp/) and a separate interactive sign-in. T3 Code acts as the ACP client. Its [Antigravity adapter](https://github.com/pingdotgg/t3code/blob/main/apps/server/src/orchestration-v2/Adapters/AntigravityAdapterV2.ts) delegates framing to the [shared ACP adapter](https://github.com/pingdotgg/t3code/blob/main/packages/provider-acp/src/server/adapter.ts) and keeps [CLI version gates](https://github.com/pingdotgg/t3code/blob/main/apps/server/src/provider/acp/AntigravityAcpSupport.ts) and [interaction mapping](https://github.com/pingdotgg/t3code/blob/main/apps/server/src/provider/acp/AntigravityProtocol.ts) provider-specific. Redcode follows this split in [acp.ts](../../packages/server/src/agent-runtime/adapters/acp.ts) and [antigravity.ts](../../packages/server/src/agent-runtime/adapters/antigravity.ts).
- **OpenCode.** [`opencode acp`](https://opencode.ai/docs/cli/acp/) exposes OpenCode as the agent. Redcode can play the client role with a configured ACP executable. In the opposite direction, Redcode's [CLI sessions](../../packages/cli/src/acp/sessions.ts) expose Redcode to ACP clients. The reviewed OpenCode changes on Google subscriptions do not establish a dedicated Antigravity client equivalent to T3 Code's.
- **Codex.** Redcode's [Codex adapter](../../packages/server/src/agent-runtime/adapters/codex.ts) shares an app-server and addresses native threads independently. A steer references the active turn. A reconnect must preserve the thread identity and must never replay an admitted prompt automatically.
- **Claude.** The [Claude adapter](../../packages/server/src/agent-runtime/adapters/claude.ts) and [SDK bridge](../../packages/server/src/agent-runtime/adapters/claude-sdk.ts) keep their own approval and streaming semantics. Preserve credential selection and the native thread across an approval. A native plan-limit signal can carry a reset time.
- **Shared transport.** [harness-wire.ts](../../packages/server/src/harness-wire.ts) already separates non-JSON lines from protocol frames. This covers the class of incidental stdout noise in [T3 Code #52479](https://github.com/pingdotgg/t3code/pull/52479). Only a recognized Antigravity sign-in line is considered for its browser flow.

## Local changes and evidence

| Source | Redcode behavior |
| --- | --- |
| [T3 Code ACP prompt lifetime #50434](https://github.com/pingdotgg/t3code/pull/50434) and [tool-only steering #53768](https://github.com/pingdotgg/t3code/pull/53768) for [issue #53746](https://github.com/pingdotgg/t3code/issues/53746) | Local. Track outstanding Antigravity prompt IDs per run. An early success cannot close a turn while another prompt is outstanding. This covers reply ordering. T3 Code also tracks when an instruction was read during tool-only work. That separate read-receipt feature remains open here. |
| [T3 Code Antigravity protocol](https://github.com/pingdotgg/t3code/blob/main/apps/server/src/provider/acp/AntigravityProtocol.ts) | Local. Match the question ID and an exact option ID or unambiguous label. Reject partial or unknown answers while keeping the request open. Ambiguous labels display IDs. A malformed request or several questions cannot be silently collapsed into one approval. |
| [T3 Code version check](https://github.com/pingdotgg/t3code/blob/main/apps/server/src/provider/acp/AntigravityAcpSupport.ts) | Local. Require a reported CLI version of at least 1.5.0 for mid-turn prompts. Unknown or older versions can queue. Both generic ACP and Antigravity now report resume support according to the connected agent's load and resume capabilities. |
| OpenCode [issue #69943](https://github.com/anomalyco/opencode/issues/69943) and [PR #69952](https://github.com/anomalyco/opencode/pull/69952) | Local. The [React provider settings](../../packages/app/src/settings/providers/view.react.tsx) show the environment hint only when that connection is the source. Configuration alone cannot trigger it. |
| OpenCode [issue #69976](https://github.com/anomalyco/opencode/issues/69976) and [PR #69978](https://github.com/anomalyco/opencode/pull/69978) | Local. [Avatar activity](../../packages/app/src/shell/layout/project-avatar-state.ts) checks the selected child directly. Only the root aggregates descendant activity. |
| Redcode product rule | English is the only UI language. Removed the language setting, automatic detection and non-English catalogs in the web app, UI library and built-ins. Both desktop paths ignore legacy language preferences. Preserve user content and file names as written. |

## Integrated workflow

1. From Home, use **Set thread group** in a conversation menu. A blank name restores the default grouping. The server stores the name under `redcode.threadGroup` and preserves session origin and other metadata. The Rust project sidebar uses the same field. The actual working directory never changes.
2. Choose **Open in new window** to inspect the same conversation separately. Electron creates a registered window for a validated session route. GPUI shares the runtime and server connection settings. Its secondary windows keep independent drafts in memory and leave the main window's preferences alone.
3. From the external agent view, load the workspace MCP list and select connected entries for ACP or Antigravity. The run records names, resolves current settings on each launch and observes the agent's HTTP capability. Antigravity skips names already enabled in its profile. The client can pass local commands that work in the selected directory and public HTTP endpoints with OAuth disabled. Configure private credentials in the provider profile. Review command arguments and URL paths before sharing them with an external program.
4. Use **Queue** for follow-ups or **Steer** while a capable agent is running. Questions stay actionable. The agent panel separates reported subagent tasks from the transcript. Both inspectors support approvals and multi-field questions. Changing runs keeps unsent drafts separate. The web and Electron harness composer can preserve original image resolution within the encoded attachment limit. See the [Agent Command Center](../agent-features.md#agent-command-center) for current behavior.
5. Use **Resume** after a confirmed local ACP process exit. Only unsent queued work can drain. Ambiguous ownership requires reconciliation. A peer reporting JSON-RPC method-not-found for resume can use load if it advertised support. Other errors stop the operation. Active sessions cannot be claimed by another host.
6. Use **Ctrl+Shift+F** or **Cmd+F** in the web terminal and Enter or Shift+Enter to navigate matches. GPUI filters rendered rows, including retained scrollback. In the GPUI file preview, enter an inclusive range such as `4-12` and select **Quote in chat** to append it to the draft.

The ACP client receives [goal updates](https://github.com/anomalyco/opencode/pull/68394) through `session_info_update` under `opencode/goal`. Redcode sends the goal ID, revision, objective, status and turn counts. Removing a goal sends `null`. This shares the existing selection event stream. Evidence and command output stay outside the update.

The Open Responses parser now handles [structured refusals](https://github.com/anomalyco/opencode/pull/69281) in deltas, completed items and terminal-only responses. It keeps the text in history and reports a filtered finish. Existing Claude tests exercise explicit warnings, rejection and reset times. The root tab checks its indexed session family instead of scanning the session list on every status update.

## Follow-up implementation

ACP and Antigravity can use the desktop explicitly bound to a run if the agent advertises HTTP MCP. The run opens a private `redcode_computer_use` endpoint on IPv4 loopback with its own authorization header. The agent receives it only for the bound session. Capability probes get no desktop tools. Browser origins, other runs' credentials and conflicting MCP server names are rejected. Revoking access aborts calls and closes the endpoint. Only bind a desktop to a trusted local agent. A remote agent cannot reach the loopback endpoint on the Redcode host.

The Rust desktop sends `objective` and `maxTurns` when starting a goal. It reads both the current nested turn counters and older flat responses. The inspector can pause, resume and remove a goal. Only events from the selected session can replace the display, including an explicit removal. Older GET results cannot restore obsolete progress. Startup groups independent requests after server information is available and again after the selected conversation loads.

The Codex adapter reconciles a streamed prefix with the matching completed message or plan. A turn snapshot can supply a missing reply even if an empty cancelled draft follows it, addressing [T3 Code #54469](https://github.com/pingdotgg/t3code/pull/54469). A retryable error with a thread ID appears as activity in that conversation. HTTP 429 alone never sets a quota status, as discussed in [issue #54372](https://github.com/pingdotgg/t3code/issues/54372) and [PR #54416](https://github.com/pingdotgg/t3code/pull/54416). Explicit Claude limits remain separate, as in [OpenCode #69369](https://github.com/anomalyco/opencode/pull/69369).

The existing Claude importer retains human prompts queued during generation, covered by [#53648](https://github.com/pingdotgg/t3code/issues/53648) and [#53691](https://github.com/pingdotgg/t3code/pull/53691). Redcode now reads skills from user-installed, explicitly enabled plugins in local directory marketplaces, following [#54201](https://github.com/pingdotgg/t3code/issues/54201) and [#54212](https://github.com/pingdotgg/t3code/pull/54212). Identifiers use `plugin:skill`. The source directory wins over a cached installation. Removing the source's skills leaves them removed. Only a missing plugin checkout can trigger cache fallback. Project registries cannot enable external marketplace paths.

The [MCP catalog test](../../packages/core/test/mcp.test.ts) checks nested properties in non-alphabetical order, a repeated read without another listing request and a new connection after the fixture server restarts. All three serialized input schemas matched byte for byte. Redcode keeps the connected catalog in memory. The disk cache described in [OpenCode #69686](https://github.com/anomalyco/opencode/issues/69686) and [#69692](https://github.com/anomalyco/opencode/pull/69692) has no equivalent in this path.

## Remaining comparisons

1. **Antigravity recovery.** Controlled processes cover the first queued prompt after a restart, ambiguous ownership and a second live host. Repeat with installed CLI versions and a real account before claiming provider compatibility. See [T3 Code #52124](https://github.com/pingdotgg/t3code/pull/52124), [#53141](https://github.com/pingdotgg/t3code/pull/53141) and [#52163](https://github.com/pingdotgg/t3code/pull/52163).
2. **MCP readiness and scope.** Check provider-specific readiness and sharing against [T3 Code #51392](https://github.com/pingdotgg/t3code/pull/51392), [#51783](https://github.com/pingdotgg/t3code/pull/51783) and [#51858](https://github.com/pingdotgg/t3code/pull/51858).
3. **Codex and Claude.** Check interrupted transport recovery with an actual Codex app-server. The adapter can recover only data the provider sends. Claude plugin discovery currently supports user-level directory marketplaces and the default skills folder.
4. **ACP client parity.** Wire tests cover child announcements, permission routing and result delivery. Check provider-specific rendering in a live client against [T3 Code #54449](https://github.com/pingdotgg/t3code/issues/54449) and [#54458](https://github.com/pingdotgg/t3code/pull/54458).
5. **Desktop performance.** Repeat on a quiet host with a visible GPU surface, a real daemon and an equivalent Electron workload. Measure first paint, interaction latency and process trees separately.

## Windows native desktop benchmark

The [Windows runner](../../apps/desktop-gpui/scripts/bench-windows.py) starts each GPUI client on a private desktop with disposable preferences and a loopback HTTP fixture. Each client gets 60 conversations, 100 messages for the selected conversation and 90 title updates over SSE at 30 events per second. The revised runner waits for all 20 expected request paths before sampling idle resources. It discards one warm-up per build, alternates the two executables and records five samples per build. The first pass using a shorter readiness check was excluded because an older client was still loading seven catalogs.

The baseline is the pre-move Rust executable, SHA-256 `5d1a8fede99bd7ae31f17bf6d120219d711059805df87c9d5d9f77bc67db4863`. Its compiler settings are unknown. The new release uses Rust 1.100.1, size optimization and symbol stripping. Cargo verified the workspace profile against the measured build, SHA-256 `d01ec865ed9fbfc133509c800201247c65f0fc812d0e5ae20dd293cd771569db`. The 22.1% reduction is a comparison of those files. The 6,144,106 bytes of removed localization source cannot be translated directly into executable savings.

Times run from process creation until the fixture receives a request. First paint is outside this measurement. CPU is process time as a percentage of one logical core. Memory is measured in MiB for the desktop process. Background builds were running during part of the test. Use these results as local observations.

The first run with the 20-path check showed a median of 22.692% of one core for title updates in the new build and 8.252% in the earlier client. The final build skips repeated titles and groups background title redraws over 120 ms. It stores the new title immediately. The selected conversation, interactive prompts and goals still request immediate updates. The table uses a fresh comparison after that change.

| Median unless otherwise noted | Earlier GPUI | Current GPUI |
| --- | ---: | ---: |
| Executable (bytes) | 56,180,736 | 43,769,344 |
| First HTTP request (ms) | 506.9 | 574.0 |
| Selected goal request (ms) | 679.6 | 741.5 |
| Last of 20 startup request paths (ms) | 740.3 | 788.3 |
| Private memory at idle (MiB) | 63.85 | 65.49 |
| Private memory during updates (MiB) | 65.11 | 67.02 |
| Idle working set (MiB) | 84.11 | 84.84 |
| Active working set (MiB) | 85.41 | 86.26 |
| CPU at idle (% of one core) | 0.000 | 0.000 |
| CPU during updates (% of one core) | 20.307 | 7.236 |

Median active CPU fell by 64.4% in this title-update workload. The individual samples ranged from 1.445% to 30.820% for the earlier client and from 1.943% to 7.787% for the final build. At idle, the median CPU time increment was below the sampling resolution for both clients. Private memory increased by 1.64 MiB at idle and by 1.91 MiB during the stream. The last startup request began 48 ms later at the median. These observations do not establish a memory or startup improvement. The next performance investigation should separate rendering, allocation and request scheduling on an otherwise idle host.

## Validation boundary

[Adapter tests](../../packages/server/test/antigravity.test.ts) exercise old, unknown and current CLI versions, both reply orders and ambiguous choices. The [stdio test](../../packages/server/test/harness.test.ts) launches a [fixture process](../../packages/server/test/fixture/antigravity-process.ts) and exercises the durable harness state. The Codex and Claude tests also use controlled fixtures. The UI tests cover English startup, native bundle rejection and settings search. This follow-up passed 94 Rust tests, 81 server tests and 44 core tests including the MCP schema comparison. One POSIX-only import case was skipped on Windows. The installed service stayed in place. No account was used, no paid model was called and no release was published.
