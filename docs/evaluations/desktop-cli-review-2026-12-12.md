# Session search across the Redcode clients

December 12, 2026 · Windows · Local implementation and upstream review

## What changed

A developer who remembers the words “scroll fix” can now find “Fix sidebar scroll” after it has fallen out of the recent list. Home shows live matches first. A failed history request leaves them selectable. The same search runs against the session store from the terminal.

```sh
redcode session list --search "scroll fix"
redcode session list --all-projects --search "scroll fix" --archived only --format json
```

| Surface | Behavior in this checkout | Boundary |
| --- | --- | --- |
| [Session store](../../packages/core/src/session/store.ts) | Apply every search word before pagination. Treat `%` and `_` literally. Normalize path separators and curly apostrophes. Check title, directory, agent, thread group and session ID. | A full ID uses equality. Project, directory, parent and archive restrictions still apply. No message bodies or additional persisted index. |
| [CLI](../../packages/cli/src/commands/handlers/session/list.ts) | Resolve the current project by default. `--all-projects` skips that lookup, prints a directory in the table and keeps JSON machine-readable with the group when present. | One selected server. The explicit maximum, archive mode and JSON output still work together. |
| [Terminal picker](../../packages/tui/src/component/dialog-session-list.tsx) | Filter as the user types. Keep the local match in place when a delayed or empty page comes back. | The picker retains its existing all, project and directory scopes. |
| [Electron Home](../../packages/app/src/home/sessions/search.ts) | Build the local text index only during search. Cancel obsolete reads, retain keyboard selection and show progress or failure beside local matches. Release the per-result status when its row disappears. | Up to 100 historical roots per query. Direct ID lookup remains available. Special activity views search their own filtered records. |
| [Rust Home](../../apps/desktop-gpui/src/home.rs) | Merge older rows by ID, favor live data and open a result outside the initial page. Abort stale work and reject late responses after changing the query or server. | The [native client](../../crates/redcode-client/src/client.rs) requests up to 100 roots for the selected directory or worktree and sends `only` or `exclude` for archived state. Its project selector uses a directory. Electron can also request a project ID. |
| [Electron tab strip](../../packages/app/src/shell/titlebar/tab-strip.tsx) and [GPUI titlebar](../../apps/desktop-gpui/src/view.rs) | In Electron, compute visible keys and positions together once per order or visibility change. In GPUI, borrow sessions directly, resolve small tab sets in one lookup per tab and index only requested IDs for larger sets. | Preserve saved order and skip missing records. GPUI currently caps new open session tabs at 24. The native menu uses the same lookup as the strip. |
| [CLI configuration](../../packages/cli/src/config/config.ts) | Keep the last valid settings on partial writes, invalid reloads or transient read errors. Protect invalid files from updates and honor deliberate deletion. | Applies to the CLI service that reads `cli.json`. A cold start with an obsolete schema still directs the user to migration. |

Both desktops wait 180 ms before the ordinary history request. Both keep the session title above secondary details. Electron shows project or checkout, group, known branch and agent. Rust shows project, group, agent and duration when available. The desktop can match a locally known project display name. Server queries match persisted fields, so a local alias alone will miss older sessions. SQLite's built-in lowercase conversion also has narrower Unicode coverage than the desktop matchers. English is the only interface language.

The desktop builds need a server with the updated store for identical historical word matching. No API schema or generated client changes are required. The [earlier review](upstream-review-2026-12-12.md) covers Antigravity, ACP turn lifetime and tool approvals. This pass leaves provider authentication and the installed server untouched.

## Evidence and product decisions

