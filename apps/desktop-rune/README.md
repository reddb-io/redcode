# Redcode Desktop with Rune

Redcode uses the native [OpenCode desktop workspace](https://github.com/anomalyco/opencode/tree/f7c44e81db503f0a68ad1a530b29fcf7496e8f40/packages/desktop) and its pinned [Rune toolkit](https://github.com/anomalyco/rune/tree/3b4c113d6223b61719c23043144d595d2f951de3). The Rust application includes the shell, editor, terminal, review surfaces and session renderer. It runs independently of Electron and the GPUI workspace.

## Build and run

From the Redcode root, use Bun, Git, tar and the Rust toolchain pinned by the desktop workspace. On Windows x64 install the MSVC build tools and Windows SDK.

```sh
bun run sync:rune
rustup toolchain install 1.99.1 --profile minimal
bun run build:rune
bun run smoke:rune
bun run dev:rune
```

The build uses the upstream `dev-fast` profile. Use `bun run build:rune --release` for the size-optimized `release-quick` profile with symbols stripped. Either command stages the executable and notices under `target/release`. Run `bun run dev:rune --path` to check discovery. Full desktop archives also include GPUI. Windows adds [Redcode Setup](../desktop-setup/README.md).

The checkout uses Bun to run the local Redcode service with its own `service-local.json`. To connect to a specific installed CLI instead, set `REDCODE_DESKTOP_CLI` to its absolute path. A packaged launch passes the exact CLI that started it. Release clients look for `~/.red/code/state/service.json`. Local authentication uses the service registration and the existing HTTP Basic protocol. Redcode does not import OpenCode window state or apply its update feed.

The smoke check starts a temporary loopback service with a fresh home, creates a session without a provider, renders it offscreen and checks the resulting element tree for the session title. Its snapshot is in `target/rune-smoke.png`. Set `REDCODE_TEST_NATIVE_PACKAGE` to an extracted archive to also check the GPUI client and packaged CLI. Pass `--cold-start` to exercise delayed readiness and a transient HTTP 503 response. Run `bun apps/desktop-rune/smoke.ts --workbench` separately to open the native command palette, inspect the agent list and search a disposable project.

## Workspace navigation

On desktop the rail stays visible when you switch tabs or collapse the session menu. **Home** returns to the dashboard. **Server** opens connection management. **Agents** opens the Agents workspace. **Settings** opens preferences. **Help** opens Redcode issue reporting. The badges on Home and Agents count pending requests and running sessions.

With top tabs, use **By project** or **By attention** to group sessions. The latter orders groups by requests for attention, work in progress, unread sessions and read sessions. Use the magnifying glass to search and the plus button to start a draft. The view menu offers additional grouping, sorting and metadata controls. The edge button and the sidebar shortcut collapse or restore the menu. Drag the divider to resize it. The window remembers its width and open state. Narrow windows use the existing drawer.

[The Rune adapter](navigation.rs) uses native Rune controls and the virtualized desktop session list. [The generator](navigation.ts) reads the vendored kit's compact spatial roles and light and dark palettes. Both renderers consume the [same destinations and width limits](../shared/desktop_navigation.rs) and [icon sources](../shared/navigation-icons). GPUI renders its own kit components directly.

Set `REDCODE_TEST_NATIVE_PACKAGE` to an extracted Windows package and run `bun navigation-smoke.ts` in this directory. Pass a scenario name such as `restore-width` to run it with its prerequisites. The fixture captures screenshots and element trees in `target/native-navigation`. It leaves the external Help link unopened.

## Agents workspace

Use **Agents** on the rail or **Open Agents workspace** in the command palette. The [twelve areas](../shared/agents_view.rs) share a catalog with GPUI. In a narrow panel, **Areas** opens the same menu. **Harnesses (ACP)** opens the existing Command Center, live activity, multi-agent queue and workspace browser.

Choose **Tasks** on a session to inspect dependencies. **Select session** in a project area lets you choose another context and return directly to that area. Check the session and directory above the list before confirming an operation. In **Git Worktrees**, inspect a checkout to see its status and diff before integrating. In **Workers & Batches**, select **Review patch** on a finished task to inspect its changes.

Filters and the selected area stay in the current window when you visit a conversation. The list renders 20 rows at a time and searches the loaded results. Sessions Fleet requests up to 500 unarchived sessions. Only the visible area refreshes automatically. Confirmation pauses the timer. Switching servers clears context and invalidates stale responses.

In **Sessions Fleet**, choose **Select sessions** and select rows or **Select visible**. **Pin** and **Unpin** use the navigation's own saved pins. Review the names and IDs before confirming **Archive** or **Interrupt**. Only selected rows in the current results enter the review. Both desktops refresh activity before applying the batch. An active session or a pending request protects its ancestors from archiving. Successful rows leave the selection. Skipped and failed rows stay selected.

In **Automations**, select the owning session and choose **New automation**. Schedule a relative delay, a recurring interval, a fixed local time on selected weekdays, or an MCP event. Fixed time uses a named time zone and ISO weekdays from Monday (1) through Sunday (7). Time schedules can require a running process. **Run once** requests a manual run. **Run history** shows the trigger, status and delivery outcome. **Worker Envs** checks state and phase before offering **Start**, **Stop** and **Register worker**.

In **Unified Inbox**, choose **Answer** on a session or worker question. The [shared form rules](../shared/agents_forms.rs) validate text, numbers, integers, yes/no answers and multiple selections. Only visible fields contribute to the answer. Open the owning session for specialized requests such as external authorization.

In **Project Envs**, select a session and choose **New recipe** or **Edit recipe**. Switch between **Commands** and **Compose**, enter a validation command and bind environment variables to project Vault names. Saving checks the reviewed revision. Stop active environments before editing. Run **Validate** separately.

In **Git Worktrees**, inspect a clean managed checkout before archiving it. **Restore** creates a new checkout from the archived Git reference and runs the project's setup. The original archive remains available.

In **Workers & Batches**, choose **Memory** on a worker to see its processes and captures. **Samples** can target an individual process. CPU profiles and heap snapshots target the worker runtime. Cancel active captures, download completed files to Downloads or delete finished captures. Choose **Server memory** to return to the coordinator.

In **Usage & Cost**, choose **Overview** for daily spend, tokens and steps or **Limits** for provider quota windows and resets. The 24-hour filter rolls continuously. The 7, 30 and 90 day filters include today in UTC. The charts display up to 90 daily records. The list includes earlier records for **All**. Missing measurements show a gap. **Host Resources** keeps up to 48 recent samples in memory. Use **Lines** or **Squares** in either area.

Choose **View limit** in **Harnesses (ACP)** to find the same provider, model and quota window after a refresh. In **Overview**, the token mix shows input, output, reasoning, cache reads and writes when the server returns a full breakdown.

**Sessions + tokens** overlays token consumption on the daily count of distinct root sessions. **Sessions + spend** changes the line to USD. The two heights use independent scales and the legend reports both peaks. The same session can appear on several days. A server without daily session counts keeps the separate charts.

Run `bun agents-smoke.ts` here with `REDCODE_TEST_NATIVE_PACKAGE` set as above. Pass scenario names to select checks, for example `bun agents-smoke.ts inbox approve return`. The fixture uses disposable data and intercepts writes. Screenshots and element trees go to `target/native-agents`. See the [functional audit](../../docs/evaluations/desktop-functional-parity-2026-12-16.md) for coverage and remaining differences.

## Home and new sessions

A fresh profile opens Home with projects, search and recent sessions. Redcode does not create a starter project or draft. Choose **New session** to open the composer. A link to a session opens that conversation directly. Existing profiles keep their saved tabs.

Home opens on the last seven UTC days. Change the reporting period to inspect session statistics for the selected project. Expand the daily chart and select a model to narrow the session list. Running and Needs me use current session state. Reporting dates do not hide older conversations.

**Memory & Hosts** distinguishes the desktop process, connected service and host. While Home is visible, resource samples refresh every five seconds. Activity and runtime counts refresh every thirty seconds. Missing measurements appear as dashes. Expand the strip to see recent samples, worker and request metrics, and the hosts bound to live Computer Use runs. A binding indicates which host a run can address. It does not indicate current input activity. **Agents** opens the command center. Viewing Home never requests access to a device.

[Home integration](home.patch) attaches [native Rune controls](dashboard.rs) to the Home route. [Token generation](home.ts) reads the GPUI kit and checks its revision against the web receipt. [Reporting calculations](../shared/home_metrics.rs) are shared with GPUI. See the [desktop feature review](../../docs/evaluations/desktop-home-computer-use-2026-12-15.md) for the browser and agent boundaries.

Run `bun apps/desktop-rune/home-smoke.ts` against a staged native package with `REDCODE_TEST_NATIVE_PACKAGE` set. The test uses an isolated local service and synthetic host bindings. Snapshots and element trees are written to `target/native-home`. The `return-home` case starts with an explicit session, activates Home twice and verifies that the dashboard still lists the conversation. Select its tab to return to it.

## Computer Use, live activity and browser tabs

In **Agent Command Center**, open **Computer Use** to inspect the connected host, install or diagnose the tool, and confirm access for a new run. Open a run to filter **Tool activity** or revoke its binding. Home offers **Lines** and **Squares** in **Memory & Hosts → Details**.

Open **More → Live activity** to follow tool calls from all runs. Open a run and select **Tool activity** to narrow the feed. **All**, **Running** and **Problems** filter the latest status per call. The connected server must support `/api/harness/tool-activity`.

On Windows, build the shared tab host with `cargo +1.100.1 build --locked --release -p redcode-preview`. Choose **More → Browser tab** or **New browser tab** in the command palette. The Browser tab shares the workspace with conversations. Switch tabs to keep the page and draft note, or close it to end its private WebView2 session. See the [native architecture, kit coverage and tests](../../docs/evaluations/native-computer-use-2026-12-15.md).

## Agent and editor commands

Press Ctrl+Shift+P on Windows or Linux, or Cmd+Shift+P on macOS. Choose **Agent Command Center** to filter runs by state, model or directory. Select a run to inspect its recent activity and pending requests. Review the request and confirm your decision before sending it. Use **Refresh** to get the latest state.

In a session, choose **Find workspace files**, **Find text in saved files** or **Find workspace symbols**. Type a query and press Enter, then select a result to open its source line. With a source file open, **Show file outline** and **Show file problems** query that file. Symbols, outlines and diagnostics depend on a connected language server. These explicit searches use the same saved-file API as GPUI.

### Queue an instruction

Choose **Queue for multiple agents** in the palette or **Queue** in the command center. Filter the list and select runs individually or use **Select visible** for the current page. Review the recipients, type one instruction and press Enter. Active tasks continue. Rune checks each run's eligibility again and submits up to four requests at once. After a partial failure, review the remaining selection and retry. Keeping the same instruction reuses the delivery ID for each unconfirmed run.

### Rename across files

With a saved source file open, press F2 or choose **Rename symbol across files**. Find the symbol, choose its occurrence and enter the new name. The connected language server must support rename. Review the proposed changes and choose **Apply to drafts**. This stages the whole set in memory. Open **Rename drafts** to review, save or discard each file. Save checks for changes on disk. Drafts survive closing the dialog and are lost when the window closes.

### Verify a Windows preview

Set `REDCODE_TEST_NATIVE_PACKAGE` to the unpacked desktop package. Run `bun apps/desktop-rune/parity.ts brand` to check Home and New session separately. Run `bun apps/desktop-rune/parity.ts queue` and `bun apps/desktop-rune/parity.ts rename` to exercise the native controls. The queue uses simulated agent responses. Rename uses the bundled service, a local language server fixture and temporary files.

Run `bun apps/desktop-rune/benchmark.ts --pilot` for a short check or omit the flag to compare both clients. Keep the test windows visible and untouched. Each run uses a separate profile and the same local service. A loopback proxy counts distinct messages so both clients must receive the entire 20-message conversation. The Windows sampler measures the desktop process only, with a 1280 × 800 client area, an eight-second settling period and a 20-second idle sample. It records system load separately. Find the full samples in `target/desktop-comparison.json`.

## Maintain the source

`upstream.json` records the Git commit, desktop tree and Rune revision. Sync fetches the desktop subtree, verifies its identity, applies `redcode.patch`, `startup.patch`, `history.patch`, `commands.patch` and `home.patch`, then installs Home, the [native commands](workbench.rs), [queue and draft controls](operations.rs), [rename validation](rename.rs) and shared [queue](../shared/agent_batch.rs) and [history](../shared/retention.rs) policies. The generated workspace in `vendor/opencode-rune` retains the upstream lockfile, license and third-party notices. The product step selects only English for code generation and uses the vendored design system icon and symbol. The UI uses Rune's native controls and theme.

To update, review the upstream diff, change the pins and rebase the patch. Preserve any local work by moving the old generated workspace aside. Run sync, build and smoke again. To reuse an existing OpenCode checkout, pass its directory to `bun run sync:rune`. Git reads the pinned tree independently of that checkout's working files.

## Preview scope

The server owns shared sessions and provider connections. Window state is separate. Both clients target 15 recent messages in a suspended tab, 10 after five minutes and 3 after thirty minutes. GPUI keeps short previews and reloads older pages. Rune compresses completed turns while protecting unfinished work, other visible windows and saved scroll anchors. The exact number of resident messages can therefore differ.
