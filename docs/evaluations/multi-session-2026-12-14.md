# Multi-session desktop workloads, December 14, 2026

A restored Electron workspace with 200 short conversations made **200 fewer metadata reads** after the client began reusing the parent already loaded for each tab. All permission, form, inbox and subagent lookups still ran. The expected gain is less startup work. The first switch after synchronization took about 300 ms on both sides of the change.

## Reproduction on Windows

Use the repository's pinned toolchains. Run each case in its own process. Keep the two clients and other benchmarks serial. The benchmark uses synthetic conversations and four scripted agents, so it needs no provider credentials or live workspace.

For Electron, follow the [manual Playwright instructions](../../packages/app/e2e/performance/README.md#multi-session-electron-workload-on-windows). Save each run's `multi-session.json` before running the same output directory again. Use `--repeat-each=3` for three fresh profiles per size.

For GPUI, run at the repository root in PowerShell. Choose a fresh temporary preferences path so tab selection never writes to the usual desktop profile. Capture each `MULTI_SESSION` JSON line.

```powershell
$env:REDCODE_DESKTOP_PREFS = Join-Path $env:TEMP ("redcode-profile-" + [guid]::NewGuid() + ".json")
$env:RUST_MIN_STACK = "16777216"
cargo test --release --locked -p redcode-desktop-gpui --bins multi_session_bench::eight_tabs -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p redcode-desktop-gpui --bins multi_session_bench::full_tab_bar -- --ignored --nocapture --test-threads=1
```

## How to read the data

Both windows use 1320 × 860, a short two-message history, five seconds of idle sampling and 40 batches at a nominal 125 ms interval. Each batch adds text in four different sessions, one in the foreground. CPU is process CPU time divided by wall time. A value of 1.0 means one logical core busy throughout the interval. Private MiB is measured at the end of each interval. The raw records also include working set, which can double-count shared pages across processes.

- Electron 44.4.5 runs the production renderer in a dedicated 60 Hz [offscreen BrowserWindow](https://www.electronjs.org/docs/latest/tutorial/offscreen-rendering). The [CPU counters](https://www.electronjs.org/docs/latest/api/structures/cpu-usage) include the browser, renderer, GPU and utility processes. The mock transport runs in the page. Tab latency runs from mouse down to the first correct visible conversation. Streaming latency ends when a DOM observer reads the new marker. Several updates may arrive together. Every run checks the complete final text.
- GPUI runs the optimized desktop test binary with the real client, event decoder, timeline projection and headless GPUI window. Its process includes a loopback HTTP/SSE server. Timing starts at session selection or the server's write and ends after an explicit frame render. The harness checks the full accumulated text in the selected session and rendered timeline projection on every tick. Polling introduces overhead and the headless clock does not simulate a physical display.
- Compare runs **within** each client. The transport, rendering and process boundaries differ. Neither workload measures packaged application startup, a real model's response time or pixels presented to a display. Other builds ran on this host. These short observations are diagnostic, with no machine-specific pass thresholds.

## Electron startup

One paired run before and after the metadata change, using the same production fixture. Wait for every restored inbox before switching. A fixed 12-second timeout left requests in flight on a full strip and made the switch sensitive to the backlog.

| Open tabs | Visible | Parent reads before → after | All API requests before → after | First switch ms before → after | Median of three returns ms before → after |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 8 | 17 → 9 | 81 → 73 | 214.9 → 199.7 | 82.9 → 79.8 |
| 200 | 33 | 401 → 201 | 1,236 → 1,036 | 299.5 → 302.1 | 110.8 → 109.9 |

The 200-tab case retained 201 list requests and 200 each for inboxes, forms and permissions. A completed parent read can be reused. An invalidated or unfinished read still follows the existing fetch path. The client keeps the parent out of the child response write so a newer title can survive while that request is in flight.

The first small-workspace pilot reached idle sampling only 5.5 seconds after navigation. Electron still consumed CPU while producing zero frames. The steady-state runs below require a minimum age of 25 seconds for both sizes and retain the extra time separately as `warmup`.

### Electron after startup

Three runs per size. CPU and memory are medians of the three interval samples. Return times pool nine switches per size. Streaming percentiles use nearest rank over the visible DOM updates. The last run for each size also asserted four distinct busy indicators.

| Tabs | Idle / stream CPU cores | Idle private MiB | Stream private MiB (range) | First / return switch ms | Stream p50 / p95 ms |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | 0.005 / 1.099 | 500.9 | 694.4 (626.7–705.0) | 195.0 / 78.4 | 11.4 / 22.7 |
| 200 | 0.005 / 1.274 | 784.2 | 772.3 (608.8–791.5) | 265.5 / 105.6 | 18.0 / 24.3 |

All six idle samples produced zero offscreen paints. Streaming produced 294–298 paints per run for 40 batches. The observer captured 119 of 120 intermediate or final markers with 8 tabs and 118 of 120 with 200 tabs. All six final replies contained all 40 markers. No switch sampled the wrong destination. The extra 192 tabs cost about 283 MiB of idle private memory in this fixture. Collect an allocation trace before attributing those bytes to a particular component.

## Native notification scope

The GPUI reducer marks selected-session text and reasoning deltas as transcript-only. Those changes notify the timeline and its virtualized list. The event debugger and context inspector still need the full update when visible. Execution status, permissions, titles and session changes keep their prior paths.

Use the two release test commands above with `$env:REDCODE_BENCH_FULL_WINDOW = "1"` to request the original notification path. Set it to `"0"` to repeat with the targeted path in the same executable. This switch exists only in Windows test builds. Run four pairs per tab count, reversing the order each time. Use the opposite starting order for the other tab count.

An earlier comparison between separate builds produced 49 root notifications per run before the change and 9 after it. For the 24-tab run, median streaming CPU went from 0.155 cores before to 0.410 with a workspace typecheck running and 0.272 after it finished. Median render times were 9.75, 13.01 and 12.31 ms, respectively. Separate builds leave machine load and the code change confounded. The paired runs below keep the binary fixed and vary notification scope alone.

### Paired release runs

Each row summarizes four fresh processes. CPU and memory use interval medians. Each run checks four active sessions and 40 successive projected replies. First switch excludes the initial session load. Return latency pools 12 subsequent selections. Each selection reloads messages over loopback. Stream and render percentiles use nearest rank over 160 frames per row.

| Tabs | Scope | Root notifications | Idle / stream cores | Idle / stream private MiB | First / return ms | Render p50 ms | Stream p50 / p95 ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | Window | 49 | 0.009 / 0.424 | 43.6 / 44.6 | 58.9 / 50.6 | 11.41 | 67.0 / 233.3 |
| 8 | Thread | 9 | 0.014 / 0.410 | 43.1 / 44.7 | 45.1 / 41.5 | 10.93 | 51.1 / 134.9 |
| 24 | Window | 49 | 0.014 / 0.491 | 45.4 / 47.6 | 63.4 / 49.6 | 12.58 | 59.8 / 199.3 |
| 24 | Thread | 9 | 0.019 / 0.370 | 44.8 / 47.6 | 68.5 / 63.9 | 13.32 | 58.8 / 174.2 |

Every idle interval recorded zero root notifications. Targeting the thread removed all 40 delta-triggered root notifications per run. The nine other notifications remained. A notification is a request to update observers. It does not imply a frame was presented. All 640 projected replies in the paired experiment matched the expected text.

With 24 tabs, streaming used less CPU in all four pairs (about 25% lower median). With 8 tabs, the result split two pairs each way. Private memory was similar. The 24-tab median render duration rose from 12.58 to 13.32 ms, and median return time rose from 49.6 to 63.9 ms. The switch happens before streaming, so it also serves as a check on run-to-run noise. These results support narrower notifications. They do not establish a general latency improvement. Background compilation was especially visible in tail latency during the paired series.

## Suspended conversation history in 0.94.1

A tab switch changes the amount of history held by the client. It does not delete server history or stop the agent. Fresh conversations request the normal page (20 messages, or 40 with compact detail). Background previews hold the last ten messages. This is a count of message records, so a user prompt and an assistant reply usually occupy two slots.

- In Electron, the shared client preserves pending inbox and unacknowledged local rows in addition to the ten delivered records. It also trims new rows while a session is suspended. Returning to a synchronized transcript uses the local preview. A previously issued page cursor would skip the discarded rows, so the first upward scroll requests the newest page with room for overlap, keeps the live copy of each known ID, then follows the server's opaque cursor. A page that finishes after a switch cannot refill the suspended tab.
- GPUI previously dropped the entire conversation when switching. It now moves the last ten rows into a window-local preview for each inactive open tab. Returning displays those rows while refreshing the newest ten over HTTP, because the native client applies streamed text only to the selected thread. Scrolling near the top or choosing **Load earlier messages** requests the preceding page. Closing a tab, removing its session or changing hosts releases the corresponding previews.
- A reader who left a message outside the retained range returns to recent messages. Pending prompts, attachments and drafts have separate ownership. Very large individual messages can still occupy substantial memory.

### Store retention measurement

Run `bun script/bench-suspended-history.ts` from `packages/client` at tag `v0.94.1` to reproduce the fixed limit. This standalone fixture loads 200 synthetic sessions with 100 messages each, keeps one active and suspends the other 199. It samples the same JavaScriptCore heap after garbage collection at each stage.

| Run | Empty heap, bytes | All 20,000 messages, bytes | 2,090 retained messages, bytes | Difference, MiB |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 12,384,496 | 41,268,129 | 15,785,032 | 24.30 |
| 2 | 12,380,193 | 41,248,974 | 15,765,797 | 24.30 |
| 3 | 12,383,617 | 41,248,371 | 15,762,296 | 24.31 |

The store retained 89.55% fewer message rows. This result depends on the text payload and excludes browser processes, DOM, native memory, the server and markdown caches. The earlier desktop measurements above used two-message conversations, which never cross the ten-message limit.

### Renderer check with two 400-message conversations

The production Chromium tab-switch benchmark used long markdown and the review panel closed. A single warm return before the change took 86.6 ms to first correct content. The first post-change run took 108.6 ms, and a subsequent set of three had a median of 114.3 ms. To check whether suspension itself was responsible, a loopback test server served the same production bundle in four alternating pairs. In the control response only, the outgoing tab's suspension call was replaced in memory with a resume call. No app files were changed for the control.

| Warm return, medians across four runs | Full history | Ten-message preview |
| --- | ---: | ---: |
| Renderer JavaScript heap after GC | 39.28 MiB | 26.55 MiB |
| First correct destination | 115.5 ms | 109.6 ms |
| Stable destination | 170.0 ms | 172.5 ms |
| History requests during switch | 0 | 0 |

The heap fell in every pair, by about 12.73 MiB at the median. The stable destination split two pairs each way. Treat this as a memory improvement. The results do not establish a speedup. The measurements use CDP heap counters in the shared production renderer. They exclude Electron's main process, graphics memory and other processes.

## Adaptive history after 0.94.1

Electron and GPUI keep the selected conversation at its current depth. Each inactive tab ages independently from the moment the user leaves it. Switching back does not restore rows that have already been discarded.

| Condition | Delivered messages per inactive tab | Total rows in the 200-tab fixture |
| --- | ---: | ---: |
| Under 5 minutes | 15 | 3,085 |
| 5 to under 30 minutes | 10 | 2,090 |
| 30 minutes or longer | 3 | 697 |
| Available system RAM at or below 10% | 0 | 100 |

The totals include 100 messages in the active tab and exclude pending inputs. Both clients check age on return and run one maintenance loop per window at 30-second intervals while previews are retained. The Electron main process sends only a pressure flag. GPUI samples system RAM off the UI thread. Without a desktop memory reading, the web client uses age alone. The 5-minute window and 10% threshold are initial tuning choices.

Pressure clears delivered previews without closing tabs, discarding drafts, cancelling requests to agents or deleting server history. A tab with an evicted preview fetches a normal page when selected again. Recovery of available RAM alone does not repopulate background tabs. The Electron store keeps pending inputs and unacknowledged submissions separate from the delivered quota. GPUI keeps composer state outside the preview and synchronizes inbox state on selection.

### Store measurements

Run `bun script/bench-suspended-history.ts` from `packages/client`. Across three runs, the median JavaScriptCore heap after garbage collection was 41,285,710 bytes with 20,000 loaded messages, 17,120,156 bytes with recent previews, and 12,975,820 bytes after simulated memory pressure. The empty store measured 12,385,865 bytes. The two intermediate row totals in the table are calculated from the limits tested with controlled time. The benchmark does not measure desktop process memory.

The recent window retains 995 more rows than the fixed limit in 0.94.1. Once all inactive tabs reach 30 minutes, the same fixture holds 1,393 fewer rows than the fixed limit.

### Switching in the production renderer

The Chromium tab-switch benchmark ran once per scenario on each build using the same pair of 400-message conversations. Each cell gives milliseconds to first correct content and then to a stable destination.

| Switch | Fixed preview in 0.94.1 | Adaptive preview |
| --- | ---: | ---: |
| Cold, review closed | 400.2 / 432.3 | 569.2 / 646.3 |
| Warm, review closed | 115.2 / 163.1 | 147.5 / 231.6 |
| Warm, review resized | 278.1 / 362.1 | 289.2 / 406.8 |

All three runs were slower after the change. System CPU utilization reached 99% during the second benchmark, including unrelated builds. A single observation per scenario under different loads cannot isolate the effect of rendering five extra rows. Repeat under controlled load before drawing conclusions about latency.

### Matched previews of 10 and 15 messages

The single runs above suggested a slowdown. To isolate the recent preview size, the next comparison used the same production renderer from `a2eebc5a9` for both variants. A loopback server changed just the bundled value of `recentMessageLimit` to 10 in the control response. Both variants kept the time and pressure logic enabled. The original bundle stayed unchanged on disk.

Each of eight pairs ran the three scenarios in separate Chromium 147.0.7727.15 contexts at 1440 × 900, with one worker and alternating order between pairs. The [recorded samples](adaptive-history-2026-12-14.jsonl) include timings, retained JavaScript heap after garbage collection, and the system CPU average for each three-scenario run. All 48 scenarios passed. Each cold switch issued one history request. All 32 warm switches reused the preview without a history request. The probe observed no empty samples or previous conversation content during warm switches. Cold switches showed empty samples with both limits.

| Scenario | 10 rows, first correct / stable (ms) | 15 rows, first correct / stable (ms) | Median paired change, first correct / stable (ms) | Paired heap change (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Cold, review closed | 415.55 / 483.25 | 388.95 / 436.20 | −24.15 / −60.40 | −0.003 |
| Warm, review closed | 115.55 / 163.80 | 111.50 / 163.05 | −0.50 / −4.90 | +0.289 |
| Warm, review resized | 218.35 / 293.60 | 204.40 / 285.75 | −14.75 / −10.40 | +0.290 |

Each paired change subtracts the 10-row measurement from the 15-row measurement before taking the median. The two middle columns give independent medians. The heap values cover the renderer with two conversations.

With review closed, the paired time to see the correct answer changed by only half a millisecond at the median. Individual changes ranged from −15.6 to +7.2 ms. The larger preview retained more heap in every warm pair. System load still varied. Median CPU use was 25.25% with 10 rows and 21% with 15. Restricting the comparison to the four pairs within five percentage points of CPU use left the closed-panel result at −0.50 ms and reduced the resized-panel difference to −6.85 ms. These measurements do not establish a speed advantage for either size.

To rerun one renderer variant from `packages/app`, use the command below with a unique output directory for each run. For a paired comparison, build the two values of `recentMessageLimit` in `packages/client/src/solid/data.ts` and alternate their order. Keep traces disabled during timings. The reporter records per-scenario metrics in `tab-switch-benchmark.jsonl`. The system CPU column in the linked data comes from sampling the host before and after each three-scenario run.

```powershell
$env:PLAYWRIGHT_BUILD = "1"
$env:OPENCODE_PERFORMANCE_MEMORY = "1"
$output = Join-Path $env:TEMP ("redcode-preview-" + [guid]::NewGuid())
bunx playwright test --config e2e/performance/playwright.config.ts timeline/session-tab-switch-benchmark.spec.ts -g "review closed|review resized" --workers=1 --retries=0 --reporter=line,./e2e/performance/tab-switch-reporter.ts --output $output
```

### Native preview drawing

Four independent Windows release test processes used the same Markdown as the Chromium benchmark. Each GPUI process drew two warm-up pairs, then 20 measured pairs. Each pair contained both sizes and each size appeared equally often in both tabs. The test checked the last answer in the projected destination after every draw. It measures projection and rendering in a headless window. It excludes the click, network refresh and physical display presentation.

| GPUI process | 10 rows, median ms | 15 rows, median ms | Median paired change, ms |
| --- | ---: | ---: | ---: |
| 1 | 6.96 | 6.82 | +0.07 |
| 2 | 10.20 | 11.25 | +0.58 |
| 3 | 6.06 | 5.92 | +0.28 |
| 4 | 7.95 | 8.56 | +0.62 |
| All 80 pairs | 7.22 | 7.60 | +0.45 |

**Decision.** Keep 15 recent messages on both desktops. Five additional messages are available immediately. The paired cost was about 0.29 MiB of renderer heap across the two conversations and 0.45 ms per GPUI draw. The closed-panel renderer measurements showed no consistent latency penalty. Keep the reductions to 10 after five minutes and three after thirty minutes, and retain the existing pressure behavior. These results cover two long conversations. They cannot predict total memory use with many recently visited tabs.

To reproduce the native measurement from the repository root in PowerShell, export the last 15 rows of each renderer conversation. The test reads the fixture from a temporary file and uses isolated preferences.

```powershell
$env:REDCODE_PREVIEW_FIXTURE = Join-Path $env:TEMP ("redcode-previews-" + [guid]::NewGuid() + ".json")
$env:REDCODE_DESKTOP_PREFS = Join-Path $env:TEMP ("redcode-prefs-" + [guid]::NewGuid() + ".json")
$env:RUST_MIN_STACK = "16777216"
Push-Location packages/app
try {
  bun -e 'import {messages} from "./e2e/utils/markdown-sessions"; await Bun.write(process.env.REDCODE_PREVIEW_FIXTURE, JSON.stringify(Object.entries(messages).map(([id, rows]) => [id, rows.slice(-15)])))'
} finally {
  Pop-Location
}
cargo test --release --locked -p redcode-desktop-gpui --bins multi_session_bench::preview_frame -- --ignored --nocapture --test-threads=1
```

## Follow-up

Profile retained Electron tab and session data with access to an allocation trace. Validate the GPUI change with a packaged window, including the debugger and context panel, and measure display presentation under a live stream. Keep the two transports separate in the report.
