# Computer Use and monitoring in Redcode Desktop

Rune and GPUI expose the same Computer Use operations. The connected Redcode service owns the tool, checks the selected host and authorizes each run. The [earlier desktop review](desktop-home-computer-use-2026-12-15.md) describes the upstream features and provider bridges.

## 1. Manage access from the Agent Command Center

Open **Agents → Agent Command Center → Computer Use**. In Rune the command is also available through **Ctrl+Shift+P**. Check the host name and platform before taking action. A remote connection describes the server machine. Opening Home and inspecting a host are read-only operations.

| Action | Service operation | What changes |
| --- | --- | --- |
| Open or refresh | GET `/api/agent-tools` | Show the connected host, support, installation, command availability, settings and latest diagnosis. |
| Install or diagnose | POST `/api/agent-tools/computer-use/install` or `/probe` | Installation requires confirmation. Diagnose explicitly checks the installed command. Read back the new state. |
| Enable or disable | POST `/api/agent-tools/config` | Confirm a service-wide setting. Preserve custom commands and timeouts. Revoke existing grants separately. |
| Start with Computer Use | POST `/api/harness/runs` | Confirm the host, project and driver. Use default permission mode. Check the returned run ID, capability and host. |
| Revoke Computer Use | DELETE `/api/harness/runs/{id}/computer-use` | Confirm the specific run and host. The service closes that bridge and cancels outstanding Computer Use calls. Verify the response and reload the run. |

The [shared Rust module](../../apps/shared/computer_use.rs) owns readiness, available actions, consent text, request construction, run identity and activity reduction. Both clients fetch a fresh snapshot before changing host settings or starting a run. A changed setting or project requires review. If a reply is lost, refresh before retrying. A provider can still reject a request if its own configuration is unavailable. No login, device enrollment or external model discovery runs on startup.

The [GPUI adapter](../../apps/desktop-gpui/src/agents_hub/devices.rs) uses [redcode-client](../../crates/redcode-client/src/client.rs) and discards responses from older connections. The [Rune adapter](../../apps/desktop-rune/devices.rs) uses the desktop job queue and checks the current dialog, service and request before applying a result. The [harness](../../packages/server/src/harness.ts) and its existing Codex, Claude, ACP and Antigravity integrations enforce access. UI state cannot authorize a call.

## 2. Read activity and monitor resources

Choose **Live activity** in the Agent Command Center, under **More** in Rune. Open a run and choose **Tool activity** for a single agent. **All**, **Running** and **Problems** select the latest known state per tool call. The latest 40 matches from the 80 most recent calls appear first. Stopped and failed calls count as problems. The number prefixed with # is the original event cursor. A host marked **bound** may be idle. The view shows tool lifecycle events. Screen video, pointer movement and application identity are outside this feed.

The [admin-only handler](../../packages/server/src/handlers/harness.ts) exposes `GET /api/harness/tool-activity`. The first request returns immediately. An optional `runID` scopes the query. On subsequent requests, the client sends the last snapshot hash as `cursor`. The [harness](../../packages/server/src/harness.ts) wakes pending requests when a tool starts, completes or is abandoned. Using a hash lets an update to an existing event wake the view even if the event number stays the same. Only a run ID, driver, tool ID, name, status and event number leave the projection. Arguments, outputs, screenshots, file diffs, prompts and tickets stay outside it.

Each visible panel keeps one pending request. A six-second heartbeat renews quiet connections. The 120 ms rearm delay limits bursts. Loss of connectivity clears the live state and retries after four seconds. GPUI aborts the request when leaving the center. Rune ignores superseded replies and suspends rearming when hidden. A restored view obtains a fresh snapshot. Calls are identified by both run ID and tool ID. Use the bundled service or a compatible remote server. Earlier servers show the offline state.

On Home, choose **Lines** or **Squares** in the resource history. Rune places this under **Memory & Hosts → Details**. The desktop, service and host have separate counters. Both views retain up to 48 samples at five-second intervals. CPU uses the host percentage. The square charts normalize each memory series to its own peak, so compare absolute values using the labeled counters. GPUI also plots host memory history. Rune leaves missing samples blank and GPUI uses a muted column in square mode. Period and model filters apply to activity reporting, independently of the resource sampler. Home stays separate from New session.