The release baselines were [OpenCode 2.5.1](https://opencode.ai/changelog), the separate [native CLI preview 6](https://github.com/anomalyco/opencode/releases/tag/cli-rs-v0.1.0-preview.6), and [T3 Code 0.1.16](https://github.com/pingdotgg/t3code/releases/tag/v0.1.16). The [T3 nightly ending in 6133](https://github.com/pingdotgg/t3code/releases/tag/v0.1.17-nightly.20261212.6133) also covers returning to drafts, changing desktop channels and starting a turn during publishing. Nightly and merged changes can lead stable builds.

Targeted GitHub searches returned 167 distinct merged OpenCode PRs and 166 T3 Code PRs, including older context. These are search results. The selected changes below received a closer read of the issue, PR description or code diff. The T3 desktop assessment covers its shared web renderer and client runtime, with no live T3 walkthrough.

| Evidence | Decision |
| --- | --- |
| OpenCode [closed issue 68723](https://github.com/anomalyco/opencode/issues/68723), [history lookup](https://github.com/anomalyco/opencode/pull/68892) and [focus regression](https://github.com/anomalyco/opencode/pull/69099) | Keep the input mounted and selectable while a separate request loads older matches. Test focus through a failed reply. |
| OpenCode [titlebar optimization](https://github.com/anomalyco/opencode/pull/69411) | Reuse the visible order for navigation, drag reordering and shortcut indices. Cover hidden rows, drafts, wraparound and unresolved native session IDs. |
| T3 [thread destination matching](https://github.com/pingdotgg/t3code/pull/53452) | Apply unordered words to Home, the picker and the CLI store. T3 also folds diacritics. Redcode currently normalizes apostrophes and paths. |
| T3 [search details](https://github.com/pingdotgg/t3code/pull/54592) and [grouped rows](https://github.com/pingdotgg/t3code/pull/51379) | Reserve the first line for the title. Truncate each secondary label individually. Keep project context visible when searching across workspaces. |
| OpenCode [terminal reload](https://github.com/anomalyco/opencode/pull/70336) and [native CLI port](https://github.com/anomalyco/opencode/pull/70379) | Preserve the working configuration. The broader [reconnection and interrupted turns issue](https://github.com/anomalyco/opencode/issues/64230) remained open at review time. |

## Next work for both desktops

These are candidates with acceptance checks. They have separate delivery status from the search changes above.

1. **Keep a draft stable across client changes.** [OpenCode model synchronization](https://github.com/anomalyco/opencode/pull/69482) and [T3 composer recovery](https://github.com/pingdotgg/t3code/pull/54493) belong in the same cross-client exercise. Change an agent or model from the CLI while a draft is open. Switch away, return and verify the displayed model, cursor, attachments, unsent text and one outbound prompt in both Electron and GPUI. Preserve unsent local edits when an external event arrives.
2. **Keep the reading position on tab and group changes.** OpenCode [closed issue 69923](https://github.com/anomalyco/opencode/issues/69923) with [PR 69924](https://github.com/anomalyco/opencode/pull/69924). T3 [closed issue 51884](https://github.com/pingdotgg/t3code/issues/51884) with [PR 52079](https://github.com/pingdotgg/t3code/pull/52079). Key the anchor to the server, section and row. Closing a background tab or folding one section should keep the first visible row fixed in both clients.
3. **Show the next conversation sooner.** T3's [timeline change](https://github.com/pingdotgg/t3code/pull/54322) preserves measured viewport geometry on a cold switch. Retain size measurements, clear the previous thread's rows immediately and measure time to the first correct message. Test a slow server and rapid A → B → A navigation.
4. **Budget work per visible item.** T3 [stops hidden tooltip clocks](https://github.com/pingdotgg/t3code/pull/54324). Profile a 200-tab Electron window and a full 24-tab native window with a quiet connected session. Count redraws with the tooltip closed and while streaming. Keep compact single-line labels for [short palette actions](https://github.com/pingdotgg/t3code/pull/53133).
5. **Add selection without losing context.** Trial OpenCode [range selection and bulk actions](https://github.com/anomalyco/opencode/pull/69476) and its [searchable subagent picker](https://github.com/anomalyco/opencode/pull/69960). Preserve the parent and pending approvals in both clients. Report partial failures by session and require an explicit action before changing multiple sessions.
6. **Route actions to the intended surface.** T3 fixed [file drops with a menu open](https://github.com/pingdotgg/t3code/issues/51221) in [PR 51218](https://github.com/pingdotgg/t3code/pull/51218) and [usage limit row navigation](https://github.com/pingdotgg/t3code/issues/40976) in [PR 54608](https://github.com/pingdotgg/t3code/pull/54608). Exercise drag targets with an overlay open and verify that clicking a quota row lands on the correct panel in both shells.

### Follow-up on December 13

The [Agent Command Center](../agent-features.md#agent-command-center) now covers switching
between external runs, multi-field requests, filtered parent context and selected-run delivery
on both desktops. Unchanged retries target failed runs with the same admission ID. An interrupted
managed Codex thread can take a fresh instruction after cancelling queued work. This addresses
a local failure found while investigating [T3's stalled delivery fix](https://github.com/pingdotgg/t3code/pull/54923).

[Antigravity activity](https://github.com/pingdotgg/t3code/pull/54813) is tracked through
owned ACP sessions, explicit tool call status and outstanding prompt replies. The tests
cover an intermediate agent message, a stale tool update, a foreign session, a tool finishing
before a prompt and a prompt finishing before a tool. Detached processes without a lifecycle
event remain outside this signal. No credentials or live inference were required for these tests.

The browser regression uses a simulated host. An isolated Electron 44 renderer also exercised
the same flows. GPUI tests use a headless window and a loopback HTTP server. The test host
rejects one of two destinations once. Only that destination receives a second submission.

Run `bun script/bench-harness-overview.ts` in `packages/server` for the isolated SQLite
comparison. Each sample includes 500 runs, 5,000 instructions, 500 native tasks and 400
delegation edges in memory. Medians across 15 iterations after three warm-ups on Windows were
124.281 ms for the original per-run queue counts, 0.344 ms for those counts with the partial
index and 0.662 ms for the new batched counts plus active tasks and the ordered tree.
The index accounts for most of the gain. This excludes provider probes, rendering, startup
and network traffic. The native process results below predate this change.

### Returning to a conversation on December 13

The desktop tests hold a file upload open while the server switches the session to another
agent and model. They then switch tabs, type in the second draft and finish the first upload.
Returning to the first tab and typing replaces the selected text. A single prompt contains
the updated text, the file reference and the server's current selection. The second draft
stays intact. The browser and the isolated Electron 44.4.5 renderer use a simulated server
that exposes both durable reads and events. The headless GPUI test applies the corresponding
events, verifies the session model, restores the UTF-8 selection, checks undo and redo, and
sends the files and text to a loopback listener without overriding the server's selection.
These checks do not require a provider account.

GPUI restores the visible message by its identity and pixel offset after history is prepended.
The sidebar keeps the first visible row in place when rows above it move and avoids repeated
pins. The Electron separator now receives pointer events inside the panel border. The shared
navigation clocks pause when the panel or document is hidden. The GPUI clock invalidates the
active thread header and skips the message list and background sessions.

The [multi-session workload](multi-session-2026-12-14.md) covers 200 Electron tabs
and 24 native tabs with four scripted agents. Packaged builds with live sessions
and drag targets with an overlay open still need a cross-client check.
The synthetic switch timings below measure a different workload.

### Provider limits on December 13

Following [T3 Code's usage navigation fix](https://github.com/pingdotgg/t3code/pull/54608),
the provider cards now open **Limits** in both desktops. The target includes the driver,
provider instance, window and model, scoped to the server. A change in report order or
reset time does not change the target. A missing account leaves the other readings
visible without selecting another one.

The overview keeps its reporting period. Electron also retains project and chart
visibility settings per server within the Agents workspace. Both clients reuse the
existing harness snapshot and can refresh it independently of daily statistics.
Tests used two simulated Claude accounts with overlapping windows. They covered a
missing account, an empty report, HTTP 503 with a cached reading, and a native endpoint
change. No provider credentials were used.

The three Chromium regressions for setup, limits and daily charts passed. The limits
case also passed in an isolated Electron 44.4.5 renderer. A refreshed reading moved
from 94% to 92% while its button had focus. Pressing Enter opened the updated 92%
reading. The earlier renderer trace recorded seven detached-element retries. The
repeat with stable provider and window keys recorded none.

Rust passed 8 client tests and 114 GPUI tests plus the Windows memory checkpoint.
The headless native test used a loopback server to verify the request path, stale
readings on failure and clearing the target on endpoint changes. These tests do not
cover a signed-in provider, a packaged installer or native pointer interaction.

### Sidebar selection and subagent search on December 13

The [session workspace](../agent-features.md#session-workspace) now supports range
selection, pinning, unpinning and confirmed archive in Electron and GPUI. The range
follows visible rows. Actions use distinct top-level session IDs. Changing the filter
clears the selection. Failed and blocked items remain selected for retry.

Each confirmed archive checks the server's attention snapshot. A pending request can
belong to a grandchild whose parent has left the recent list. The clients look up missing
links on demand, with a budget of 32 lookups per batch. An unresolved chain or a cycle
blocks the affected directory. A failed snapshot blocks the batch. These checks precede
the individual writes and cannot prevent a new request arriving during a write.

Opening Subagents requests up to 500 recent sessions and merges local and pending
sessions. Search covers the merged set. Electron shows 50 matches at a time and GPUI
uses a virtualized list. A matching descendant keeps its top-level conversation in the
results when the catalog contains it.

The seven Chromium navigation tests passed. The range, nested search and missing
ancestor cases also passed in an isolated Electron 44.4.5 renderer with mock sessions.
The narrow sidebar was inspected in Chromium. The native run passed 8 client tests
and 112 GPUI tests, followed by the Windows memory checkpoint. A loopback server recorded
archive requests for A, B and then only B on retry. It resolved a missing ancestor on
the first check and returned HTTP 404 on the second. Neither pass archived the protected root.
The headless test process reported 39.61 MiB working set and 9.05 MiB private memory
on the first empty render, then 50.58 MiB and 14.90 MiB with a review diff.

For this sidebar change, the production tab-switch check ran once per scenario on
each build. Time to the first correct message changed from 493.7 to 346.0 ms on a
cold switch with review closed, from 131.3 to 92.3 ms on a warm switch with review
closed, and from 195.7 to 235.3 ms with review resized. Both builds had four blank
samples on the cold switch and no wrong-destination samples. The mixed timings and
single observation per build do not establish a performance trend.

### Tab switching on December 13

The production Chromium 147 benchmark used 400 messages per session, a 1440 × 900 viewport,
mock requests and one worker. Each value is the median of three runs in milliseconds.
The first sequential comparison showed slower times to the first correct message in all
three scenarios. In table order, the initial control measured 286.2, 80.2 and 170.7 ms.
The changed build measured 416.8, 113.0 and 233.7 ms, then 428.4, 106.7 and 191.2 ms on repeat.

To check for changes in machine load, a second control used the same working tree with the
eight changed composer and shell source files supplied from `50a4557d6` at build time.
The two production bundles ran in the order control, changed, changed, control, control,
changed. Every start exercised all three scenarios in
`packages/app/e2e/performance/timeline/session-tab-switch-benchmark.spec.ts`.

| Scenario | First correct, control | First correct, changed | Stable, control | Stable, changed |
| --- | ---: | ---: | ---: | ---: |
| Cold, review closed | 561.4 | 413.2 | 651.2 | 484.3 |
| Warm, review closed | 142.6 | 121.5 | 200.3 | 168.9 |
| Warm, review resized | 221.1 | 182.2 | 289.1 | 289.8 |

All 18 alternating runs passed with zero wrong-destination samples. Both warm scenarios had
zero blank or previous-thread samples. Cold loads still showed the source thread and blank
frames. The two sets of timings disagree on the direction of the change. The small sample
and the variability of the control preclude a general speed claim or a CPU or memory estimate.

The 23 selected Chromium regressions passed. The extended delayed-upload case also passed
in the isolated Electron renderer. Rust ran 8 client tests and 110 GPUI tests, plus the
normally ignored Windows memory checkpoint. The headless test process reported 39.13 MiB
working set and 8.89 MiB private memory on its first empty render, then 50.02 MiB and
14.93 MiB respectively with a review diff. This uses a test executable and synthetic data.
The packaged Windows application still needs its own process measurements.

## Verification

- The Electron production build completed for main, preload and renderer. Vite reported chunks over 500 kB. This is a build of the application bundles. No signed installer or update was published.
- TypeScript checks passed in app, desktop, CLI, TUI and core, including the core test and browser projects. The selected Bun suites passed **113 tests**. This includes a real CLI subprocess against a loopback fixture, database projection and archive filters, the terminal picker, a React Home render under Happy DOM, titlebar navigation, draft storage, English startup and two simulated Antigravity sessions.
- The native client and GPUI suites passed **96 tests** including the normally ignored cases. The optimized Windows executable was built offline with the lockfile. The headless runs use a synthetic local server. Neither suite covers a live provider login or manual pixel inspection.

### Local UI work

Production-mode Bun bundles ran three warmups and eleven timed batches. Values are medians per invocation, in milliseconds. Both search runs used the same query, “workspace scroll”, and returned all 500 synthetic sessions across 20 projects.

| Operation | Earlier | Revised |
| --- | ---: | ---: |
| Build and group 500 records, including the new text index when search opens | 0.963 | 3.707 |
| Filter the prepared records | 0.143 | 0.092 |
| Resolve all positions for 200 synthetic keys, 150 visible | 1.582 | 0.060 |

Preparing more searchable fields costs extra time. The text index exists only while a nonempty search has focus. Input changes reuse it until the loaded rows change. The tab benchmark compares the previous per-row scan with the new position map using the same synthetic session keys. These timings exclude network, view layout and paint.

### Native process

The [Windows harness](../../apps/desktop-gpui/scripts/bench-windows.py) launches each executable on an isolated desktop with temporary preferences and a loopback server. It warms each binary once, alternates order and collects five samples per build. CPU is a percentage of one core. Private memory is in MiB. The active window covers 90 events. Catalog time measures when the required requests arrived at the fixture and does not measure first paint.

The initial comparison used the search build before the tab optimization. During concurrent compilation its idle private memory moved from 65.39 to 66.92 MiB and median active CPU moved from 2.924% to 4.367%. Repeating without concurrent Redcode builds gave 66.52 to 66.54 MiB idle, 67.89 to 67.81 MiB active and 0% to 0.482% active CPU. Median catalog time changed from 515.8 to 474.1 ms in the second run. These differences vary with machine load. The search build added 62 KiB.

The final run compares the previous release binary with the new binary including both tab and search changes. Both ran on this machine with the same fixture and no concurrent Redcode build.

| Median or file size | Previous | Final |
| --- | ---: | ---: |
| Executable, bytes | 43,769,344 | 43,832,832 |
| First HTTP request, ms | 539.3 | 463.2 |
| Catalog requests, ms | 779.6 | 721.4 |
| Idle private memory, MiB | 66.96 | 66.68 |
| Streaming private memory, MiB | 68.24 | 68.02 |
| Idle CPU, % of one core | 0 | 0 |
| Streaming CPU, % of one core | 2.895 | 4.857 |

The final executable adds 62 KiB. Median catalog request time fell by 58.2 ms. Private memory stayed close to baseline. Streaming CPU rose by 1.962 percentage points and needs profiling. The active samples ranged from 0.975% to 9.207% previously and from 0.487% to 11.142% in the final build. These data do not establish an overall CPU improvement or isolate the cause of the difference. The fixture exercises live updates, not search typing.

Final Windows SHA-256 `f0602c9716a0606cf12f451fe6ad4619aec67b1a05730b5c79f11a73db304ebe`.

To reproduce, run `python apps/desktop-gpui/scripts/bench-windows.py previous.exe final.exe --runs 5 --out native-final.json` from the checkout on Windows with pywin32 and psutil available.