## 3. Browse and review selected context on Windows

In Rune, choose **New browser tab** in the command palette or **More → Browser tab** in the Agent Command Center. In GPUI use the globe in the tab strip, the Command Center toolbar or **Preview** in the browser inspector. Choose a conversation or select the active Browser tab to return to the underlying page. **›** cycles multiple browser tabs and **×** closes the displayed tab. Browser tabs belong to one window and stay out of saved sessions, history restoration and draft creation.

The [shared tab owner](../../apps/shared/browser_tabs.rs) starts the [Rust WebView2 host](../../apps/desktop-preview/src/workspace.rs) as a native child of the foreground Redcode window. Each tab has a separate process and temporary profile. Rune reads the panel bounds from its layout and GPUI uses the workspace content prepaint callback. The parent sends normalized rectangles over an inherited input pipe. Zero bounds hide both views while retaining the current page and draft. Closing the tab ends the pipe and releases the views. Navigation and page content stay inside the browser process. The browser has no agent-control endpoint and does not import a personal browser profile.

Enter an HTTP or HTTPS address. Use the expandable toolbar to navigate or reload. Select text, choose **Quote selection**, review the draft and choose **Copy context**. Paste it into the intended conversation yourself. No message is sent automatically. A quote is limited to 2,048 characters and the draft to 4,096. A change of address clears the draft. Copied source links omit query parameters and fragments. Review the path and quoted text for sensitive content.

Two WebViews separate the [trusted toolbar](../../apps/desktop-preview/toolbar.tsx) from page content. Only the toolbar has a command channel. Network pages run in a separate private browser context. The host denies popups, downloads and permission requests in the content view, rejects non-web destinations and URLs containing credentials, and ignores stale selection replies after navigation. Temporary profile cleanup is best effort when the window exits. The host follows the [WebView2 guidance for native bridges](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security).

## 4. Windows background interaction findings

A [local WinForms experiment](../../apps/desktop-preview/test-background.ps1) used two fields and buttons belonging to its own process. It checked the foreground window and activation events. Each slot had its own indicator and click count. Results apply to this fixture on the tested Windows machine.

| Experiment | Observation | Product decision |
| --- | --- | --- |
| UI Automation ValuePattern.SetValue | The target came to the foreground. | Do not promise background typing for arbitrary apps. |
| UI Automation InvokePattern.Invoke | The button provider also activated the target. | Do not fall back to simulated system clicks. |
| Cooperative updates, button actions and UI Automation readback | Both fields retained distinct values. Both buttons fired once. The fixture stayed inactive. | A cooperating application can handle named operations and draw independent logical indicators. |

The repeatable test keeps only the cooperative path. It does not create independent system pointers or prove simultaneous control of third-party windows. Redcode ships no global input hook or new background-control driver. Before exposing a background mode, require an explicit target capability, per-run revocation, a focus-loss policy and validation against each supported application. Keep ordinary provider-controlled input labeled as desktop control.

## Design system coverage and requests

The web and GPUI receipts point to v2026.12.43. The [Rune token generator](../../apps/desktop-rune/home.ts) checks the kit revision. Rune uses native controls, its own drawing primitives and the shared behavior. JSX and GPUI elements require their respective renderers.

| Surface | Reused today | Requested kit improvement |
| --- | --- | --- |
| Host access and consent | GPUI ApprovalPrompt and Alert. Rune Callout and action buttons. | A host access panel combining readiness, service scope, run scope, pending state and revoke confirmation. Compose existing approval components. |
| Tool activity | GPUI DashboardFilters, Text and StatusIndicator. Rune action rows with Badge. | An activity item keyed by call ID, with in-place status changes and optional app identity when the service supplies it. |
| Monitoring | GPUI ToggleGroup, TimeSeries monitor and Heatmap. Rune native line and square plots. | A compact square time-series mode with fixed bounds, gaps, time labels and keyboard-readable sample values. |
| Compact controls | GPUI ExpandableToolbar. Rune More and Less. Web ExpandableToolbar, Prose, Alert, Button, Input and Textarea with the application theme. | A supported Rune adapter for toolbar expansion, filters, timelines and plots. A shared browser address and quotation pattern for the web kit. |
| Background status | Two independent logical indicators in the test fixture only. | A per-agent target indicator with a focus warning, paused state and explicit stop action. Tie visibility to actual capability and event data. |

### Reading the Command Center

Each row gives the action name the strongest weight. A status label shows the outcome in words and color. The secondary line shows the surface and event number. The overview also identifies the agent and run. Filtering to a single run removes that repetition. Raw arguments, screen content and tool output stay outside this view.

Connection failures replace the live summary with a warning. **Retry now** requests a fresh snapshot. The panel also retries automatically. Retrying a read never repeats a Computer Use action. The approval prompt identifies the requested change before the user can approve it. Canceling the request leaves the current permission unchanged.

A browser selection appears as literal text in a removable block quote. The source label excludes the query and fragment. The note stays editable separately. **Copy context** puts the source, quoted passages and note on the clipboard in that order. Every quoted line includes a Markdown quote prefix. The 4,096-character draft budget includes these prefixes and separators. If a passage cannot fit, the toolbar keeps the existing draft and explains how to shorten the selection.

## Verification

Run these commands at the repository root on Windows with Bun, the pinned toolchains, WebView2 and an extracted native package. Set `REDCODE_TEST_NATIVE_PACKAGE` to its directory first.

```powershell
cargo +1.100.1 test --locked --release -p redcode-client --test device_access --test home_metrics
cargo +1.100.1 test --locked --release -p redcode-desktop-gpui --bin redcode-desktop -- agents_hub:: tests_headless:: --test-threads=1
cargo +1.100.1 test --locked --release -p redcode-preview
bun x tsgo -p apps/desktop-preview
Push-Location apps/desktop-preview
bun test context.test.ts
Pop-Location
bun apps/desktop-rune/device-smoke.ts
bun apps/desktop-rune/home-smoke.ts
bun apps/desktop-rune/smoke.ts --cold-start
powershell.exe -NoProfile -NonInteractive -File apps/desktop-preview/test-background.ps1
pwsh -NoProfile -NonInteractive -File apps/desktop-preview/test-workspace.ps1 -Preview (Join-Path $env:REDCODE_TEST_NATIVE_PACKAGE 'redcode-preview.exe')
$preview = Join-Path $env:REDCODE_TEST_NATIVE_PACKAGE 'redcode-preview.exe'
$check = Start-Process $preview -ArgumentList '--self-test' -WindowStyle Hidden -Wait -PassThru
if ($check.ExitCode) { throw 'Browser preview check failed' }
```

The browser check uses a real hidden WebView2 pair and a local page. It verifies the toolbar, the absence of the toolbar bridge on the page and a quote appearing separately from the editable note. The Rune device scenarios use a temporary service with simulated agent routes. The server bridge tests use simulated providers. A real device run remains an explicit opt-in exercise on a dedicated test host. Verify the named host, consent, a single harmless operation, revocation and rejection of a subsequent call. Check that an unrelated run continues.

### Windows preview results

| Check | Result on December 15, 2026 |
| --- | --- |
| Rune | The activity fixture models two agents reusing one call ID and a status change at a fixed event number. Offline, automatic reconnect and manual retry checks passed. Cancel and the default Enter action issued no writes. Explicit approval launched one simulated run. Screenshots and element trees are under `target/native-devices` and `target/native-home`. |
| GPUI | Seven agent tests and four headless tests passed. A loopback server verified replacement of running status and suspension on leaving the center. The memory profiling benchmark is ignored by default. |
| Browser | A hidden WinForms workspace verified native child placement, hiding, restoring the same handle, resizing and shutdown. The WebView2 self-test verifies quoting. The expanded toolbar and quoted note fit widths of 320, 400, 441, 480 and 1,080 px in Edge. A long URL and a selection without spaces fit the 320 px view. Removing a quote kept the editable note. |
| Backend | Eight provider and bridge tests passed with simulated tools. They cover binding, calls, cancellation, revocation and denial when no provider is available. |
| Distribution | Both Rust clients located the same session on an isolated service. Rune recovered from a delayed health check and a transient 503. The installer and deep-link tests used temporary roots. All twelve entries of the local x64 archive passed SHA-256 verification. |
