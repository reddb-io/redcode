# @reddb-io/redcode

## 0.94.5

### Patch Changes

- Fix the first Task Planner preview in newly opened directories by waiting for model providers to finish loading. Recover from brief worker disconnects during checkout preparation and result collection without dispatching duplicate tasks.
- Use public Codex, Claude Agent SDK and Antigravity interfaces across Rune and GPUI. Retire legacy ChatGPT grants without deleting them, require supported Claude SDK billing at launch and show setup guidance in both desktops.

## 0.94.4

### Patch Changes

- Review and apply actions to multiple sessions, create one-time, interval, weekday and MCP event automations, inspect run history and manage worker environments in Agents. Compare daily session counts with token usage or spend. Display worker batch actions in GPUI and keep the Rune Home dashboard stable when telemetry changes.
- Identify Redcode as a fork of OpenCode in the README and link to the original project from Settings → About on Rune, GPUI and the web.
- Add Task Planner to Rune and GPUI. Preview distributed assignments, run dependent tasks in isolated worker checkouts, resolve conflicts and review a verified combined commit before applying it.
- Plan distributed work with a connected model in Rune and GPUI. Review the strategy, let the coordinator adjust worker assignments between waves and request a corrective plan when checks fail.
- Start on Home without creating a default project or draft. Show Redcode branding in new sessions and on the connection screen. Queue an instruction for multiple agents and retry failed deliveries in Rune. Preview symbol renames across files, then review and save each draft.
- Open all twelve Agents areas from the Rune navigation rail. Filter sessions, review pending requests, inspect tasks and worktrees, manage automations and worker batches, and track usage and resource consumption. Rune and GPUI now share the area catalog, worker approval rules and revision checks for task integration.
- Create and edit revisioned project recipes, restore archived Git worktrees, and manage worker-specific memory captures from Agents in Rune and GPUI.

  Use Bun's native heap snapshot writer for DevTools captures and finish saving capture metadata before enabling deletion.

- Make agent actions and status easier to scan in Rune and GPUI. Show explicit Computer Use approvals and let users retry an offline activity feed. Keep browser quotes separate from editable notes and preserve multiline quotes when copying context.
- Manage Computer Use access from the Rune and GPUI command centers, filter tool activity, and switch Home resource charts between lines and squares. Add a shared Windows browser preview with an isolated profile and explicit annotation sharing.
- Ship Rune and GPUI together in desktop archives for Windows, macOS and Linux glibc. Both clients handle late service registration, session links and the same idle history thresholds. Windows follows the selected client for projects and drafts. Use `redcode desktop --refresh` to register the selected client on Linux.

  Open Agent Command Center in Rune to inspect runs and respond to pending requests. Search saved files, text, symbols, outlines and diagnostics from the native palette and jump to a matching line.

- Keep Home visible on repeated visits in Rune and GPUI. GPUI opens the dashboard when there is no saved selection, keeps conversations in their tabs and opens connection management from Server. Group project and worktree filters together on Home to make room for connection status in narrow windows.

  Direct desktop feedback and bug reports to Redcode. Update the web and GPUI design system kits and Rune Home tokens to v2026.12.44.

- Answer conditional questions for sessions and workers directly in the Agents Inbox on Rune and GPUI. Explore daily spend, tokens and steps as lines or squares, check provider limits and review recent host CPU and memory trends.
- Install Rune and GPUI together from the full Windows x64 archive with the new Rust setup program. The package runs without Electron. Setup manages the Start Menu shortcut and `redcode://` links for the current user. Launching a portable Windows desktop no longer replaces the installed link handler.
- Keep Home, Server, Agents, Settings and Help available in the Rune desktop rail while the session menu opens and closes. Group sessions by project or attention, search existing sessions and start a draft without leaving the workspace. Rune and GPUI share navigation labels, icons and session menu width limits.
- Preview recently visited tabs with Ctrl+Tab in Electron and GPUI. Release Ctrl to open the destination or press Escape to cancel. Jumping back to the latest message after reading a long conversation frees older pages for later retrieval.

  Fold delegated runs in Agent Command Center while keeping pending child decisions visible. Search and filters reveal matching runs. Distinguish approvals, plan reviews, questions and background waits. Keep keyboard selections visible in Windows contrast themes in Electron.

  Queue Antigravity instructions while a permission or question is open, keep duplicate choice labels readable and expose explicitly bound desktop tools directly to compatible Antigravity versions.

- Open Redcode Desktop with Rune on Windows x64. Use `--rune` or `--native` (GPUI) for a single launch. Rune uses Redcode's local service and a separate window profile.
- Show session activity, model filters, memory, host health and Computer Use bindings on the Rune Home screen. Share reporting periods and host resource calculations with GPUI. Keep the minimal composer behind New session.

  Fix missing Rune sessions by using the Redcode archive filters for recent sessions, project lists, mentions and archived conversations.

- Keep browser previews in Windows workspace tabs and follow live tool activity across agent runs in Rune and GPUI.

## 0.94.3

### Patch Changes

- Keep Changes, Terminal and the workbench toggle within reach while grouping secondary conversation and layout actions into expandable toolbars in Electron and GPUI. Narrow web panels use compact menus and phones keep their existing More drawer.
- Use the design system's density and spacing for desktop navigation in Electron and GPUI. Collapse the sessions menu from its floating edge button without hiding the navigation rail. The menu remembers its width and the mobile drawer remains independent.

## 0.94.2

### Patch Changes

- Keep the latest 15 messages when switching tabs in Electron and GPUI. Inactive tabs shrink to 10 messages after five minutes and three after thirty minutes. When available system memory falls to 10% or less, release inactive previews and fetch a fresh page on return. Drafts and pending messages stay available.
- Update Electron and the native Rust desktop to Design System v2026.12.35. GPUI controls now follow the same motion settings as web controls, with clearer focus outlines and a bundled loading indicator.
- Make the Settings shortcut available as soon as the application shell is ready, even while the initial view is loading.

## 0.94.1

### Patch Changes

- Follow delegated CLI runs in the Agent Command Center on Electron and GPUI. Filter by activity or pending decisions, inspect native subagent calls and queue a shared instruction for selected runs. Retry failed destinations independently. Keep drafts, partial answers and the reading position when switching runs.

  Handle multi-field questions and session approvals in GPUI. Track active work across windows and resume delivery after interrupting a managed Codex thread. Both desktops use Design System v2026.12.34.

- Avoid rereading loaded sessions when checking subagent activity in Electron. Keep streamed text and reasoning updates in the GPUI thread view when other panels do not need them.
- Open a provider's usage limit directly from its executor card in Electron and GPUI. See the selected account, model, percentage used and reset time. Return to the same reporting period and keep the Electron dashboard's project and chart filters.
- Open source files directly from Agent Review in Electron and GPUI. Move between files, navigate verified changes, comment on a line, or revert a change into an editable draft. Undo, redo and optionally keep a local copy for recovery after restart. Compare conflicting edits side by side and choose a new base before saving explicitly.

  Open workspace files in tabs, see unsaved edits and jump to matches in saved files. Use a connected language server to find symbols, explore the current file outline and navigate diagnostics.

  Both editors highlight source code and offer optional live checks for local buffers. Select an issue to jump to its line. Checks include unsaved edits and run separately from the agent's language server.

  Use F12 for definitions, Shift+F12 for references and Alt+Left or Alt+Right to retrace your jumps. Hover over a symbol or select Symbol info to inspect its type and documentation. F2 previews a rename across files and opens the changes as drafts for individual review and save.

- Select a range of sessions, pin or unpin the selection, and confirm a batch archive in the desktop sidebar. Busy sessions and sessions with pending input stay available. Retry only the remaining items after a partial failure. Search subagents by title, agent or folder and jump back to their parent session.
- Keep the draft selection and pending file uploads with their original conversation when switching desktop tabs. Preserve the reading position in the native app, isolate saved tabs by server and let users copy unsent text after a remote deletion. Fix sidebar resizing and cursor placement after redoing a multiline paste.
- Keep the last ten messages when switching away from a conversation. Return to the recent replies immediately and scroll up to retrieve earlier messages in Electron and the native desktop.

## 0.94.0

### Minor Changes

- Organize conversations into shared groups and open individual threads in separate desktop windows. Search terminal output, inspect subagents and keep drafts separate while switching runs. Select workspace MCP servers for ACP and Antigravity, resume confirmed exits without replaying admitted messages, and receive live goal updates in ACP clients. The Rust desktop now respects per-run steering support and preserves unsent input on failure.

  Track live turn budgets and pause, resume or remove goals in the Rust desktop. Load independent session data concurrently. Recover missing text from Codex completion events and show retry notices for the affected thread. Discover skills from enabled user-installed Claude plugins in local marketplaces and refresh edits from the source folder.

  Share an explicitly bound desktop with a local ACP or Antigravity agent that supports HTTP MCP. Each run has its own endpoint and revoking access closes it.

  Build a smaller native executable by default. The desktop batches background title redraws while keeping updates to the selected conversation immediate.

- Try the native Rust desktop beta with `redcode desktop --native` on Windows x64 full installations. Electron remains the default. Use `--electron` for one launch or `--default native|electron` to save your choice. The launcher falls back to Electron if the beta cannot start.
- Search older sessions from Home in the Electron and Rust desktops while keeping local matches available. Match words in any order across titles, directories, agents and thread groups. Results show the title and workspace details on separate lines.

  Use `redcode session list --search "scroll fix"` in the current project or add `--all-projects` for the selected server. In the terminal picker, a late history response preserves live matches. Reloading a partially written `cli.json` keeps the last valid settings.

  Reduce repeated work in both desktop tab bars while preserving shortcut order when sessions are still loading.

### Patch Changes

- Keep the desktop and web UI in English regardless of saved language preferences. Show environment hints only for environment connections and track each subagent's own activity.

  Use the connected ACP agent's resume capabilities and the Antigravity CLI's steering support. Keep a turn open while follow-up prompts are pending and require an exact option for Antigravity questions.

## 0.93.0

### Minor Changes

- Add an ACP client harness runtime adapter (`driver: "acp"`) so Redcode can configure, probe, run, resume, and delegate work to any external ACP-compatible coding agent alongside Claude Code and Codex.
- Add first-class Google Antigravity CLI harness integration (`driver: "antigravity"`) over ACP v1 (`agy acp`), including a managed SHA-512 verified CLI installer, Google OAuth sign-in flow, official `agy usage --json` 5-hour and weekly quota tracking, interactive question routing, and full UI support across Electron and the native Rust GPUI desktop beta (`apps/desktop-gpui`).

  Port major performance optimizations across Electron and Rust GPUI (rAF scroll and SSE coalescing, SQLite fast-path draft storage, bounded terminal scrollback and caches, unified Design System density and control sizing) along with upstream resilience and DX improvements: enriched ACP approval cards with real file paths, commands, and security warnings; default remote MCP connection pooling (`pool: false` opt-out); `ui://` MCP App resource catalog filtering; OpenAI structured refusal `content-filter` handling; password-protected PDF detection and Gemini native audio/video `read` support; plan-limit quota detection without retry loops; 25-second persistent PTY WebSocket keepalive; automatic Keep-Awake locks while agents run; per-session composer undo/redo history preserved across tab switches; `tok/s` burst spike suppression; and partial `.git` directory guards.

- Add autonomous PR review workflows: a dedicated read-only `review` built-in agent, portable `Review.Report` schema, `AutonomousReview` prompt builder/parser with `present_view` + `checkpoint` gating, and the `redcode review` CLI supporting local reviews, Worker Pool offloading (`--worker`/`--tag`), and durable Automation PR watchers (`--watch`).
- Add Kubernetes/Pod standalone mode (`--standalone`, `--token-file`, `--health-port`) to `redcode workers connect`, unlock concurrent batch dispatch and reverse-tunnel invitation UX in Desktop Workers, and include a multi-arch ARM64/AMD64 Kubernetes worker deployment bundle (`deploy/k8s-worker/`).
- Add the `present_view` inline sandboxed HTML/SVG widget tool and the structured `checkpoint` review card tool with native thread dock, ACP elicitation support, and immutable timeline receipts.
- Enable continuous slot-level multi-batch worker scheduling (removing the single-batch global bottleneck and allowing idle workers to join or leave mid-run) and add outbound reverse WebSocket worker tunnels (`/api/workers/tunnel` + `redcode workers connect`) with scoped worker reconnect tokens for NAT and Kubernetes workers.
- Update the shared Design System across both React and Rust GPUI, including unified spatial density tokens, motion levels, and regenerated Design Mode styles.

### Patch Changes

- Connect `redcode acp` to the managed background service by default (adding `--server` and `--standalone` flags) so editor sessions share live state with Desktop and TUI without spawning competing local servers. Replace unconditional 5-second TUI sidebar polling with live SSE event invalidation, skip write-lock fencing transactions on unfenced interactive sessions, serialize coordinator worker recovery against the observation pump, and clean up Claude harness streamed-message tracking on abnormal run exits.
- Emit ACP `plan` updates from `SessionTodo` (live and on `session/load`) and publish Redcode branch/goal/design context metadata on ACP session attach. Upgrade thread decision cards with optional rationale, trade-offs, evidence badges, `1-9` keyboard shortcuts, and structured timeline receipts using the shared Design System agent primitives. Add the `ask_form` tool so agents can collect typed structured inputs (`boolean`, `number`, `integer`, `string`, `multiselect`) natively across Desktop, Web, TUI, and ACP.

## 0.92.16

### Patch Changes

- Create new managed worktrees in dated, per-repository directories under ~/.red/worktrees. Run `redcode worktrees list --all` from any directory to inspect linked checkouts, last activity and estimated reclaimable space across local projects.

## 0.92.15

### Patch Changes

- Explain detached panes and browser proxy failures to the agent. Open read-only MCP App views directly from completed tool calls on desktop, with isolated rendering and the same textual result available on other clients. Preserve interrupted MCP writes across reconnection without resending them automatically.

## 0.92.14

### Patch Changes

- Teach agents to inspect dashboard settings and verify filtered results. Include the actual browser response in direct tool calls and preserve tool failures for Codex and Claude.

## 0.92.13

### Patch Changes

- Route fixed-choice answers in agent clarifications through the Design System’s A2UI decision contract and submit the existing session answer.

## 0.92.12

### Patch Changes

- Show worktrees and their pending conversations in Home immediately after adding a project, including conversations started in subdirectories.

## 0.92.11

### Patch Changes

- Filter Home activity and conversations by project, worktree and period in the desktop and web apps. Worktree attention counts include sessions opened in subdirectories and link to the matching conversations. Update the shared Design System calendar to v2026.12.14.

## 0.92.10

### Patch Changes

- Filter Home session activity by period and project on desktop and web. Expand the breakdown to see daily steps and the most-used models.
- Open project-scoped running conversations and pending user requests from Home, including child sessions. Select a model to see the conversations where it responded during the displayed period.
- Refresh the web and desktop Design System and reorganize delegation review around the parent check, current attempts and earlier responses. Keep execution logs and identifiers available on demand.

## 0.92.9

### Patch Changes

- Inspect active and superseded delegations, open each child's response, compare reported differences and see which parent integration test was accepted in the desktop, web and terminal task panels.

## 0.92.8

### Patch Changes

- Preserve the selected Codex reasoning effort when opening or resuming a thread. Runs without an explicit selection use the effort reported by their Codex profile. Local connections also verify the original thread identity before delivering input.
- Keep a cancelled subagent attempt interrupted when its final response races cancellation. Retrying a task can use a new attempt while the parent retains the original result across server restarts.
- Reconcile Codex and Claude deliveries against a shared task and require its parent integration check to pass before accepting the result.
- Keep long native subagent reports compact in the parent conversation and link back to the original child message. Recovered background jobs use the same excerpt format.

## 0.92.7

### Patch Changes

- Show live Codex and Claude waits and permission requests on the matching child in the parent conversation on desktop and web. Each child shows delivery after its result reaches the parent.

  Delegated executors now receive the verified canonical checkout path on Windows, so a difference in the spelling of a session directory can no longer prevent admission.

## 0.92.6

### Patch Changes

- Handle Windows drive-letter casing when discovering project instructions and report ACP startup failures to the editor before prompt delivery.

## 0.92.5

### Patch Changes

- Expose nested agent sessions, tool calls, and approval requests to editors that advertise ACP v1 subagent support.

## 0.92.4

### Patch Changes

- Reduce peak memory and CPU use when the desktop and web clients receive large, fragmented session events.

## 0.92.3

### Patch Changes

- Place the close button inside each closable workbench tab and emphasize it on hover and keyboard focus.

## 0.92.2

### Patch Changes

- Keep the session filter, search button and new-session plus on one compact row in the sidebar.

## 0.92.1

### Patch Changes

- Open live Creator plugin panels beside Browser and choose project or server scope when installing a package. Connect the Candinator Inspector 0.2.0 panel to its installed reader.

  Plugin authors can set shortcut and placement defaults. Users can customize the button, color, icon and opening area for each installed panel.

- Move the desktop sidebar toggle to the title bar, immediately before the back and forward buttons.

## 0.92.0

### Minor Changes

- Move new sessions and search into the sidebar, put Server above Agents on the rail, and cap displayed metric and price precision at three decimal places.

## 0.91.16

### Patch Changes

- Reduce CPU and memory when experimental context curation selects older read-only messages by stopping once its candidate window is full.
- Reduce memory and CPU use when converting large web pages to Markdown by clipping text directly at UTF-8 boundaries.
- Reduce backend memory and CPU use before tool calls by converting recent results to text only when the repetition detector needs to compare them.
- Lower memory usage when importing large Claude Code sessions and subagents by decoding JSONL one line at a time and releasing unused raw tool logs.
- Reduce memory and CPU when reading shell output by filling one page buffer directly from the captured log file.
- Reduce backend memory when compacting oversized context by finding excerpt boundaries without materializing all Unicode characters.

## 0.91.15

### Patch Changes

- Review, install, test and activate a published Creator server plugin directly from its conversation on Desktop and Web.

## 0.91.14

### Patch Changes

- Reduce memory and CPU when preparing previews of large tool results by scanning line boundaries without building an array of every line.

## 0.91.13

### Patch Changes

- Keep shared paths in project tooltips and let users rename sessions inline from the sidebar menu or with F2.

## 0.91.12

### Patch Changes

- Reduce CPU and memory when preparing progress checks by formatting only the recent tool calls included in the summary and clipping evidence at Unicode boundaries.
- Reduce CPU and memory during subagent result reviews by formatting only the recent tool calls included in their evidence.

## 0.91.11

### Patch Changes

- Open Design in the desktop session's main workspace with a single header, an interactive preview and optional side-by-side conversation. Place notes, revision controls and verification on demand, with contextual phone and presentation controls.

## 0.91.10

### Patch Changes

- Reduce server work when listing persistent terminals for a session by building response objects only for matching terminals.
- Reduce backend memory when listing a session's persistent terminals on Windows x64 by filtering the inventory before it leaves the terminal daemon.
- Keep Design review drafts separate in each tab and restore drafts saved before the upgrade.
  Keep signed Design review links on the configured HTTPS origin when launching through a reverse proxy.

## 0.91.9

### Patch Changes

- Preserve skill reload instructions and work references across context compaction, and surface native Codex and Claude compaction events.

## 0.91.8

### Patch Changes

- Search older conversation pages from the TUI, fit long tool labels in narrow timelines, and bound the text returned by grep.

## 0.91.7

### Patch Changes

- Publish the first interactive design sooner and verify feedback in the background with a distinct review status.

## 0.91.6

### Patch Changes

- Reduce memory and elapsed time when receiving fragmented persistent terminal frames.

## 0.91.5

### Patch Changes

- Resume idle Codex threads with their original ChatGPT account and model after a Windows server restart. Confirm that the previous processes have stopped before reattaching and keep unfinished turns out of automatic recovery.

## 0.91.4

### Patch Changes

- Keep browser site data across desktop restarts when enabled from Browser options. Each profile belongs to one conversation and server account on this device. You can turn it off and clear the saved site data while keeping the tabs.
- Use saved Sign in with ChatGPT accounts in the Codex app-server. Keep native threads attached to their original account, model, and isolated Codex profile when they resume.
- Honor the ChatGPT OAuth renewal window and show actionable diagnostics when a saved ChatGPT connection fails to refresh.

## 0.91.3

### Patch Changes

- Carry the same conversation from Design into Plan on design approval, and into Build on plan approval. Prepare Build worktrees outside the session inbox lock and preserve newer user steering at the handoff.

  Keep fully denied tools out of the model's catalog when a narrower denial follows a blanket denial.

- Preserve complete lines in structured file reads, label previews separately, and show the match count when a grep excerpt covers only part of a matching line.

  Restore MCP catalog notifications after a dropped modern subscription and release native Bun PTY handles when shells exit on their own.

## 0.91.2

### Patch Changes

- Show Plan approvals as Markdown in the desktop and web conversation. Long plans scroll within the review, with Execute, Refine, and Dismiss available below the content.

## 0.91.1

### Patch Changes

- Keep the saved agent, model, and reasoning effort in desktop, web, and TUI sessions when the agent catalog is incomplete.

  Identify direct API keys and ChatGPT subscriptions during connection setup, and label the Codex and Claude Code executors as native CLIs.

  Show the executor, account and host next to the model, surface Codex startup and approval waits, and distinguish a rerouted turn from the session's selected model. Use the Claude Agent SDK with supported Claude Code installations while retaining older CLI, project and provider compatibility.

## 0.91.0

### Minor Changes

- Recover interrupted model streams even when a successful response carried a stale retry hint. Avoid reloading local plugins for changes inside Git metadata and installed dependency directories. End stale MCP event subscriptions when their connection changes.

  Keep the TUI model picker responsive with large catalogs and add Find in conversation via `/find`. Search earlier conversations in the current project with an explicit history grant, and preserve subagent references through compaction and project moves.

  Release finished Claude delegation processes when idle and resume the saved Claude session if a follow-up arrives.

### Patch Changes

- Open Agents → Automations in desktop or web to see schedules across connected servers, including their target sessions, triggers, and next runs. Pause, resume, and remove schedules from the same screen. The overview loads on demand and recognizes older servers, where schedules remain accessible in each session’s Delivery panel.
- Redcode Desktop explains on the first user-initiated quit that the local server can stay running. Open Preferences → Quit options any time to keep the server running or explicitly stop the local instance started by this desktop. Servers started separately and external connections remain available to their other clients.
- Refresh the shared server model catalog from the Desktop, web, TUI or CLI, and see its source and last successful update. Restore daily GitHub mirror updates.

  Accept the latest models.dev V2 tool-update capabilities and keep the GitHub mirror readable by older Redcode servers.

- Improve prompt caching and native compaction across Responses routes. Speed up patches for new and emptied files and reuse MCP connections with equivalent settings. Scope web fetch permissions by origin, improve MCP fallback, preserve timeline focus, restore unanswered prompts when interrupted, recover child-session permissions after reconnect, and show session attention on the Windows taskbar.

  Opt in to verifiable MCP skills by setting `skills: true` on the MCP server. Code Mode asks for permission when loading a new skill version.

  Virtualize the full model picker and create MCP Events automations in Delivery or the TUI `/automation` command. The server resumes MCP push streams from their saved cursors and deduplicates replayed events.

- Keep malformed background-service settings intact and identify the invalid fields without printing credential values. Include the request method and endpoint in generic provider HTTP errors. Show the matching part of long lines in grep previews.

  Validate MCP entries independently, preserve the OAuth scope when the provider omits it on sign-in, and ignore malformed saved dynamic client registrations. Include local MCP stderr in debug diagnostics with redaction.

  Show which server schedules an automation, which conversation it wakes, and its workspace directory in Delivery.

- Stream remote desktop browser traffic over a binary WebSocket when the server supports it. Fall back to the existing RPC transport on older servers and when an intermediary blocks the WebSocket upgrade. Reconnect with a fresh ticket and fail interrupted streams without replaying their bytes.

## 0.90.17

### Patch Changes

- Stop assigning guessed output limits to models that omit them. Leave the limit to the provider when possible, recover from reported context exhaustion, and show the requested budget and reported token usage when generation stops repeatedly.

## 0.90.16

### Patch Changes

- Make the session grouping selector more compact and use the same design-system typography for session titles, navigation labels, and sidebar controls.

## 0.90.15

### Patch Changes

- Refine the desktop navigation rail while keeping item labels and configurable spacing, and show a compact themed brand mark in the titlebar.

## 0.90.14

### Patch Changes

- Make conversation forks and copying the session ID accessible from the session toolbar. Allow an agent to read a referenced conversation on the same server with per-conversation permission and bounded, paginated access.

## 0.90.13

### Patch Changes

- Update file and comment attachment cards, image previews and upload progress to use RedDB design system components. Attachments have separate remove controls for touch and keyboard use, and image previews open from the keyboard in drafts and sent messages. Opening a composer option menu from the keyboard focuses the selected option.
- Update the embedded Console to use the current RedDB design system styles and components.
- Use RedDB dialogs and fields for creating extensions and trying installed plugins in Creator. The extension type picker shows both choices on opening and supports search and keyboard selection. Creator keeps its selected tab when switching between the mobile drawer and the desktop panel.
- Search published artifacts and plugin packages by name or revision in Creator. Both installers show available choices immediately and paginate longer lists, including on narrow screens.
- Update the RedDB design system to v2026.11.28. Shared action buttons now wrap longer labels and follow the design system's touch target sizes. Use RedDB controls for error recovery, badges and keyboard shortcuts across web and desktop, and wrap terminal dialog actions on narrow screens. The Agents session filters and Settings back navigation now use the shared design system controls.
- Use RedDB settings rows for mobile diff wrapping, desktop release notes, update checks and device pairing. Switches can be toggled from their labels, and pairing address errors are associated with the address field. Terminal help and export results now share the responsive dialog layout.
- Use RedDB switches for Creator components, session import scope, development extension settings, and MCP connections. Creator removal confirmations focus Cancel first and support keyboard cancellation.
- Search available panels in the desktop and web workbench launcher and the mobile session menu. Both show the available destinations when opened and support navigating through search results with the keyboard.
- Use the RedDB loading indicator across GUI extensions and the radial progress styling for uploads and session context. The compact context gauge now shows a warning above the model window. The Usage panel displays session statistics and budgets as a responsive description list.
- Use Design System controls for file preview, diff layout, and line visibility in the review panel. Search available change sources and switch review modes with the keyboard on desktop and web.
- Search agent, model variant and permission choices directly in the composer. The web and desktop picker and the mobile drawer show the available choices on opening, support keyboard selection, and paginate long lists.
- Migrate the SSH connection form, file search, and WSL distribution catalog to the Design System. Clearing file search returns focus to the input. The WSL catalog supports keyboard selection and pages through 20 results at a time.
- Show keyboard focus on Copy in the terminal export dialog. Use Tab and Shift+Tab to move between the options for each format. Selector rows use the theme’s form-field focus colors. Prompt, selector and export headers keep the dismiss action visible in narrow terminals.
- Use shared terminal buttons for pasting and submitting text, generating worktree names, and storing or declining masked input. The controls follow the active terminal theme and wrap together with their shortcut labels in narrow terminals.
- Use the Red Design System tab and button styles in the web and desktop workbench, terminal, and file navigation. Session navigation on touch screens now has a larger tap target.

## 0.90.12

### Patch Changes

- A live deck that stops its microphone or camera after the presenter turned the device off no longer logs "Cannot close a closed AudioContext".

## 0.90.11

### Patch Changes

- Run Codex in plan mode, show Codex's reasoning summaries, keep MCP servers' questions reaching you with full access, and give slow-starting MCP servers time to join a Codex thread.

## 0.90.10

### Patch Changes

- Show Codex plans as the run's task list again with current Codex releases, which offer their plan tool only to threads that ask for it.

## 0.90.9

### Patch Changes

- Let a live deck ask your System One model, such as TypeSafe's Jev, typed questions and transcribe speech through your saved Redcode connections, so it can show real-time feedback such as the speaker's mood without any key in its files. The design asks for each grant, and `window.redcode` offers `decide`, `transcribe` and `listen` in the review and while presenting.

## 0.90.8

### Patch Changes

- Make the Redcode executable about 47 MB smaller by shipping the web UI, the bundled model catalog and the legacy Design vendor files as embedded files rather than code, which bytecode stored twice.

## 0.90.7

### Patch Changes

- Give the agent two file tools: copy, which copies a file or a whole directory byte for byte, and open, which shows the user a file or folder in their system's application after asking, never running programs.
- A live Design deck or prototype can also be granted the camera. Like the microphone, the trusted page captures it and hands the sandboxed frame its picture, so getUserMedia({video:true}) works in the review and while presenting, where the presenter turns the camera on and off with a button or the C key.
- Let a Design deck or prototype run live JavaScript: once the user approves, its own code can use the microphone and connect to the https and wss services it names, in the review and while presenting. The design's frame stays sandboxed: the trusted page captures the microphone and hands the frame its audio, so getUserMedia, MediaRecorder and Web Audio work unchanged. Permission prompts now show what an open request or a live grant reaches.
- The presenter now owns a live deck's microphone: it starts off, and the presenter turns it on and off with a button or the M key, in every window of the show. The presenter view can also export the deck as one HTML page, which keeps loading what the deck's live grant allows and runs the deck as its own page.
- Design prototypes run on a simulated device: battery, network (online, slow, offline), location, tilt and shake, the clock and vibration, read through the browser's own APIs. The reviewer changes it in the review's Params tab, and a scenario can fix one, such as a low battery or no network, which holds while that scenario is audited. A live deck can also be granted the computer's real location, which the presenter turns on and off like the microphone and camera.

## 0.90.6

### Patch Changes

- Explain how to fix an older opencode.json that still holds display settings such as `theme`, instead of calling them unrecognized.
- When a Design tool gets a mistyped design ID, name the session's designs so the agent retries with the right one instead of starting a new design.
- Let the Design agent use images you paste: a pasted image carries a reference the design_asset tool imports, and images attached in the Design review are named by their asset path.
- Open the Design review in the desktop's browser pane again: the pane reaches the Redcode server directly instead of through the browser tunnel, which refused the server's own local address.
- Give each Claude Code or Codex instance its own environment variables and extra arguments, refusing credentials and the flags Redcode sets itself.

## 0.90.5

### Patch Changes

- Start a Codex harness with a reasoning effort and a permission mode: ask before leaving the workspace sandbox, let Codex's reviewer decide, or full access.
- Answer a Codex harness's request for network or file access beyond its sandbox, for the turn or the session, instead of declining it automatically.
- Show how much of each Codex usage window is used and when it resets in the installation check, as for Claude.
- Stop showing a harness tool call as running once its process ends, and leave out the rejection text Claude Code writes for Claude on a declined or interrupted call.
- Polish the harness panel: file edits to approve read as their changes, paths read relative to the checkout, declined or interrupted calls show as stopped, a Codex decline reason that misses its turn is sent as the next instruction, and pasting text copied with an image keeps the text.

## 0.90.4

### Patch Changes

- Keep a command a Claude Code harness runs in the background shown as running until it ends.
- Show the diff of each file a Claude Code or Codex harness edits, with added and removed lines colored.

## 0.90.3

### Patch Changes

- Show a Claude Code subagent's calls inside the Agent call that launched it, running until the subagent reports back.
- Show each Claude Code or Codex tool call with its status and result, and the agent's own task list as it works through it.

## 0.90.2

### Patch Changes

- A plan Claude proposes in plan mode shows as a "Proposed plan" with an "Approve plan" button, instead of a generic permission request.
- Tell a Claude Code or Codex harness why you declined a request or a plan, so it changes course instead of stopping.
- Attach images to Claude Code and Codex harness instructions by pasting, dropping or choosing them; large images are reduced before they are sent.
- A Claude Code harness stops and waits for you after a decline without a reason, as Claude Code does on its own.

## 0.90.1

### Patch Changes

- Check installation warns when a host's Claude Code CLI is older than the release Redcode is tested with (2.1.327) and suggests `claude update`.
- Claude harnesses can start with a reasoning effort and a permission mode (ask before each action, accept edits, plan, auto or full access). Their runs show subagent tool activity and Claude subscription usage-limit warnings and resets. The coding agent is now labelled "Claude".
- Claude harness output now streams as it is written, and Check installation lists the Claude models the host's CLI offers for the model selector. Runs that enable delegation, background waits or Computer Use append a short note to Claude Code's system prompt so Claude loads those tools when they apply; Claude Code's own prompt is never replaced.
- Interrupting a Claude harness run leaves it interrupted instead of failed with "Claude execution failed", and the next instruction runs normally. Harness processes no longer inherit the bridge, notes or remote session identity and access token of a Claude Code session that launched Redcode.
- Claude approval requests are readable: a plan proposed in plan mode shows as the plan itself and a command as the command, instead of raw tool input. Approving the plan records that the run left plan mode, so a resumed run does not return to it.
- Claude harness runs show Claude's reasoning as readable summaries, one block per thinking step, set apart from its replies.
- Claude harness runs can be forked into a new native session from the run controls. The fork starts with the original conversation and settings, and the original run is left unchanged.
- Claude sign-in now stays in Anthropic's own flow: Agent setup shows the `claude auth login` command to run in a terminal on the host instead of relaying the sign-in. Check installation shows whether a Claude instance uses a subscription (with its plan) or an API key, which takes precedence and is billed separately. Claude and Codex harnesses no longer inherit the session variables of a Claude Code session that launched Redcode.
- Claude harness runs accept steering: an instruction sent during a turn joins that turn, and Claude reads it with its next step. Steering while an approval is pending no longer makes that approval unanswerable.
- Claude tool activity names what each call acts on, such as the command, file or search pattern, for the main thread and its subagents.
- Agent setup shows a Claude subscription's usage windows (5-hour, weekly and model-scoped) with the percentage used and reset time, as reported by the host's Claude Code CLI.
- The harness output shows each instruction where its turn begins, so replies from consecutive turns no longer run together, and it follows new output while you are at the end. The Claude sign-in hint appears only while Claude is not signed in.
- Command and file approvals in Claude and Codex harness runs can be allowed for the rest of the session, so the agent stops asking for matching calls. Claude keeps the grant in its native session, never in the checkout's settings, and the run keeps its permission mode.

## 0.90.0

### Minor Changes

- Dual review is grounded in deterministic workspace facts. Each review gate now declares the facts it reads, the evaluation records the bounded workspace state it judged against — files changed, task counts, active goal — and the evaluations dialog in the TUI and desktop shows that state beside the verdict. Stop-loss steers cite the same workspace facts, so a corrective hint names what the worktree actually shows instead of a generic nudge.
- The reasoning indicator says how sure S1 actually was instead of a bare "S1 unsure": when the latest evaluation is inconclusive, the TUI and desktop show the margin, such as "S1 74% sure", derived from the same gate probabilities that decided the verdict.

## 0.89.1

### Patch Changes

- Todo update failures now show the reason where the user reads: the collapsed row keeps the verdict and its meaning instead of spending the line budget on the task and review ids, and a retry loop's identical refusals are shown once with a repeat count instead of repeating the same text for every attempt.

## 0.89.0

### Minor Changes

- The Agents page can now open the full task board next to the sessions tree: each session row has a "Task activity" action that shows the orchestration view (task graph, goal, integration flow) for that session in a side panel, following the focused session. The standalone Tasks view, every tree control, and all other Agents views are unchanged.

### Patch Changes

- Fix plan approval failing after the user approves: a stored plan revision may carry task dependencies as an explicit null (a model's omitted array survives the round-trip), and the todo admission rejected it with `Invalid task update: Expected array` after the approval had already been given. The mapping now omits the key entirely, and a focused regression test locks the contract (omission and empty array accepted; null and an explicit undefined key rejected).

## 0.88.2

### Patch Changes

- Bring the desktop transcript closer to the TUI's reading flow: markdown code blocks wrap in place instead of hiding their tails behind a horizontal scrollbar, new sessions start with the detailed timeline (edit and shell output expanded inline like the TUI, thinking grouped), and running subagents are shown once in the floating outputs card instead of a duplicate inline timeline card.

## 0.88.1

### Patch Changes

- Session and project management from the session list and project menus.
  - Allow archiving a session family that still has pending work. `POST /api/session/:id/archive` accepts an optional `force` flag, `redcode session archive --force` forces from the CLI, and the TUI session list archives anyway when `ctrl+e` is pressed again after a busy rejection, with a clearer error message.
  - Add `DELETE /api/project/:projectID` to archive a project so it leaves the project list; resolving its directory restores it. `redcode project remove` exposes it from the CLI and the desktop project menu gains a "Remove project" action.
  - The desktop session menu gains archive, delete, and a local hide/unhide that filters the session out of this client's lists without touching the server; the desktop project menu gains a "Remove project" action, and a server-initiated agent switch (approved plan moving to Build) now clears the composer's stale local agent override so the mode follows the session.

## 0.88.0

### Minor Changes

- Repair the Design cycle end to end and add the Design task ledger.

  The generated tool schema advertised `null` for every optional field while the decoder rejects it, so `design_document` refused `{"id":null}` and `design_preview` refused `{"path":null}` — 30 and 16 times in a single session — and the agent never reached a created design's work root. Input schemas now state the decoder's contract: an optional field accepts an absent key, a genuinely nullable one keeps null.

  `design_document create` accepts the brief, decisions, scenarios, targets, controls, presets, entry and tweaks an update records, so one call defines a design instead of being refused for excess properties (33 refusals for `notes` alone). A real note or addressed mark sent with a create now names the reason — a new design has no round to answer — instead of an excess-property error.

  Admit each Design review note as a task in the existing ledger, keyed by design and note index so a retried delivery cannot duplicate it and earlier work is preserved. A task write failure is logged rather than blocking the review itself.

  `plan_exit` names the task and field to fix instead of repeating one generic refusal eight times, and the quote it requires is the plan's own text. The Design review message, round continuation and playbook carry complete tool arguments.

  Publish on the same document identity when a path matches an existing Design workspace, support review actions over LAN HTTP without `crypto.randomUUID`, and recover output-limited responses with an explicit incomplete error when repeated truncation makes no progress.

### Patch Changes

- Avoid unnecessary Node executable lookups while initializing agent tools.
- Reduce repeated tool schema conversion during project initialization.
- Compact the Creator workspace header, keep revision and project details available on demand, and let the message composer fill the available conversation width independently of transcript width and output cards.
- Reduce backend memory used by router catalog indexes when multiple projects are open.

## 0.87.41

### Patch Changes

- Fix web startup over LAN HTTP by using the shared UUID fallback for browser client identity and observability run IDs when crypto.randomUUID is unavailable.

## 0.87.40

### Patch Changes

- Reduce repeated Markdown processing while assistant responses stream.

## 0.87.39

### Patch Changes

- Bound the estimated memory retained by the Markdown rendering cache.

## 0.87.38

### Patch Changes

- Keep MCP results without structured content JSON-serializable, fixing Expected JSON value errors in the Computer Use stdio bridge.

## 0.87.37

### Patch Changes

- Bind Computer Use explicitly to Codex and Claude harness runs, expose a ticketed stdio MCP bridge, and add host-aware controls in desktop, web, and TUI.

## 0.87.36

### Patch Changes

- Add an owned Review plugin API with file and hunk lenses, lazy bounded line annotations, and toolbar, file, comment, and change-request actions. Contributions now disappear and abort with their plugin lifecycle, while Review isolates plugin failures and keeps rendering successful peers on desktop and web.

## 0.87.35

### Patch Changes

- Add hierarchical Task Trees, a compact live activity strip above the composer, and durable task-discussion conversations across desktop, web, and TUI.

## 0.87.34

### Patch Changes

- Make subagent activity durable and ordered across restarts, isolate prompt-cache affinity by provider, credential, and delegation root, and expose automation delivery certainty with an explicit retry path for uncertain outcomes.

## 0.87.33

### Patch Changes

- Harden credential, MCP OAuth, tool-input, plugin-redaction, and persistent-terminal isolation while preserving compatibility with older clients and servers.

## 0.87.32

### Patch Changes

- Keep embedded browsers throttled while idle, retire unused project runtimes without terminating independent terminals, and add local diagnostic captures for server, agent, terminal, and task memory. Captures can be started, cancelled, downloaded, and removed from the Memory view for coordinators and compatible workers, expire after at most 24 hours, and are never uploaded automatically.

## 0.87.31

### Patch Changes

- Keep large file reads and disabled TUI screenshot previews memory-bounded, make desktop shell discovery asynchronous and cancellable, and isolate plugin and review-gutter cleanup lifecycles.

## 0.87.30

### Patch Changes

- Keep idle project services asleep after server shutdown notifications instead of reopening their model, agent and MCP catalogs from late events. Preserve cached catalogs until an explicit read reopens the project, stop background events from prolonging project cache retention, and record lightweight server heap, native memory and event queue samples in bounded diagnostic logs.

## 0.87.29

### Patch Changes

- Generate release tarballs and ZIPs on Windows without GNU tar or external zip tools, preserving desktop layout, symlinks, permissions and deterministic archive metadata.

## 0.87.28

### Patch Changes

- Unify Creator creation, isolated visual previews, plugin compatibility tests and installation in the conversation interface. Start a guided extension brief using the selected model, try a published visual component before installing it, and install and test server plugins in one action before explicit activation. Active plugins can send a user-defined tool test to Build in the same conversation.

## 0.87.27

### Patch Changes

- Prevent an asynchronous broken pipe in the desktop console log from interrupting the application.

## 0.87.26

### Patch Changes

- Add a guided Creator server-plugin installer in project Agent Extensions settings. Review an immutable published package, install it disabled, test SDK loading and teardown in a disposable process, then activate, deactivate or remove it through the shared plugin runtime. Show technical failures and the actual activation state, preserve source documents, and isolate installations by server, project and workspace.

## 0.87.25

### Patch Changes

- Specialize Designer in product interface review and Creator in functional artifacts and Redcode extension authoring. Add versioned delivery contracts and a permission-controlled handoff on the same document and conversation, preserving source files, review history and approvals. Extension contracts declare the SDK target, entry point, capabilities and requested source/package/instructions outputs without automatically activating host code. Scope Creator editing to artifact workspaces and keep product implementation and approval transitions in their owning modes.

## 0.87.24

### Patch Changes

- Add Creator as the fifth built-in mode for authoring interactive artifacts, procedural 3D scenes, tools, skills and plugin source. Bundle a Redcode-specific creation guide, reuse the existing Design preview runtime and keep native GUI plugin installation gates intact. Preserve Creator's identity colour across desktop, web and TUI.
- Install published Creator artifacts as persistent isolated project components in Desktop and Web. Add the component lifecycle tool and authenticated API, revision-safe updates, portable snapshots, enable/disable/removal, a Creator panel and management within Agent Extensions. Load previews only while visible and release their iframe runtime on hide or disable.
- Add MCP remove/rm commands with project, global and explicit-file scopes while preserving credentials and unrelated JSONC settings. Make MCP add honor Redcode configuration precedence, preserve local executable arguments after --, and reject malformed configuration before editing.
- Expose MCP connect/enable, disconnect/disable, reconnect, restart, reload and reauth commands in the CLI, and a connection and sign-in action menu in the TUI. Make Question a read-only investigator that reports findings using files, web reads, MCP resources and browser observations while keeping arbitrary execution and changes blocked. Advertise permitted tools directly when Code Mode execution is denied.

## 0.87.23

### Patch Changes

- Add assisted Browser Control extension installation for Google Chrome on Linux. Package and sign a CRX3 extension with a persistent identity, request Linux administrator authorization when available, and provide an installation command for headless hosts. Keep registration separate from connection diagnostics and preserve existing browser profiles.

## 0.87.22

### Patch Changes

- Unify agent setup under Agent extensions with MCPs, Plugins, Skills and Tools tabs. Keep existing Agent tools links working and preserve the selected local or remote host. Include refreshed capability statuses and guidance for connecting the Browser Control extension.

## 0.87.21

### Patch Changes

- Refresh the Agent tools capability summary after installation, configuration and diagnostics, and explain how to attach a Chrome or Edge tab to Browser Control before using it.

## 0.87.20

### Patch Changes

- Add context menus to workbench tabs for closing one, other, all, left or right tabs while preserving fixed tabs. Reuse already loaded URLs when opening desktop links, and guide browser agents to navigate suitable tabs instead of creating one for each page.
- Release objects retained by the embedded browser's console inspector while preserving its text diagnostics. Record desktop process memory in bounded diagnostic logs, and read Linux process RSS from procfs so the memory panel can report it.

## 0.87.19

### Patch Changes

- Correlate model streams, agents, tool calls, background jobs, shells, sessions, and remote workspace placement in OpenTelemetry traces without exporting command text or shell output.
- Expose a durable execution graph that connects parent and child sessions, recoverable jobs, shell executions, and persistent terminals while overlaying live running, waiting, and suspended state. Desktop and Web can inspect the live graph in a compact side panel and open child conversations directly; the TUI subagent inspector includes the same event-driven execution summary and remains compatible with older servers.
- Resume the global server event stream after transient disconnects with bounded replay, explicit snapshot resets, client acknowledgements, slow-consumer backpressure metrics, and compact coalescing of ephemeral model deltas across desktop, web, and TUI clients.
- Negotiate versioned server, worker, event-stream, and native harness capabilities while retaining compatibility with older clients and servers that only expose legacy booleans.

## 0.87.18

### Patch Changes

- Separate Codex and Claude process protocols, event normalization and thread ownership behind capability-aware runtime adapters. Codex sessions on the same configured provider instance now reuse one generation-fenced app-server process while retaining isolated threads, permissions, interruption, memory attribution and recovery behavior. Provider instances give each Codex or Claude account its own executable, account home and credential revision; existing driver configuration migrates to compatible default instances, while the Desktop can create and select additional isolated instances. A configurable idle reaper keeps an unowned Codex runtime warm for fast sequential sessions, reports its memory while idle, unloads it after the selected interval and immediately evicts stale generations when account configuration changes.
- Report runtime memory and its recorded change without treating fixed usage or growth values as warnings, while keeping objective connection and measurement availability notices.

## 0.87.17

### Patch Changes

- Bound the memory retained by slow live-event clients, encode each public event once for every connected surface, expose exact feed diagnostics, reuse RPC framing buffers, release inactive renderer location catalogs, sweep idle project graphs, cap decoded media and provider discovery caches, and avoid idle harness-recovery polling while preserving automatic reconnect and durable session recovery.

## 0.87.16

### Patch Changes

- Add session provenance, live client presence, fleet KPIs, and model/provider performance to Home.
- Preserve protocol-generated `anthropic-beta` values on GitHub Copilot requests instead of replacing them with a single legacy beta.

  Keep Markdown agents whose descriptions begin with an unquoted bracketed tag while preserving valid YAML arrays in the same frontmatter.

  Keep the TUI usable when a plugin dialog crashes, and report unsupported clipboard reads instead of silently ignoring paste attempts.

  Sanitize generated session titles before sending terminal control sequences so multiline titles cannot crash the TUI.

  Avoid claiming that models are available after connecting a provider that returned an empty model catalog.

  Accept successful MCP tool results even when a server omits or violates its declared output schema, avoiding false failures after side effects have already completed.

  Honor each MCP server's configured startup timeout when a model waits for its tools, retaining the short two-second grace only for servers without an explicit budget.

  Preserve DNS and unreachable-network codes from HTTP and WebSocket providers, report the affected host clearly, and keep retrying temporary connectivity loss on its own bounded recovery budget.

  Keep Console organization policies active when auxiliary instruction or skill catalogs fail, retaining the last valid lists independently for the current connection.

  Report shell timeout and exit status precisely, keep truncated output on complete UTF-8 and line boundaries, and let zsh pass unmatched globs through instead of aborting the entire command line.

  Fetch Console instructions and versioned skills concurrently, keep auxiliary skill files in memory under safe `skill://` URIs for agents, and let Desktop and Web recognize virtual skill documents without writing them into the project.

  Give every Code Mode tool call a stable run-scoped idempotency key and expose forward-compatible idempotent and durable tool wrappers, preserving start/wait behavior on the legacy engine while the resumable VM is adopted.

  Match web fetch permissions against the URL exactly as written while removing fragments that HTTP never sends, preserving Vault references and avoiding spurious permission prompts.

  Require external-directory approval before an agent moves a session outside its project, while resolving relative destinations from the target session and allowing registered project worktrees without another prompt.

  Show compact calendar dates for sessions older than a week in the command palette and workspace settings, with the exact timestamp available on hover.

  Give TUI messages, queued prompts, revert summaries and tool blocks consistent right-side breathing room while recalculating path, shell and diff widths to prevent clipping.

  Resolve Local and new-worktree sessions from the canonical checkout, showing the main branch even when New session was opened from another worktree.

  Name unknown MCP actions in permission prompts and show the hook message and complete tool input before the user authorizes the call.

  Keep session export filenames within filesystem limits when a generated title is unusually long.

  Bring readers near the end of a Desktop or Web transcript down to the prompt they just submitted, while preserving the position of readers who are far enough back to see Jump to latest.

  Reduce server, CLI and TUI resource use by releasing JSON Schema callers, truncating oversized search matches before retention, bounding agent inventories, skipping dependency trees during agent discovery, avoiding idle Location boots, stepping tab activity at 20 fps, loading only a bounded Home session index with scoped reads for older projects, and keeping routine config conversions and child-process launches out of default server logs. Trace each session drain independently, correlate tool calls to their session, and record provider, model, token usage, routed cost, first-output latency and retry attempt without emitting a span for every streamed model event. Let OpenCode Console workspaces advertise event watches that add watch, unwatch and watches tools, share one authenticated WebSocket per workspace with long-poll fallback, wake owning sessions through idempotent steers, and stop unattended agent loops after five consecutive watch wakes. Store projected attachments once by content hash, keep legacy and TUI reads compatible, and let Desktop/Web load referenced media on demand through a cacheable authenticated endpoint with bounded retries while keeping exports, clipboard files and restored drafts self-contained. Supervise Markdown workers with coalesced lanes, bounded caches, hang detection and crash recovery; explicitly dispose typewriter and shimmer timers; and honor reduced-motion preferences without leaving animation work behind. Preserve partial custom-model limits and inline variants during legacy migration, migrate legacy Markdown agents automatically, import legacy credentials during a fresh database bootstrap without letting malformed auth files brick startup, log invalid agent and command frontmatter with actionable diagnostics, exclude commentary from generated session titles, cap Console and MCP startup waits, expose Git's install error for failed plugins, and save TUI exports in the working directory. Keep a larger text-only composer history without pinning old attachments, reject nonexistent file mentions in comments, make slash/context menus reversible, preserve literal `$0` and `$ARGUMENTS` text in custom-command input, and expose a bounded `/reload` lifecycle for agents, commands, skills, MCP servers and plugins. Synchronize remote data only after the event stream handshake, fence stale endpoint resolutions, prioritize navigation and writes in the HTTP queue, dispose requests with their transport, recover optimistic prompts whose admission echo was missed, show prompts immediately while their agent/model catalog is still loading, serialize queue steer/remove actions with edits, reorders and undo, and bound new-session worktree, MCP and session phases so stalled starts roll back cleanly while late session creation is removed automatically. Let the TUI open exact child-session IDs, return to the focused MCP server after OAuth, honor keypad navigation, favorite models before connecting a provider, and prefer the terminal's reported theme; localize the Desktop context menu and keep partial review diffs collapsed to available hunks. Reject cross-site API requests unless their origin is trusted and serve repository files with inert download headers. Reconcile pending prompts from projected history after missed remote events, preserve MCP prompts across transient refresh failures, ignore IME-owned composer keys, wait for skills to activate, bypass proxies for loopback traffic, make Windows service writes and Store PowerShell launches resilient, and report resources that block shutdown.

  Discover workspace MCP event types through Console, let agents watch a typed server event with its arguments, and always deliver relayed MCP payloads as fenced, non-user information before waking the owning session.

  Give touch devices a dedicated composer dock with explicit Send, Queue, Steer and Stop actions, keeping voice, permission and context controls available while software-keyboard Return inserts a newline.

  Render leading Markdown frontmatter as a compact, expandable properties list in Desktop and Web artifact previews, while preserving ambiguous YAML and the original file used by Source, Copy and Download.

- Expose operational agent capabilities with their execution target and readiness, upgrade the managed Computer Use integration, and require risk-specific approval for browser observation, navigation, interaction, files, evaluation and profiling.

  Attribute plugin-provided capabilities automatically, group equivalent providers without collapsing their execution targets, and expose server plugin health, package updates and native Desktop extension state in Settings.

  Show the same plugin provenance and execution targets from the TUI Agent tools dialog and `redcode tools list`, while retaining compatibility with servers that do not yet advertise capabilities.

  Harden browser execution by serializing attachment handshakes and permission replacement, pinning validated DNS results, requiring an explicit session grant for private and local network hosts, and releasing completed or interrupted tunnel capacity reliably.

## 0.87.15

### Patch Changes

- Keep dynamic provider models enriched from the unified catalog across reloads, including context windows, canonical identity, modalities, and tool capabilities when an endpoint only reports the model ID.

## 0.87.14

### Patch Changes

- Surface compact runtime memory diagnostics on Home, prevent detached Effect fibers from retaining call arguments, tolerate malformed permissions from older sessions, and make unexpected server errors actionable without exposing request data.
- Harden remote server, pairing, and MCP connections by removing URL credentials, redacting query strings from defect logs, securing relay cookies, refusing OAuth redirects, and upgrading issuer-bound MCP dependencies.

## 0.87.13

### Patch Changes

- Add a direct Memory shortcut on Home and restore compatibility with legacy session permission rules.

## 0.87.12

### Patch Changes

- Show active subagents in the conversation with direct access to their sessions, including background and nested work.

## 0.87.11

### Patch Changes

- Add a memory view for desktop processes, servers, workers, terminals, agents and tasks, with demand-driven collection and bounded local history for up to 24 hours.

## 0.87.10

### Patch Changes

- Avoid repeatedly attempting to watch missing configuration directories while retaining automatic reload when they are created.
- Add breathing room between user messages and responses in desktop and web conversations.
- Avoid rebuilding provider and model catalogs for unconfigured routers and unchanged DigitalOcean inventories during background polling.
- Reduce unnecessary provider and model catalog rebuild notifications, avoid copying unchanged hooked request bodies, and use indexed reads for session diff boundaries.
- Make stalled server request diagnostics readable in desktop logs without recording URL query parameters.
- Avoid ResizeObserver feedback loops when streaming messages grow or long prompts are measured in the desktop and web timeline.

## 0.87.9

### Patch Changes

- Manage and rotate dedicated voice credentials, and show actionable diagnostics for voice transcription failures.

  Clarify microphone checks and recording states, and automatically save changes to existing voice settings.

  Discover transcription models and use OpenRouter voice transcription in desktop, web, and the TUI.

## 0.87.8

### Patch Changes

- Update the vendored RedDB design system to v2026.11.12, including the new voice input and audio meter components.
- Use the Design System audio meter in voice settings and its compact voice control in the desktop and web composer, retaining stop and cancel actions.

## 0.87.7

### Patch Changes

- Make ElevenLabs voice connections easier to add and let users check microphone levels and test transcription in settings and the CLI recorder.

## 0.87.6

### Patch Changes

- Allow configuring the compaction buffer as a percentage of the current model's input window, while preserving existing token-based settings.
- Show measured model generation speed on completed responses in the desktop and web conversation.
- Add session artifacts to Delivery with local snapshots, retained revisions, isolated previews and agent publication.
- Clarify voice provider setup in Portuguese and avoid non-speech sound annotations in ElevenLabs coding dictation.
- Add optional ElevenLabs Scribe realtime dictation to the desktop, web and TUI voice recorder, with partial transcripts and batch recovery.

## 0.87.5

### Patch Changes

- Show MCP startup, model response, permission, monitor, delegated-agent and background-task waits with elapsed time in the desktop, web and TUI sessions, including monitors that continue after the conversation becomes idle.
- Let conversation automations check an HTTP endpoint or process before admitting a scheduled prompt, optionally trigger only on a matching transition, and recover the recorded decision after a server restart.
- Load model selection catalogs in one bootstrap request and defer MCP resource inventory until needed.
- Add delegation between native Redcode sessions and configured Codex and Claude harnesses, with durable task ownership, restart recovery, and automatic result delivery.
- Start scoped initial reads in parallel with location resolution when the directory is already known.
- Share explicitly opted-in modern non-OAuth MCP connections between projects with credential isolation, and create conditional automations from the TUI.
- Wait briefly for starting MCP servers before preparing a session's tools, and offer web users a coordinated update when a new app version is ready.
- Reuse the same prompt-size estimate throughout each session step, reducing repeated work in long conversations.
- Share initial model, provider and integration catalog reads across desktop views, and update the vendored RedDB design system.

## 0.87.4

### Patch Changes

- Handle large fragmented MCP stdio messages reliably, share persistent session terminals across the desktop, web, and TUI, preserve input ordering, and support persistent terminals on Windows.
- Preserve the review panel and its visual state when switching to another session and back.

## 0.87.3

### Patch Changes

- Show compact live CPU and available-memory trends in host resources, visualize recent automation admissions, and allow exact navigation spacing in settings.
- Show a compact task-state distribution and a live process-memory trend in the shared dashboards.
- Update the vendored RedDB design system for compact desktop and web dashboard components.
- Visualize recorded session lineage, show worker queue reasons in the batch overview, and offer an explicitly labeled seven-day cost extrapolation from native usage.
- Show a compact breakdown of reported, estimated, unknown and legacy usage records alongside cost coverage, and reduce dashboard indicator spacing on narrow screens.
- Show a compact, live distribution of worker task states in the batch overview.

## 0.87.2

### Patch Changes

- Load unambiguous legacy server configuration in memory and report configuration conversion losses and conflicts.
- Use the independently refreshed Redcode GitHub mirrors when the models.dev catalog is unavailable.
- Refresh OpenAI-compatible endpoint and router model inventories from Desktop and TUI without restarting.

## 0.87.1

### Patch Changes

- Report Redcode TUI activity and pending approvals or questions to Herdr, including subagent activity in the selected session. Restore the selected session after a Herdr restart and release the panel when the TUI exits, without installing an OpenCode plugin.

## 0.87.0

### Minor Changes

- Discover ChatGPT models from the selected account instead of a fixed model list. Keep a separate cache for each saved connection, refresh it in the background, and preserve known capabilities when the server returns only model names.
  Keep cached choices visible while OAuth tokens renew, including temporary refresh failures.

  Show model catalog loading, cached results and failures with HTTP status, error code and request ID in Desktop and TUI connection management. Add an explicit model refresh that updates the provider without rebuilding every Location service, and wait for model discovery after ChatGPT sign-in.

  Follow all model-list pages in the existing Codex app-server executor, show discovery failures, and identify the running Redcode version instead of an outdated hardcoded version.
  Use the Design System's searchable model selector for external executors while retaining explicit custom model IDs.

## 0.86.9

### Patch Changes

- Keep the model picker responsive with large catalogs by rendering only the visible rows and avoiding repeated grouping on pointer movement.
- Use the Design System's Application theme and illustrations for authorization callbacks, including success, error and pending states.
- Use the searchable model picker for free models and keep provider connection available from the same menu.
- Place terminal tabs in the workbench header to give the terminal more room while keeping panel and shell controls available.

## 0.86.8

### Patch Changes

- Update the integrated Design System components and loading states to the latest stable release.
- Add the `/goal` command to the Desktop and web composers, including new sessions and goal controls.
- Let users select the available System One model for each connection in Desktop and terminal setup without a hardcoded JEV version.
- Let desktop users choose a centered conversation width or use the full available space, including beside session outputs.
- Release cached timeline views and transcript data when their last session tab closes to reduce renderer memory retention while keeping queued work.
- Give voice its own Settings page, list local microphones, remember the selected input, and show server error details when voice settings fail.

## 0.86.7

### Patch Changes

- Clarify server connections, access from other devices and worker enrollment in Desktop settings and infrastructure.

## 0.86.6

### Patch Changes

- Unify Machines and Remote workers in Servers & workers. Show the client-to-server-to-worker topology, keep worker management scoped to the selected server, and bring connection setup, device pairing and HTTPS access together. Explain local, remote and browser access while retaining links to the previous views.
- Add single-use worker invitations with a Desktop copy command and browser instructions, CLI enrollment, revocation, expiration and automatic worker-list updates after authenticated connection checks. Refresh worker connection health in the coordinator. Add SSH username, port and private-key fields and installation progress alongside the existing automatic remote installation and password prompts.

## 0.86.5

### Patch Changes

- Show repository, branch and worktree context in Desktop session rows, with full paths available on hover. Resolve Git metadata per visible location, share reads between sessions in the same directory, and keep repository context when branch updates arrive.
- Show terminal creation errors in the Desktop and web terminal panel with an option to retry, preserving existing terminal tabs.
- Keep voice configuration in Server settings, handle unavailable or older servers inside the voice dialog with a retry action, and prevent the crash page from turning the entire window into a drag region.

## 0.86.4

### Patch Changes

- Add microphone dictation to the Desktop composer and a local browser recorder for the CLI/TUI. Configure the transcription provider, model, language, endpoint and saved or new API key in Desktop server settings, beside the microphone, through `/voice-settings` in the TUI, or with `redcode voice --setup`. Support OpenAI-compatible local endpoints. Recording shows microphone levels, supports cancellation and transcription retry, and inserts editable text without submitting a prompt. Keep late transcripts recoverable when a draft changes, restrict desktop media permission to audio in the app renderer, and preserve explicit credential selection without environment fallback or coding-account changes.

## 0.86.3

### Patch Changes

- Schedule conversation automations at a weekly wall-clock time with explicit weekdays and a named time zone. Keep calendar schedules aligned across daylight-saving changes, use the first occurrence of repeated times and shift nonexistent times forward by the gap. Allow ten minutes of lateness, record older occurrences as missed without queuing prompts or pausing the schedule, and preserve the same policy when recovering interrupted admissions. Add native Desktop/web controls and display the saved schedule's time zone beside its next execution.
- Add persistent one-time and interval automations for existing conversations, with authenticated APIs and a native Desktop/web Delivery view. Review prompts before creating or manually running a schedule, pause or resume future triggers, and inspect the latest admission receipts. Reuse the conversation's durable queued prompt admission and current agent, model and permissions; report admission separately from work completion. Coalesce missed intervals, recover interrupted dispatch with the same inbox identity, and pause schedules when admission fails or a conversation or goal suppresses new work.
- Vendor Design System v2026.10.38 through its official React producer, including updated Brand assets, built-in navigation icons and independent icon-to-label rail spacing support. Regenerate the embedded designer's theme and fonts, retain the saved navigation gap and complete font policy, and refresh the delivery's integrity receipt.
- Expose the existing project lifecycle hooks in Desktop and web Delivery. Review commands, endpoints, configuration sources and unsupported handlers before explicitly approving, revoking approval or importing Claude project hooks. Keep HTTP header values hidden, bind requests to the selected checkout and server, and preserve stale snapshots with actions disabled after refresh failures.
- Refine the desktop resource and usage dashboards with small, thin radial CPU/RAM meters, a joined KPI summary, line sparklines, token distribution and a cost-coverage ring based on actual accounting records. Integrate usage into one analytics surface with a wider activity column, a complementary cost column and exact daily values beside interactive legends. Use a segmented period control and compact summary counts, retaining exact accounting details. Adapt KPI trends to leave room for numbers at intermediate widths. Compose step columns with a lightly filled token area on an independent scale, and model costs in stacked columns beneath the total-cost line. Keep unattributed costs explicit and provide full axes and legends in the expanded charts. Show the newest daily rows first in a bounded table with aligned numbers and a persistent header. Move accounting explanations into a disclosure. Preserve linked cursors, container-aware layouts, bounded resource history, missing readings and stale-request warnings. Hide resource readings older than fifteen seconds even when the host successfully returns an unchanged old sample.
- Add an optional native background wait tool when starting Claude or Codex harness runs. Bind each call to a recorded Monitor or command from that run, wait for native observations for at most 30 seconds, and distinguish observed terminal state, timeout, cancellation and unavailable observation. Interruption or closing cancels active waits; process loss marks observations unavailable. Waiting issues no task-control commands. Retain the latest wait record across host restart and show it in Delivery. Existing runs remain unchanged unless the tool is explicitly enabled; Codex uses its experimental dynamic-tool protocol. Prevent late native frames from reopening a closed execution.
- Record native Claude task lifecycle and Codex command execution as persistent harness task observations. Preserve native identities, parent relationships, output and terminal states; distinguish Claude Monitor calls from Bash commands, and mark unfinished records unconfirmed when observation ends. Inspect explicitly linked harness tasks in Delivery → Monitors without starting, stopping or resuming native work.

## 0.86.2

### Patch Changes

- Vendor Design System v2026.10.37 through its official compiled React delivery. Use 18px icons and smaller 11px labels throughout the Desktop and web navigation rail. Keep names visible, retire the icon-only preference while preserving its stored values, and retain keyboard navigation and touch targets.

  Add a persisted Navigation spacing slider to Preferences, ranging from 0 to 16px with a 12px default. Show Server with its own icon in the rail, keeping the current server address in its tooltip.

- Add an optional task dependency flow to the Desktop and web Delivery panel using the Design System's native WorkflowDiagram. Inspect a task's acceptance criterion, recorded prerequisite acceptance and current assigned conversations, preserving selection during refreshes. Keep the task list as the default and load the flow only when requested, without new polling or execution side effects.
- Add a Monitors view to Desktop and web Delivery. Inspect the current conversation's local monitor state, attempts, recorded output and result delivery using native Design System controls. Refresh only while visible and connected, retain explicit stale-state errors, and stop a selected monitor without cancelling external jobs or resuming the conversation.
- Use native Design System Statistic cards for host resources and usage totals, with subtle value-change feedback and real usage trends. Render live host samples as area charts with finer outlines, preserving gaps, pause controls and stale-data warnings. Make Delivery and context progress rings thinner without changing their readings or accounting.

## 0.86.1

### Patch Changes

- Update the shared Desktop, web and embedded Design appearance to Design System v2026.10.34, including analytical charts and scheme-aware categorical palettes. Allow the pinned React delivery to regenerate on Windows without symlink privileges.
- Return `--version` and `-v` before loading CLI services or initializing configuration, storage and telemetry, so a version query can succeed even when application startup is blocked.
- Add Resources and Skills tabs to the Delivery panel. Save pull request references and explicitly linked Claude Code/Codex runs on the native session family's metadata; inspect only the selected external output and preserve provider identity and reported capabilities. Preview checkout skills and load them into the current idle conversation without resuming execution.
- Use denser controls and spacing by default on Desktop and wider web screens, retaining text sizes. Add a saved Desktop density choice under Appearance with Dense, Compact and Comfortable options. Make session rows and Delivery section spacing follow the design system's density tokens while retaining the mobile layout and touch target sizes.
- Coordinate OAuth refreshes across Sessions, Locations and local processes while preserving saved accounts and allowing independent waiters to cancel safely.

  Process images in a reusable worker that releases its memory when idle and is replaced after failure or cancellation. Avoid retaining request-hook transcripts during slow tool calls and load only visible synthetic messages when deduplicating nested instructions.

  Notify that a response is ready after outstanding background subagent results have been delivered to the parent, including nested delegations and results admitted during execution cleanup. Keep background services independent and stop announcing interrupted executions as completed responses.

- Give prompt classification, response review, goal progress and stop-loss evaluation the same bounded request history. Preserve original requests and recent corrections across continuation and compaction, with source IDs, redaction and explicit omissions. Reviews retain goal criteria and distinguish superseded topics from current requirements.
- Group the Desktop and web sidebar by attention or project, with a saved preference and live subagent activity on the parent session. Add a Delivery panel beside the conversation with the shared objective, navigable session lineage, recorded task completion and verification, and direct access to change review. Use the vendored SidebarPanel, TreeView, TaskList and radial progress components without loading transcripts or starting work during inspection.
- Add a TUI orchestration view with one delegation tree and aligned execution states. Inspect the selected agent's model, checkout, reported usage and recent S1 checks on demand. Support keyboard navigation, steering and confirmed interruption without loading other agents' conversations or polling checks in the overview.
- Allow restricted response verification to inspect evidence and then synthesize a complete answer in one final Step without tools. Preserve the durable two-Step allowance across resumes and finish immediately when inspection is unnecessary.
- Keep project environment operations from failing on Windows when concurrent status reads briefly block an atomic result-file replacement. Retry only the same bounded file replacement, without replaying commands, and report scrubbed persistence errors if saving still fails.

## 0.86.0

### Minor Changes

- Make Redcode the default executor in Agents and allow explicitly enabled checkouts to execute native batches on their own server, preserving worker leases, authorization and original admission identities without storing self-credentials.

  Vendor Design System v2026.10.33 with native React Data components. Add bounded live host charts, task reconciliation stages, persistent task panels, reviewed slot enablement and contextual shortcut help. Add native usage and daily cost charts with project filters and explicit accounting coverage, including title generation, compaction and auxiliary evaluator charges.

## 0.85.1

### Patch Changes

- Recognize equivalent Windows checkout paths when reviewing, checkpointing, archiving, and integrating managed worktrees. Resolve the Desktop animation dependency in both hoisted and isolated installs.

## 0.85.0

### Minor Changes

- Add an Agents Tasks view using the React Design System to follow shared objectives, prerequisite acceptance, delegated execution progress, observed checks and overlapping changes. Prepare and review combined local Git candidates, then explicitly apply a verified, accepted candidate while retaining the original application request identity for uncertain outcomes.
- Prepare an ordered set of pinned worktree results as a combined Git revision through the host API. Preview divergent histories without changing checkout files or refs, report conflicting paths, and apply only the exact reviewed candidate to a clean, idle target. Candidate preparation does not verify the work or accept tasks; clients can create a validation checkout from its commit before applying it.
- Calculate conditional model-catalog estimates using observed request facts, ordered context overrides, nested multipliers, separate reasoning rates and explicit measurement units. Preserve cache write TTLs and refuse estimates when required price facts or usage meters are missing. Explicit local token-price overrides retain precedence and provider-reported USD, including zero, remains authoritative.

  Persist reported, estimated or unknown cost provenance on new step settlements and auxiliary usage records. Preserve old numeric totals and leave historical records unclassified. Session statistics now expose cost coverage, and the existing budget view includes unknown-cost steps and auxiliary usage across descendants without counting compaction summaries twice.

- Use the current configuration structure directly and require explicit conversion for older documents. Add migration inspection and conversion commands that preserve source files and refuse to overwrite an existing output. Stop converting terminal preferences during normal reads and updates.

  Preserve historical Redcode home directories instead of renaming them at startup. Remove generation labels from CLI help and built-in guidance; `usage path --database` selects the session database path.

  Load configuration and LSP status from the current location APIs. Archive settled session trees through one durable API shared by clients, reject new work until restoration, and keep archived descendants visible to internal accounting and recovery.

- Require explicit provider configuration and saved connection choices instead of detecting credentials, regions, accounts or endpoints from ambient environment variables. Removing a saved credential no longer falls back to an environment key. Preserve user-declared configuration references and explicitly selected, declared bindings. Catalog endpoint placeholders require explicit settings. SAP AI Core requires an explicit destination or serviceKey and preserves its legacy bridge only for an explicitly configured key.
- Add native task dependencies and tracked subagent delegation. Plans preserve prerequisite relationships, independent tasks can run in parallel, and task inspection reports readiness and linked executions. Delegated results require fresh parent verification; later edits or changed prerequisite evidence reopen dependent work and prevent premature goal completion.
- Require models.dev V2 for model catalogs and public catalog metadata. Remove V1 normalization, public V1 fallbacks and pinned compatibility aliases. Discard incompatible caches and reject explicitly configured files that do not contain a valid V2 catalog.
- Bind tracked delegations to a durable snapshot of their shared objective and acceptance criteria. Detect outdated objective versions during reconciliation and integration while preserving validity across execution accounting and pause/resume changes.

  Show received context versions and the required-results acceptance barrier in Agents, using the existing task graph, verification receipts and integration workflow.

- Apply accepted integration tasks through `session.todo.applyIntegration`. The host requires current prerequisite acceptance, an exact candidate verification receipt, and unchanged clean source and target revisions. It broadcasts and records admission before changing the target checkout and preserves application provenance separately from the accepted task proof.

  Retrying the original request returns the recorded result or observes the original target without replaying Git. Uncertain outcomes remain pending for explicit host reconciliation. Goals cannot complete while applications are pending or accepted candidates have no matching application receipt.

- Prepare a task's combined Git candidate directly from its accepted prerequisite sessions and keep source task revisions, prompt identities, checkout paths and commit IDs with the task. Reconciliation exposes contract freshness; changed contracts or delegations require a new candidate, and task completion requires fresh verification after preparation. Candidate provenance remains separate from test evidence and task acceptance.
- Expose session task dependencies and delegated assignments through the V2 API and Agents Tasks. Follow prerequisites with keyboard-accessible controls, inspect recorded blockers and delegated contract revisions, and open the responsible child session. Waiting prerequisites and stale assignments remain visible without starting work or accepting results.
- Add task_reconcile and a session API for collecting a task's required contributions together. Reports separate execution outcomes from parent acceptance, preserve source references for bounded responses and checks, and identify observed file overlaps and incomplete write coverage. Persist tracked delegation outcomes across job eviction and recovery, bound to their original prompt.
- Show MCP input requests in the React session interface, including typed answers, retries, cancellation and browser-step confirmation. Prevent duplicate MCP startup, close independent servers together, preserve long remote requests and keep OAuth login waiting after browser probes.

  Preserve background subagents and their task status across server shutdown, tolerate special files during Git snapshots, and ignore compaction buffers that leave no prompt budget. Allow stored credentials to rotate in place through the API without changing their labels or identities.

  Refresh the bundled model catalog and broadcast catalog updates across projects. Prepared integration tasks now require an executor-observed verification receipt for their candidate SHA. Run a foreground shell check with `integrationTaskID` in a clean local checkout at that revision; the executor observes the checkout before and after the command and records a receipt only on success.

- Read models.dev V2 catalogs and expose the payload digest, format, declared APIs, effective protocol capabilities, MIME types and unit-aware prices on model metadata. Select executable chat routes only from locally registered adapters while preserving the provider's model ID and canonical identity separately.

  Preserve cache TTLs, conditional prices, reasoning prices, media units and search prices without coercing them into an unconditional token tariff. Missing or unsupported token estimates remain absent; known zero input alone no longer labels a model free. Invalid catalog JSON cannot replace the previous good cache. Require V2 for the bundled snapshot, configured sources, caches and public metadata.

  Keep catalog JSON arrays editable through both Effect and Promise plugin drafts without mutating the shared source snapshot.

### Patch Changes

- Resolve Bedrock catalog endpoint templates after merging provider, model and credential settings. Configured regions now take precedence over ambient AWS variables, and endpoint resolution uses the native adapter's region defaults. Preserve templates during normalization so later credential configuration can select the correct region.
- Qualify CLI statistics with reported, estimated, unknown and legacy cost coverage. Incomplete model totals show a known subtotal, unresolved zero contributions show unknown instead of free usage, and older records retain their values with an explicit provenance notice. The shareable default output continues to omit monetary details.

  Preserve cost assessment metadata when the shared Solid client projects successful and failed step events, so clients receive the same provenance before and after reloading session history.

- Use the validated models.dev V2 snapshot and public source as the sole supported catalog format while retaining configured source priority. Accept partial API capability overrides, preserve locally trusted non-native adapters, and keep unregistered SDK names descriptive.
- Estimate observed Anthropic cache TTLs, OpenAI Chat audio tokens and Gemini modality/cache token splits using the conditional pricing catalog. Require detailed token quantities to reconcile with reported totals, preserve reported USD precedence, and keep incomplete media or cache accounting unknown.
- Keep System One credentials and endpoints scoped to saved connections or explicitly supplied settings. Ignore ambient provider tokens, RedRouter endpoints and Cloudflare account settings, and prevent self-hosted Console credentials from inheriting the hosted OpenCode Zen endpoint.
- Classify complete session-family spending from the server ledger, including descendants, title and compaction calls, and S1 evaluations. Preserve historical amounts and flag legacy or untracked provenance rather than inferring prices from paginated messages.

  Share lazy, event-refreshed spending snapshots between terminal and graphical clients. Indicators distinguish estimates, incomplete known subtotals, unavailable provenance and unresolved zero contributions. ACP omits incomplete cumulative costs and exposes their known subtotal and classification through namespaced metadata.

  Keep live activity from crowding the new-session action in narrow terminals.

- Keep valid MCP tools available when a server lists malformed definitions. Validate each tool with the negotiated MCP schema, report skipped definitions, and preserve pagination and page-level validation.

  Sandbox repository file responses and disable MIME sniffing so HTML and SVG previews cannot execute as API-origin documents. Preserve those protections on cached, partial, HEAD and unsatisfiable-range responses.

- Preserve the existing Mini draft when undoing a pending prompt and close the pending panel after deleting its last item. Align Mini keyboard regressions with idle submission and latest-queued steering semantics.
- Preserve Mini's last-step cost assessment through live completions, failures, history replay, reconnection and resize. Distinguish reported zero, estimated and unknown costs, qualify legacy amounts, and explain the last-step scope through Show status.
- Use native React Design System controls for composer reasoning modes and intelligence status, preserving draft admission, session overrides, evaluator feedback and Settings navigation. Wait for modal hosts to enter the document before opening native dialogs.
- Adopt native React Design System controls for Agents navigation and searchable host, project, harness and task selectors, preserving selected scopes and drafts through metadata refreshes.

  Move server sign-in, connection forms, pairing, HTTPS setup, saved provider connections, MCP management and ChatGPT notices to native Design System controls and dialogs. Preserve nested dialog state, explicit relay consent, connection recovery and focus restoration, including dialogs opened from menus. The React QR reader releases its camera stream when dismissed.

- Use native React Design System controls for Home project selection, server actions, session search, context menus, renaming and deletion while preserving project sorting, extension actions and session status. Preserve shortcut focus and prevent tab previews from intercepting controls underneath them.
- Use native React Design System controls for model search, favorites, router offers, free-model choices and variant selection across desktop and mobile while retaining the mobile drawer gestures and model preferences.
- Use native React Design System controls for model visibility, grouped provider actions and connection handoff from the model manager.
- Use native React Design System controls for new-session projects, worktrees, branch search and onboarding tips, preserving project identity, draft contents, worktree creation and Settings navigation. Render file-drop feedback in React and retain the initial editor focus request until the editor mounts.
- Adopt native React Design System controls for provider authentication, conditional connection forms, first-model selection, usage notices, and the directory/file picker while preserving existing connection and filesystem services.
- Use native React Design System menus and connection indicators in server settings while preserving extension actions and server management policies.
- Use native React Design System buttons and tooltips for session panel controls and permission requests, preserving panel state, keyboard shortcuts and permission decisions.
- Render session questions with native React Design System rows, buttons and text entry while preserving multi-step answers, custom choices, keyboard navigation, retry and cached drafts. Apply focus after the options mount and keep minimized options out of keyboard navigation.
- Render Vault and web-search requests with native React Design System controls, keeping secret values out of reactive state and preserving masked entry, cancellation, provider selection, retry and unavailable states.
- Complete the React Settings interface with native Design System controls, navigation and search. Preserve scoped provider and project workflows, queued project autosave, worktree deletion checks, keyboard capture, reporting secrets, localization and shared GUI extension contributions.

  Keep shared connection-dialog select popups available to assistive technology while their parent dialog is open.

- Begin the Web and Desktop GUI migration to React with the official RedDB Design System. Appearance, Notifications and About now use native React components, including font inputs, theme and sound selectors, switches, brand artwork and the third-party notices dialog, while retaining existing settings storage and localization.
- Migrate the application frame, project and session navigation, mobile dock and command palette to React Design System controls while preserving routes, shortcuts, saved navigation state and extension actions.
- Render the Web and Desktop titlebar frame, history controls, channel indicator and extension actions with React and native Design System controls, preserving platform clearance, mobile safe areas and shared tab services.

  Keep product SVG click targets mounted while tooltips update so pressing an icon reliably activates its control.

  Preserve a 44px touch target for the mobile navigation More menu.

- Update the vendored React Design System to v2026.10.28, including accessible control diagnostics, renderer-independent recipe exports, and the SettingsRow and PhoneInput components.
- Validate large Base64 attachments without repeated-group backtracking, reuse tool schemas for each registry revision, and isolate nested schema changes made by session hooks.

  Apply configured shell denials to literal executable paths, assignment prefixes and supported env/command wrappers without broadening saved approvals. Honor configured absolute read/edit denials while preserving explicit rule ordering.

## 0.84.4

### Patch Changes

- Group agent navigation by execution, workspaces and infrastructure. Separate native harness sessions from agent installation and sign-in, retain setup drafts across tabs, and place the selected session beside its controls on wide screens. Present sampled CPU usage and available memory with design-system meters, keeping unavailable measurements unknown. Clarify worker layout selection and provide a shortcut to clear task filters.
- Separate Remote workers into Tasks, Workers and New batch through shared design-system tabs, preserving drafts and task selection. Show batch progress and one task inventory that switches between recorded worker assignments and a compact list. Keep task briefs readable, place execution controls in the selected inspector, and disclose technical IDs and report metadata on demand. Mobile uses the list and full-width task details. Retain unassigned, unreported and stale states without dispatching work, loading conversations or adding polling. Successful execution is distinct from reviewed or validated changes.

## 0.84.3

### Patch Changes

- Design review now opens reliably in the desktop browser pane instead of falling back to the system browser: pending pane opens are queued until the pane attaches, closed Design tabs are reopened without muting the pane, and the pane routes through the same launch-claim as manual opens. Approving from the desktop panel now matches the review page (typed revision, HTML-aware Accept so an ended review renders a readable page instead of a bare 410), and panel notices are localized (en/br) with expandable round notes.
- session_history tool-inspection now reports streaming/running/errored tool calls instead of failing with "Completed tool output not found", so diagnosing an incomplete execution no longer dead-ends when the inspected tool call never completed.
- Guide machine and worker checkout setup through explicit connection, server access, project access and usage steps in desktop and web. Preserve drafts when returning to earlier steps, invalidate checks when the target changes, and keep mobile panel actions visible while content scrolls. Failed checks retain the current step and explain how to retry; verification does not start an agent or dispatch work.
- Organize host resources into a searchable fleet and one selected inspector using the shared design system. Mobile details preserve search and restore focus on return. Only the open host inspector polls resource measurements; removed hosts and failed reads stay visibly unavailable without switching targets or showing stale data as live.
- Add searchable worker tasks and an execution inspector shared by desktop and web. Show recorded placement, admission budgets, requested model, session identifiers and recovery details without inferring transition times. Preserve instruction drafts and task identity across inspection, refresh and filtering. Mobile details replace the task inventory and restore focus on return; stale reports disable execution controls and removed tasks remain explicitly unavailable.

## 0.84.2

### Patch Changes

- Add zoom, actual size, fit and optional pan controls for mobile frames, slides and creative canvases in embedded and standalone Design reviews. Keep prototype interaction separate from canvas gestures, preserve annotation geometry and unsent notes, and scope keyboard shortcuts to the focused canvas.

  Present completed implementation checks with revision scope, severity counts, suggested corrections and measured design-system reuse. Show System One judgments together with their evidence and limitations, keeping an unavailable assessment distinct from a successful review. Results remain advisory and do not imply approval.

- Update the vendored RedDB design system to v2026.10.20 across desktop, web and the embedded designer. Keep selection lists within the viewport, use density-aware switch tracks with full touch targets, and align navigation badges and card spacing with the updated contracts.

  Use the shared SidebarPanel contract for the Design session panel. Let standalone and embedded design reviews follow the host density or narrow viewport, retaining readable editable text and toolbar touch targets on phones.

- Make Agents sections directly selectable from a compact mobile header through the shared searchable DS selector. Preserve the selected host when navigating or cancelling a search, keep New session accessible as a touch-sized action, and use density-aware insets so agent forms have more usable width.
- Make worker patch and worktree reviews directly accessible on phones using the shared design system panel. Keep review actions visible while diffs scroll, show the originating task or integration target, and return focus to the originating task or worktree without losing unsent drafts. Preserve explicit archive confirmation and reviewed revision checks.
- Give the mobile Design preview the full workspace height instead of reserving a second pane for its inspector. Open the existing inspector in a modal sheet, keep history and device settings there, and condense canvas controls into one touch-friendly row. Preserve the live prototype, feedback drafts and desktop inspector when switching layouts.
- Place the selected Inbox request before its list on mobile and focus its review when explicitly opened. Add navigation back to the original request without answering it, preserve question drafts when reopening, and retain request-button identity across metadata refreshes so focus can return correctly.
- Prioritize native session details on mobile, with persistent navigation back to the session picker and a shortcut to pending agent requests. Keep setup forms out of the detail view, bound the inspector to available workspace space, and collapse long output and execution controls on narrow screens.

  Preserve unsent instructions and question answers when reopening the same session, clear them when selecting another run, pause detail polling while the inspector is closed, and retain output scroll position across metadata refreshes. Returning to the picker never stops the owned process.

- Improve worker setup and task composition on narrow screens with design system controls, persistent form actions, searchable worker selection and per-draft routing/resource summaries. Preserve explicit worker assignments across registry refreshes and block sending drafts whose worker is no longer registered. Keep active worker searches intact across metadata refreshes. Cancellation clears the connection credential and returns focus to worker setup.
- Use labelled design-system navigation on desktop, with a persistent Navigation labels preference in Settings. The rail and resizable sidemenu now share an intrinsic grid track, so changing labels or density keeps the content aligned.

  Add a full-width mobile navigation dock with Home, Browse, Agents, Search and More. The dock reserves space below the composer, keeps running-session badges, and shares the existing navigation actions and server scopes. Retain safe-area clearance and the bottom titlebar preference, and return focus to Browse when the contextual sidebar is dismissed.

  Restore the connected opener when a programmatically opened dialog closes, while respecting explicit focus callbacks. Closing Search from the dock returns keyboard focus to Search.

- Add searchable host, remote project and native agent session selectors to the shared desktop and web interface. Search matches names, paths and aliases locally and preserves the current selection when dismissed.

  Use the design system's contextual panel layout for native harness details, with an independent scrolling body and a close action that leaves the agent running. Align the designer inspector with density spacing, keyboard scrolling and persistent section tabs while preserving unsent feedback.

## 0.84.1

### Patch Changes

- Preserve gateway-reported input limits separately from model context and output limits. Show the selected model and its limits separately from the last measured request in the desktop and web context panel, and validate model selection across providers, sessions and S2 defaults in the release pipeline.
- Keep selected models and connections fixed across CLI, Desktop and web. Disable gateway model fallbacks automatically for existing and new OpenAI-compatible connections, restrict OpenRouter routing, and reject reported gateway substitutions before consuming generated content or tool calls. Preserve policy errors as non-retryable failures.

## 0.84.0

### Minor Changes

- Add static creative canvases to Design with social and banner sizes, exact-size PNG and PDF exports, and revision-scoped System One assessments in the shared desktop/web review. Creative assessments classify message, audience awareness, visual style and calls to action; all design targets can review hierarchy, clarity, density and legibility. Explicit image reviews use the configured evaluator's experimental image support and report evidence, usage and limitations without changing the user's model selection.
- Configure HTTPS from Desktop and web Settings, or the server pairing dialog. Choose an existing self-hosted relay or explicitly select Hosted OpenTunnel, accept internet exposure, and let the execution host provision its certificate and tunnel without restarting the server. Generate an expiring pairing link and QR code to open the secure page and install the PWA.

  Keep tunnel settings on the execution host, preserve an existing connection if replacement fails, and require infrastructure administration for HTTPS configuration. Show setup and reconnection status with bounded foreground polling; disabling the tunnel leaves local access and running agents intact.

## 0.83.0

### Minor Changes

- Add reusable project environment recipes to Agents, the TUI and the CLI. Prepare, start, stop, recreate and validate development stacks on the selected execution host. Recipes are shared by project while operations and Docker Compose project names belong to the actual worktree.

  Keep project Vault bindings out of saved command output, reject stale recipe revisions, serialize competing host operations and retain request receipts across retries. Interrupted operations require explicit reconciliation and are never replayed automatically. Compose stop/recreate preserves volumes; project-command recipes use explicit lifecycle scripts. These trusted development stacks remain separate from isolated worker sandboxes.

## 0.82.1

### Patch Changes

- Coordinate provider cooldowns across sessions using the same server and authenticated account, including HTTP and WebSocket requests, with one recovery probe after overload. Preserve the existing retry status in CLI, Desktop and web.

  Bound MCP startup concurrency and crash recovery, stop retries after repeated failures, reuse skill watches and avoid recursive scans of dependency directories. Suppress repeated failed watcher acquisitions and avoid loading unused provider catalogs from background events.

  Persist local session execution ownership so another server process sharing the database cannot execute, interrupt, move, compact, revert or delete an owned session. Recover abandoned local ownership after process exit, preserve restart claims and return typed conflicts with CORS headers intact. Add jitter to client reconnection attempts.

- Confirm the original worker task admission and live execution before reporting running or releasing a checkout. Observe current workers through one metadata-only API snapshot, with compatible receipt checks for older workers. Retain the original placement and IDs across interrupted admissions and recover only on explicit request.

  Explain missing admission, idle or suspended execution, lost observation and changed placement in the Desktop and web worker panel using the existing design system. Reject recovery of a Session moved away from its assigned checkout, preserve canonical SDK contracts and avoid rewriting unchanged observation journals.

- Reserve worker checkouts at the execution host with durable leases and monotonically increasing fences. Competing coordinators cannot dispatch into an occupied checkout; expired or superseded coordinators cannot send Session commands, permissions or forms. Renew control while observing work, retain reservations across partitions and suspended execution, and recover the original assignment after a coordinator restart without replaying its prompt. CLI, desktop and web share the worker protocol and display reservation, release and recovery states. Workers must support checkout fencing before accepting new coordinated tasks.

## 0.82.0

### Minor Changes

- Remove the RedSkills/redskilled integration from the CLI, Desktop, web app and server API, including its panels, polling and ACP process startup. Native Redcode workers continue through Machines, Remote workers and the CLI workers commands.

## 0.81.10

### Patch Changes

- Install Windows Desktop in the current user's Programs directory when running `redcode desktop`, including its CLI and sidecar. Create a Start Menu shortcut and an Installed Apps uninstall entry, preserve running versions during upgrades, and keep projects, sessions and settings when removing Desktop.

## 0.81.9

### Patch Changes

- Fix clipboard paste in terminal setup dialogs, add Alt+V and Shift+Insert shortcuts and right-click paste in prompt inputs. On Windows, npm installation creates launchers that invoke the native executable directly without a persistent Node.js parent process.

## 0.81.8

### Patch Changes

- Recover the Linux graphical session when launching Desktop from a terminal without display variables. On Linux, Windows, and macOS, report preparation failures and early startup crashes with diagnostic output and a startup log instead of failing silently.

## 0.81.7

### Patch Changes

- Make web app installation discoverable in Settings with the browser's native install prompt, installed status and guidance for manual installation or insecure network connections. Automatically apply the design system's tiny spacing and denser reading typography on narrow screens while preserving mobile touch and editable-text minimums.

## 0.81.6

### Patch Changes

- Release cancelled Desktop requests immediately, respect disk backpressure when capturing shell output, and bound terminal queues in both the server and Desktop so slow clients or rendering cannot grow memory without limit. Run local typechecks sequentially to avoid competing compiler memory peaks.

## 0.81.5

### Patch Changes

- Always use Code Mode in the shared agent server so Desktop, web and CLI sessions receive a compact tool catalog and on-demand discovery of connected MCP tools. Remove the enable/disable setting and ignore obsolete flags while retaining execution limits and tool permission checks.

## 0.81.4

### Patch Changes

- Exclude service data, cache and state directories from configuration watches when they share the global configuration root. Log and database writes no longer trigger configuration reloads or add recursive watches over runtime data; authored configuration changes remain observable.

## 0.81.3

### Patch Changes

- Release idle project and workspace runtimes after five minutes while preserving execution stall limits, pending questions, permissions, interactive terminals and background shell jobs. Report the managed service's heap, external memory and cached runtime counts through memory diagnostics without starting or replacing the service. Measure repeated project loading and eviction separately from process resident memory.
- Fix agent harnesses, remote worker tasks, environment cloning, SSH dialogs and side questions over LAN HTTP when the browser does not expose crypto.randomUUID. Reuse the shared identifier generator with a random-byte UUID fallback for those browsers.
- Move the fixed navigation rail into a header menu on narrow screens so conversations use the full mobile width. Keep project and agent sidemenus available as overlays with an explicit close button, preserve desktop navigation and prevent mobile drawers from remaining stuck while closing.

## 0.81.2

### Patch Changes

- Share SSH restores and health probes across desktop windows, back off unstable tunnels and pause automatic recovery after repeated failures. Keep event connections open during slow handshakes and apply backoff when managed event streams fail. Cache desktop GitHub release queries across windows and restarts, including rate-limit responses.
- Make Desktop drafts use the host's saved S2 settings alongside its S1 evaluator and S2 transformation model. Share and invalidate the settings cache when CLI, TUI or Desktop changes reasoning roles, retain session overrides, and require an explicit replacement for an unavailable chosen model. Recommend RedRouter in provider settings and connection dialogs, use Redcode pairing commands, and correct the About page's product attribution while preserving upstream credits.
- Add host-owned settings for optional Rift, Browser Control, Terminal Control and Computer Use capabilities across Desktop, CLI and TUI. Install pinned packages explicitly, register enabled MCP tools with permission prompts, and configure Rift workspaces without embedding the optional runtimes in the main binaries. Guide Desktop setup with the execution host, separate installed and enabled states, operation progress and the browser or operating-system steps that require completion on that host.

## 0.81.1

### Patch Changes

- Prevent repeated GitHub release lookups after language-server download failures, share cached metadata between projects, and honor GitHub rate-limit cooldowns across restarts. Throttle failed automatic reference clones while preserving explicit retries and cache repair.

## 0.81.0

### Minor Changes

- Connect SSH machines directly into worker onboarding, select remote projects through the app,
  and bootstrap Windows x64/ARM64 servers without manually forwarding ports or copying credentials.
- Make the remote pairing relay an explicit choice, support self-hosted OpenTunnel-compatible APIs,
  and persist a separate Redcode identity for each relay. Pairing remembers the selected relay;
  headless first-time setup requires an explicit relay instead of silently using the hosted service.
  Previously enabled hosted connections retain their address, and switching relays provisions the
  new connection before replacing an existing one.
- Prepare isolated remote worker workspaces from Agents in the desktop and web app. Infrastructure administrators can build a verified server image, clone a public HTTPS Git repository at a recorded base commit, prepare a dedicated worktree and register it with a coordinator. Each workspace has private volumes and credentials, a pinned image, non-root execution, a read-only system and enforced CPU, memory and process limits. An isolated internal network uses a separate gateway for public HTTPS and denies private, loopback and metadata destinations. Stop, archive, restore and confirmed deletion preserve explicit execution ownership and workspace lifecycle; incomplete preparation is not automatically replayed. Private Git authentication, virtual machine isolation, disk quotas and hosted fleet provisioning remain separate work.

### Patch Changes

- Keep long plan descriptions in a bounded scrollable area while approval choices remain visible
  in the terminal. Support mouse wheel, Page Up/Down, Ctrl+Up/Down and Home/End without changing
  the selected answer, including when the terminal is resized.

## 0.80.0

### Minor Changes

- Add server usage reporting in Settings with signed webhooks and RedDB queue delivery. Persist numeric usage facts and session summaries for native and ACP-accessed sessions, System One evaluations and installed Claude/Codex harnesses. Reports exclude conversation content, code, paths, tool arguments/results and credentials. Deliveries retain stable IDs, frozen destinations and credentials across retries and restart; administration requires infrastructure owner-admin access. Unknown usage remains explicit and cumulative snapshots replace earlier summaries.

## 0.79.0

### Minor Changes

- Make Agents a permanent Desktop/web workspace with a design-system sidemenu and host filtering. Add an inbox for local and assigned remote-worker permissions and questions, and demand-driven CPU/RAM measurements for coordinator and worker hosts. Preserve request identity, current organization/resource authorization and unknown/offline states without loading conversation history.
- Add host-owned Claude Code and Codex harness adapters with installation, sign-in, native session
  controls and structured requests in the app's Agents workspace. Add guided machine connection and
  worker checkout registration using existing SSH bootstrap, plus worktree review, explicit commits,
  fast-forward integration and restorable Git archives. Keep provider CLIs outside the Redcode binary.
- Add optional CPU/RAM admission requirements and explicit queued reasons to distributed worker tasks. Keep declared budgets for unfinished or uncertain assignments, share them across slots on the same origin, and respect visible Linux cgroup v2 limits in host measurements. Expose task capabilities and resource requirements in the Desktop worker panel, together with native Session harness queue/steer and interrupt controls using original assignments and idempotent prompt IDs.

  Allow cancelling unassigned queued tasks from Desktop or `workers cancel` so impossible resource requirements do not permanently retain a batch. Cancellation never releases uncertain assigned work.

## 0.78.0

### Minor Changes

- Consolidate the October OpenCode integration in Redcode 0.78.0, preserving Design, Vault, S1/S2 review, Console authentication, infrastructure access and distributed-worker capabilities.
  - **Agent engine:** recover corrupt Git snapshot indexes, support concurrent snapshots and large reverts, expose worktree create/list/remove tools, and keep subagent completion tracked when a project's runtime is unloaded. Preserve mixed line endings during edits and allow a configured summary-compaction model while giving explicit S2 transformations priority. Compaction continues to record the active worktree's branch and changed-file counts.
  - **Providers:** add ChatGPT token sharing alongside existing Codex login methods, Google Vertex project/location setup, corrected Copilot routing and reasoning replay, and compatible-model option migration. ChatGPT token sharing still requires provider-side account/client eligibility.
  - **CLI and TUI:** require consent on first remote-access setup, add periodic update checks, improve plugin-dialog search and preserve saved unavailable model selections. Headless remote setup uses explicit `--yes` consent.
  - **Server and SDK:** stream file downloads with conditional requests and byte ranges, validate terminal connections before loading project services, archive inactive projects whose known checkouts disappeared without deleting history, initialize startup plugins before recovery, and expose plugin session creation, compaction and removal.
  - **Policies and boundaries:** apply live provider/tool/integration restrictions to plugins, MCP servers and skills, retain the last valid remote configuration through transient failures, report MCP token-exchange errors correctly, and restrict SQLite files to their owner on POSIX systems.
  - **Documentation:** refresh the README with component-specific release highlights and links to the adoption record while preserving its SVG artwork and progressive navigation.

  See [the adoption record](https://github.com/reddb-io/redcode/blob/main/docs/upstream-adoption.md) for source references and remaining work. Open upstream proposals are not included as shipped features. Physical Raspberry Pi acceptance and full SaaS tenant isolation remain separate work.

## 0.77.1

### Patch Changes

- Preserve the active Git worktree's path, branch and changed-file counts in summary and native compaction checkpoints. Discover from the session directory so linked worktrees never use the main checkout's status, and omit the snapshot outside Git repositories.

## 0.77.0

### Minor Changes

- Share the CLI executable and runtime with the Design child process, removing the separate native Design package. Add server/worker release archives without Electron, and trim unused Desktop dependency exports and package-manager metadata. Install one compatible x64 baseline through npm instead of duplicate CPU variants, and declare Linux libc constraints to select glibc or musl.

## 0.76.0

### Minor Changes

- The desktop and web app now have an Agents view across servers and projects, grouping sessions by urgency with their subagents underneath. Filter agents or worktrees, jump into a session, send a steer or queued instruction, and interrupt active work. The Workers tab manages the optional redskilled project fleet with target counts, steering, stop and recycle controls.

  The desktop opens newly published Design previews directly beside their session. Embedded reviews omit the duplicate conversation and agent reply from both their interface and event transport, keep review feedback and approval, and scope shortcuts to the review so they do not intercept typing in the adjacent chat.

- Configure OIDC providers from Console onboarding and scoped authentication settings, with global inheritance, separate organization and infrastructure permissions, saved credentials, and discovery testing. Apply changes immediately without a configuration file or server restart.
- Add a first distributed worker CLI: register authenticated Redcode servers, dispatch task manifests by capability tags or worker affinity, and run tasks concurrently across independent checkouts. Persist placement and session IDs, collect remote assistant output, and retain checkout reservations when a task is waiting, running or disconnected. Reconnecting observes the original session without automatically replaying an ambiguous prompt.

  Record upstream branch heads and review remote execution experiments separately from implemented OpenCode V2 features. Physical Raspberry Pi provisioning remains pending; the Console and desktop provide worker administration and task views.

- Add configurable Console OIDC login with authorization code and PKCE, multiple identity providers, explicit account linking, invited account creation, durable one-use sign-in attempts and canonical Design System controls. Include provider-neutral configuration and client-registration instructions for self-hosted installations.
- Separate infrastructure administrator/user membership from organization roles. Add explicit workspace checkout grants, opt-in Console-backed server authorization, scoped worker batches and result access, and Console Infrastructure/Tasks views using the shared design system. Recheck grants before queued admission and keep broad host APIs administrator-only.
- Add `redcode console serve` with a separate local listener and persistent Console database. Set up the first account with a terminal-issued code, then manage organizations, workspaces, invitations, roles, workspace keys and audit history in the browser.

  Protect the last organization owner, enforce tenant permissions, store only hashes of passwords and bearer secrets, and revoke sessions and personal keys when changing a password. Hosted deployment, billing, SSO/SCIM, service accounts and model gateway execution remain pending.

- Add remote OpenTunnel pairing, persistent private tunnel routes and reconnect handling. Install matching Redcode CLI, RPC and Design binaries for SSH and WSL, including development bundles.

  Update ACP session, child-agent, permission, form and compaction support, and add credential export/import with validation and deduplication. Expand native model protocols, provider routing and reasoning variants while preserving saved Vertex thinking metadata.

  Add a private in-process Redcode SDK with Promise and Effect APIs, isolated configuration, keyed agent instances and restart recovery. Hosted Console services, independent database synchronization and acceptance on multiple real computers remain separate work.

- Recover ambiguous worker admission on the original server with stable Session/message IDs and a non-interrupting Session wake API. Export completed task text patches and responses into a new review directory without applying changes to the coordinator checkout.

### Patch Changes

- Use the shared reddb.io Design System contracts, Application theme, Color Scheme, Density and Brand fonts in the local Console. Bundle its UI into the portable server page instead of maintaining custom component styles.
- Reorganize the local Console with shared DS navigation, organization and workspace selectors, an overview, dedicated administration views, contextual dialogs and clear empty states. Preserve access permissions and one-time credential display.
- Allow Console passwords with at least eight characters for initial setup, invited accounts and password changes. Match form validation to the server contract.
- Use the shared design system siderail and sidemenus in Console to separate infrastructure, organization, workspace and account scopes. Split infrastructure resources, membership and grants into their own pages, restrict task resource selectors to the chosen scope, and provide a keyboard-accessible drawer on compact screens.
- Add a repeatable Docker acceptance lab with two isolated Linux workers, production HTTP/auth/execution/tools, deterministic model fixtures, task patch export and persisted-session recovery after a container crash. The host coordinator cleans up only its own Compose project and keeps review artifacts.

  Correct the embedded fetch handler's inferred service requirements to match the fully built route graph, and type-check the Docker worker fixture alongside the server.

- Add server pairing controls in desktop and web settings: reachable server addresses, one-time links and QR codes, expiry, clipboard copying and cancellation of unused links. Explain local-only connectivity and preserve already paired sessions when cancelling a link.

  Fix source web asset URLs on Windows so the app loads through the local server instead of showing a blank page.

- Add a persistent server-owned worker coordinator and a desktop Remote workers panel using the Redcode design system. Register authenticated machines, dispatch independent task batches and collect recorded task changes for review. Recover Linux coordinator ownership after container restarts that reuse process IDs.

## 0.75.0

### Minor Changes

- The desktop and web app now manage models and connections the way the TUI does. The model picker lists every connected model with Favorites, Recent and per-route sections, fuzzy search, route, alias, subscription and offer details, a favorite star (Ctrl/Cmd+F), Refresh, and a variant step; commands cycle recent (F2) and favorite models. The connect list follows the TUI's order with RedRouter and 9router first, shows each connection's status, lets a provider hold several accounts, runs login commands, and returns to the model picker after connecting. "Custom OpenAI-compatible provider" now connects through the working OpenAI-compatible endpoint wizard instead of a form that always failed, and local servers such as Ollama, LM Studio and vLLM are easy to find. Settings › Providers can rename connections, test the remote API, and announces router catalog updates.
- Desktop and web sessions now show agent colors, support Shift+Tab agent cycling, and share the TUI's context usage and S1/S2 indicators. Reasoning modes can be selected per session or before the first prompt; a failed mode change leaves the draft available to retry. Import sessions from OpenCode, Claude Code, Pi, omp and Codex through the command palette or project menu, with folder filtering, estimated message counts and recovery of previously imported sessions.
- Bring your Claude Code sessions into Redcode. `redcode session import --from claude-code` (or `--from claude`) reads Claude Code's local transcripts (`~/.claude/projects`, or `$CLAUDE_CONFIG_DIR/projects`) without changing them and imports a session with its subagent sessions, compactions, tool calls, images and token usage. Pass the Claude Code session ID, `--latest` or `--pick`, as with OpenCode. Claude Code keeps a conversation as a tree; the import follows the branch you were last on, merges each model response back into one step, pairs every tool call with its result and marks calls that never finished as interrupted. Tool output is redacted for secrets and capped at 64 KB per call. Importing the same conversation again reports it as already imported; a session that continued since its last import comes in as a new copy. Hook output, reminders, thinking signatures, permission modes and file history are not imported, and each import lists what it left out.
- Bring your Codex sessions into Redcode. `redcode session import --from codex` reads the Codex CLI's local rollouts (`~/.codex/sessions` and `~/.codex/archived_sessions`, or the same folders under `$CODEX_HOME`) without changing them and imports a thread with its subagent threads, compactions, tool calls, images and token usage. Pass the Codex thread ID, `--latest` or `--pick`, as with the other sources. The import follows a thread across its continuation pages, groups each model response into one step, pairs every tool call with its result and marks calls that never finished as interrupted; messages other agents sent to a thread arrive as notes from that agent. Tool output is redacted for secrets and capped at 64 KB per call. Codex encrypts its reasoning and compaction summaries, so reasoning keeps its readable summaries and a compaction keeps the user messages Codex retained. Importing the same thread again reports it as already imported; a thread that continued since its last import comes in as a new copy. Developer instructions, injected environment context and file snapshots are not imported, and each import lists what it left out.
- Bring your Pi and oh-my-pi sessions into Redcode. `redcode session import --from pi` reads Pi's local sessions (`~/.pi/agent/sessions`, or `$PI_CODING_AGENT_SESSION_DIR` / `$PI_CODING_AGENT_DIR`), and `--from omp` reads oh-my-pi's (`~/.omp/agent/sessions`), without changing them. Pass the session ID, `--latest` or `--pick`, as with the other sources. Both keep a conversation as a tree; the import follows the branch the session was last on, pairs every tool call with its result, marks calls that never finished as interrupted, and brings in compactions, branch summaries, images, token usage and cost. oh-my-pi subagent runs come in as subagent sessions, images it moved to its blob store are restored, and a session cleared with `/clear` starts after the last clear. Tool output is redacted for secrets and capped at 64 KB per call. Importing the same conversation again reports it as already imported. System prompts, extension state and messages, thinking signatures, context edits and mode changes are not imported, and each import lists what it left out.

### Patch Changes

- The Design review and launcher pages now render in the RedDB typefaces, Space Grotesk and JetBrains Mono, which ship inside the binary instead of falling back to Arial on machines without them installed.

## 0.74.0

### Minor Changes

- Design review links no longer expire under you. The agent's replies and the terminal session now show the review's stable address (`/design/session/<id>/review`, without a ticket): it opens directly in the desktop app, in a browser paired with `redcode pair`, and in any browser that already opened the review, whose sign-in now slides forward while the review is in use instead of lapsing after 12 hours. A browser without access gets a page that explains how to get in (the Design panel, `redcode design <id>` for a fresh link, or `redcode pair`) instead of a JSON error, and an open review that loses access says so in a banner instead of going quiet. Short-lived ticket links remain for sharing with another device or an unpaired browser, and the ticket is dropped from the address once it is used.

  The Design agent has a new `design_link` tool that returns the review link without publishing, plus fresh share links when the user asks to share; it is told to use it, never a republish or a restart, when a link does not open.

  In the desktop app, Open review in the Design panel now shows the review beside the session in the built-in browser, signed in with the desktop's own server credential (sent only to that session's review on the server's origin). This embedded review leaves out the agent's reply, the round message and the Activity transcript that the session already shows; the preview, variants, screens, devices, params, notes and approval stay. Open in system browser keeps the full review one click away.

- Bring your OpenCode sessions into Redcode. `redcode session import --from opencode` reads OpenCode's local history (`~/.local/share/opencode/opencode.db`, or `$XDG_DATA_HOME/opencode`) without changing it and imports a session with its subagent sessions, compactions, tool calls and token usage. Pass the OpenCode session ID, `--latest` for the most recent session, or `--pick` to choose from a list; both look at sessions recorded in the current directory unless you add `--all`, and `--directory` places the import elsewhere when the original folder is gone. Imported sessions keep their OpenCode IDs, so importing one again reports it as already imported and names the existing session. Each import records where it came from in the session metadata and ends with a note, visible in the transcript, that the history came from OpenCode. Older OpenCode releases that kept sessions as JSON files are reported as unsupported. Clients can use the same import through the new `/api/experimental/session/import/sources`, `/api/experimental/session/import/sessions` and `/api/experimental/session/import/foreign` routes.
- The app's side menu now shows one status per session, in a fixed priority: Needs approval, Needs input, Working (a subtle pulse and the elapsed time), Queued, Failed, then Done for a finished turn you have not viewed yet. Each project row rolls up the most urgent status of its sessions, so a collapsed project still shows that it needs you. Rows waiting on you keep full ink while idle and seen rows stay quiet, and **Next session needing you** (`Alt+Shift+Down`) jumps to the most urgent one. Themes gain `v2-status-*` color roles for these marks.

### Patch Changes

- npm installs no longer include Redcode Desktop: the desktop app is too large for the npm registry. Install Redcode with mise (`mise use -g github:reddb-io/redcode@latest`) or from the release archive at https://github.com/reddb-io/redcode/releases to get the desktop app; in an npm install, `redcode desktop` now says so instead of looking for a desktop package.

## 0.73.0

### Minor Changes

- The web and desktop interface now uses the reddb.io design system: Space Grotesk and JetBrains Mono, the design
  system's light and dark color schemes, ink focus and selection, one Brand-red primary action, and a redesigned home,
  session transcript, composer and settings. The app is branded Redcode with the `>_` mark. Custom color themes keep
  working; a saved `oc-2` theme moves to the new default automatically.
- Redcode Desktop now installs with Redcode. Every archive (except Linux musl) carries the desktop app beside `redcode`, and npm installs the matching `@reddb-io/redcode-desktop-<os>-<arch>` package. `redcode desktop` opens it and registers its shortcut and the `redcode://` link handler on first launch. The desktop runs the `redcode` of its own installation and updates with `redcode upgrade`, which updates the CLI, the design app and the desktop together.
- The server API gains what the web and desktop interface needs: `POST /api/vcs/init` initializes Git or Mercurial in a
  project without version control, integrations can declare an external connection method whose credential lives outside
  Redcode, `GET`/`POST /api/credential` list and create stored credentials, and a request for a missing project folder
  now returns `404 LocationNotFoundError` instead of a server error. Listing a missing directory returns
  `FileNotFoundError`, a failed session's idle marker carries its error, and in-app browser tools stay hidden until a
  desktop browser attaches.
- The app gains a left navigation rail and a collapsible side menu: pinned sessions, projects with their sessions
  nested (status, unread, relative time), recent sessions and a filter. Ctrl/Cmd+B collapses it to the rail, back and
  forward buttons return, and previous/next session and project commands work. The vertical tabs layout is replaced by
  the side menu.
- Session transcripts are denser and easier to scan: each finished turn collapses under a "Worked for 9m 26s · Ran 31
  commands, edited 3 files…" header, tool groups count by kind including failures, running tools and the status line
  show live elapsed time, each turn ends with an "Edited N files +X −Y" card with View changes and Undo, long messages
  fold behind Show more, and a message can be forked from where it was sent.
- The web and desktop interface catches up with upstream OpenCode v2: panels such as review, terminal, files, context,
  side chat and the in-app browser (with an address bar, history and comments on page elements) now run as built-in
  extensions in a tabbed side region; review controls live in their panels, steer and queue states are clearer, timeline
  file links resolve deterministically, execution errors show in the timeline, and many smaller fixes land. Redcode's
  design system, branding, navigation rail, timeline summaries and Design panel are kept; the Design command is now
  `design.open` and existing keybinds migrate automatically.

### Patch Changes

- The design app now ships in the same release as Redcode: every archive carries `redcode-design` beside `redcode`, and npm installs the matching `@reddb-io/redcode-design-<target>` package with it. Redcode no longer downloads the design app from a separate `design-v*` release, and the `design.app.version` setting is ignored. macOS archives are now `tar.gz`.
- Redcode runs the design app that ships in its own installation: beside the binary, or in the matching npm package.
- Release builds of Redcode Desktop no longer show the "Dev" channel label in the titlebar.
- Redcode Desktop and the design app now report the Redcode version, ahead of shipping in the same release as the CLI.
- Redcode now carries the RedDB brand from the reddb.io design system. The titlebar shows the RedDB symbol (dev and beta
  builds name their channel beside it), the new session, About, error, server connect and startup screens place the
  RedDB Logo, and the web app, PWA and desktop app use the RedDB platform icons. The design system is vendored with its
  own Sync from a pinned release.
- On Windows, the background service no longer opens an empty terminal window every few seconds while it reads the red-skills project status.
- Publish verified GitHub binaries independently of npm, honor the configured npm authentication mode, stop publication on registry authentication or network failures, and preserve service lifecycle failure diagnostics.
- On Windows the background service no longer flashes empty terminal windows: language servers, their installers and archive extraction, the design app and its git and tar helpers, worktree git and `gh` checks, and the persistent terminal daemon now start without a console window. Redskilled status reads keep one adapter per project alive while they are polled instead of starting a new `red-skills-redskilled acp` process on every read, wait 30 seconds before retrying an adapter that failed or is not installed, and the TUI polls Redskilled workers only while the Workers tab or page is open.

## 0.72.12

### Patch Changes

- Expose connected MCP tools to the Design agent under their configured permissions, including Code Mode discovery and execution, and refresh access when a server's tools change. Clarify that secret requests cannot unlock tools or replace MCP calls, and must not be repeated or renamed after refusal.

## 0.72.11

### Patch Changes

- Give every presentation slide a unique persistent runtime ID and anchor annotation selectors to that slide, including repeated elements, plain text and background notes. Require stable semantic slide IDs in new presentation source.

## 0.72.10

### Patch Changes

- Keep presentation slides centered and free of document scrollbars in native-size previews and exports.

## 0.72.9

### Patch Changes

- Stop session execution when a vault secret request is declined, preventing repeated prompts. Add repository and global vault enable/disable configuration while preserving project .env storage and existing secret redaction.

## 0.72.8

### Patch Changes

- Generate project-specific CSS token and component references with source hashes in Design manifests. Audit published CSS and style blocks for literal colors that already have project tokens and solid line heights, retaining reasoned exceptions as evidence without starting an automatic correction cycle.
- Recover interrupted Responses reasoning without replaying unfinished provider state. Keep long MCP tool names available, route MCP input requests to the calling session, and disable tool calls when generating compaction summaries. Highlight sessions waiting for permission or questions in the TUI session menus.

## 0.72.7

### Patch Changes

- Design audits list what matters first on a noisy page: a check found at several widths becomes one line ("390/768/1440px"), errors come before review and info, the repetition and reuse findings lead their severity instead of falling past the 30-line cap, and the report says how many checks were merged and how many more are in the full report. The reuse check is linear and bounded (200 source files, 256 KB each, 4 MB in all, with an info line when a bound left files out), and a failing reuse check becomes an info line instead of failing the audit. It no longer calls a capitalized constant a re-declared component, a local `./card` import a design-system import, or every color off-token when the design system only declares a radius; colors compare with alpha stripped across hex, rgb, hsl and oklch, so `hsl(220 14% 96%)` matches a shadcn `--muted` token, and native `<button>` or `<input>` elements are noted (info) when the design system has a Button or Input. Layout signatures are taken once at the widest audited viewport and kept with their width, two different layouts made of plain boxes are no longer called alike, and text width counts East Asian characters as two columns so a translated clone is still recognised. The System One judge no longer asks about accepted exceptions, reuses its verdict while an item is unchanged, sends nothing in observe mode, and sends component, prop and import names instead of source lines. An accepted exception applies to the next audit without a new revision. Jobs written by a newer version with an unknown check severity still load (read as review). The approved-signature file is written one approval at a time, an unreadable or newer file is kept instead of overwritten, and write failures are logged.
- Design now finishes what it starts. When the Design agent stops after doing some work while a Design task is still pending or the design has no published revision yet, it is sent back to the work up to three times per message. Each reminder lists the pending tasks, and the wording changes once a revision is published. A reply that only talks, such as answering a question, ends it. An unfinished feedback round is now continued up to three times while each continuation is followed by progress. Each continuation names only the next missing step, together with the open notes. With single reasoning (the default), a message typed in the terminal, the app or an editor while a published design is open is now tracked as a review note without asking System One. The anti-slop audit no longer runs automatically at the end of a round. It runs when the reviewer asks for it, or before approval when `design.gate` requires it, and its findings are reported rather than fixed. Every refused note status now says it can instead be recorded unresolved or accepted with a reason, and offers partial once a verify failed the note. The Design prompt states the round rules as six numbered steps, in the same words as the review message.
- A pending Send & end can now be withdrawn. A later review message that does not end the review withdraws it, since the reviewer is clearly still reviewing, and the review page shows a "Keep reviewing" action next to "Ending after this round". The terminal sidebar now shows why a note was left partial or unresolved, the app's Design tab why a note was left partial, unresolved or accepted, and the terminal sidebar counts the partial and unresolved notes of earlier rounds on one line instead of dropping them when a newer round opens. The new Design round strings in the app are English only for now; other languages fall back to English until they are translated.
- Design review notes are now verified where they were taken and need a visible change to count as resolved. The review page records the preview width and, for app designs, the phone of each note, and the agent's review message names it. A round's verify renders each note at that width or phone (at most three viewports per verify; notes from others are verified at the nearest one and the job says so) and compares the note's element on the revision the note was taken on with the new one: pixels, text, markup or computed style, position and size. `resolved` is refused when the verify saw no change at all in the element, with a message telling the agent to change it or record the note `unresolved` or `accepted` with a reason. With dual reasoning, the System One review of each resolved note also sees the addressed summary, the viewport and the change, and is asked in the same request whether that change plausibly carries out the note. A design_preview publish whose prototype files are byte-identical to the previous revision now says that nothing changed.
- Design audits and verifies no longer time out on first use: the render budget now starts after the job leaves the queue and after the revision build and first-use browser install, which report a "preparing" phase on the job. Verify notes on icons inside keyed buttons and on rows that repeat an id now resolve the element the reviewer picked instead of its container or the first row.
- Design audits now catch repetition and missed design-system reuse. Each direction gets a language-independent layout signature, so two variants that are the same composition are flagged, and a new design that re-creates an approved one (from any conversation in the same application) is named. The audit also flags components declared under a design-system component's name instead of imported, literal colors and fonts the design system's tokens do not declare, and reports how many design-system components the prototype imports. With dual reasoning one System One request, sent alongside the rest of the audit, confirms these findings or downgrades false positives to info; without an answer they stay marked unconfirmed. Every check now has a stable key: record a decision `accept:<key>` to keep a deliberate exception from being flagged again, and the report says which keys are still flagged since the previous audit. Gradient text and backdrop blur the design system declares itself are no longer called slop. The design-system block lists components per file with their import path instead of cutting off after 40 names, so a full shadcn ui folder (Dialog, Select, Table) stays visible.
- The design review gate that refuses `resolved` when the verify saw no change in the note's element now judges the cases it got wrong. A note whose element could not be located on the revision it was taken on is no longer counted as changed: the verify says the change could not be measured, `resolved` stays possible on a clean verify, and the dual-mode System One review is told in words that this is no evidence of a change. A behavior a capture cannot show (hover, focus, a script) can be resolved when a scenario added or changed for it acts on the element and reaches its state; the note's verify line names that scenario. Page-level notes are no longer compared as one element and need only a completed verify. The refusal names each way out. Notes taken at nearly the same width (such as 1187px and 1210px, or 393px next to a 390px viewport) now share one verify viewport, and a note's verify line says when it was verified at a different width or phone than it was taken on.
- The Design review page now says why the agent is waiting or stopped: compacting its context, a scheduled retry with its countdown, a permission to approve in the terminal, a failed turn with its error, or an interruption; a cancelled message no longer stays queued. Revisions carry a number (R7) on the revision chip, the line above the preview, the picker, the activity feed and the design_preview and design_history results, and the agent names it in its reply. A refused message can be discarded or reloaded and resent, Send includes the text of an open note card, Restore asks first and waits while the agent works, the phone frame switch only previews while a new Details control sets the design's platform, and Audit, Slides to PDF, Present and the slide thumbnails follow the selected variant.
- Design no longer stops for good while review notes still lack outcomes. When the agent goes idle with notes of a round still open, it gets one continuation per round that lists the notes and what is still missing (addressed marks, the publish, a verify, the outcomes). It is skipped while a verify runs, after an interrupted turn, and for ended designs. Send & end with notes no longer deadlocks the review. The review stays open for that round (`endRequested` on the design) and ends by itself once every note has an outcome; the agent is told it ends after the round. A plain end works as before. The Design task reminder now says that tasks cover setup, approval and anti-slop findings, and that a design_preview publish alone proves no note outcome.
- Design review rounds now look the same in the review page, the terminal sidebar and the app's Design tab. The terminal sidebar keeps the newest round after every note has an outcome as one line (`Round 3 · 12 resolved · 1 partial · 1 unresolved`) and lists the partial and unresolved notes under it, names the revision under review (R7) and says when the review ends after this round, and folds the Design tasks into one line while a review has rounds. The app's Design tab shows the newest round's outcome counts, each note's outcome, the revision number and a pending end. The terminal and app feedback and approval cards name the revision (R7) when the agent's publish announced it. On the review page, Send & end is offered while earlier notes are still open as long as the message carries a note, and the round line says "Ending after this round" once it was requested.
- Stop the terminal sidebar from asking for a design's revisions when the session has no design review.
- Design tasks no longer get stuck on the evidence gate. When a Design task's completion cites no usable evidence, the newest successful design preview, export or verify that no later edit of its design made stale is attached, and the response says which one. Editing another design, or a file in another design's work folder, no longer makes a preview stale. A refused Design completion names the next call to make and never blocks the task; Build and Plan tasks behave as before. After a context compaction in the middle of a review round, the agent still sees the open notes with their status (unaddressed, addressed, or verified without an outcome), whether the round was published, the state of its verify and the next step. When the local browser cannot be installed or launched, the verify job says that retrying will not help and that the notes can be recorded as partial with "verification unavailable" as the reason, which the note status gate now accepts by citing the failed verify of the current revision.
- In dual reasoning, a change request typed in the chat during a design review is now tracked like a note from the review page. For example, "make the header bigger and fix the colors" becomes a whole-page note with the user's own words. The note goes into the open feedback round, or opens a new one, and is marked as coming from a chat message (`source: "message"` on the note). It blocks the publish, approval and end of the review the same way other notes do, and it must get an outcome. System One reads this from the prompt classification that already runs, so there is no extra request and nothing waits for it. Questions, approvals, requests for a new design, prompts sent by the review page or the harness, and messages flagged as containing restricted content never become notes. A retried message never becomes a second note. Single reasoning works as before.
- Design change requests typed in the terminal, the app or an ACP editor now become review notes. Before, every message from those clients was treated as programmatic and skipped. Prompts from the review page, monitors, subagents, goals and other harness sources, and prompts from any source Redcode does not know, are still never turned into notes. A note that arrives after the design agent has stopped now wakes the agent once to work on it, including when the note joins a feedback round that already got its continuation. The note is compared against the revision the user was looking at when they sent the message, not a revision the agent published afterwards. The note text goes through the vault scrubber, and a message is kept out of the design unless System One reads it as clean of restricted content. The note review given to System One now puts the verify's change flags first and shortens the summary and element text, so trimming the evidence never cuts the flags.
- Fewer System One round trips. A todowrite update now reviews all its changed tasks in one System One request per kind (quality or completion), split into parallel requests of at most ten tasks only when larger, instead of one sequential request per task. Each task still gets its own verdict, and every unverified note or refusal now names the task it concerns. Creating a design no longer waits on design system identification before classifying the target: the `design_target` request runs alongside it, and only when the prompt classification has not already read the target. The design system warm-up is now reused when the agent names the application it resolved, instead of asking System One again. The feedback round trailer asks the agent to record every note's outcome in one update, so a round costs one note review instead of one per note.

## 0.72.6

### Patch Changes

- Reconcile Design task statuses after verified prototype work before returning to the reviewer. Record completed corrections with existing evidence, preserve unresolved and approval tasks, and avoid starting another correction cycle.

## 0.72.5

### Patch Changes

- Stop models from polling CI in a shell loop. When a wait cannot become a native monitor probe (a pull request check, a deploy, a job status), the refusal now hands over the same command with `background: true`, which releases the turn and resumes the session when it exits, instead of suggesting a `for i in 1 2 3 4 5` loop. A refused to-do update now says in plain words what to fix (for example that a task has no observable acceptance criterion) instead of listing question ids.

## 0.72.4

### Patch Changes

- The Design review page's side panel is now a compact Feedback tab. The newest round's notes read as a checklist, one line per note with a status mark, and a note expands to show its element, what the agent says it changed and the recorded outcome. Settled rounds fold into one line with their tallies, "Only what is left" hides what is done, the agent's last reply stays in view with the rest of the conversation under Activity, and the message box stays pinned at the bottom.

  While the agent works, the round shows how far it has come: received, fixing (how many notes are addressed), stopped, published, verifying, outcomes missing, or ready for review. Ready for review appears only once every note has an outcome on a verified latest revision and the agent is idle. The panel also shows the agent's live activity and how long ago the round was received.

  A chip next to the revision picker tells you whether you are looking at the latest revision (Latest, N behind, Updating…, Load failed, Offline). A line above the preview says which round the revision on screen answers. When a newer revision has not replaced it yet, the line says why and offers the next step: add your open note and switch, or retry a send or a failed load. When you switch to the latest revision, your queued notes and message now move with you instead of staying on the old revision, so they can no longer be sent twice. Clicking a draft's Remove or Send in the message box no longer misses when the box grows.

- Design review notes are now a checklist the agent cannot silently skip. The agent marks each note it changed with `design_document update addressed`, and `design_preview` refuses to publish an answer to a feedback round while a note of that round has neither a mark nor an outcome, quoting those notes. Publishing a preset, tweak or restore from the review page no longer closes the open round; only the agent's `design_preview` answers it. Publish, verify and `design_document` results end with what each round still waits for, and the Design context keeps a pointer to the round's open notes after compaction.
- Show the MCP servers right below Context in the terminal sidebar and move Modified Files down to just above the footer, after the to-dos and the language servers.
- The terminal sidebar shows where a Design review round stands while the agent works through it: `Round 9 · 8/14 addressed · 3 recorded` under the to-do group, followed by up to three notes that still have neither an addressed mark nor an outcome, each on one line with the element and the reviewer's words. It refreshes on the same 5 second poll as the tasks and disappears once every note of the round has an outcome or the review has ended.

## 0.72.3

### Patch Changes

- Compaction no longer loops when the conversation outgrows the context window the model is believed to have. A long exchange is summarized down to its newest steps instead of being carried whole in every checkpoint, which sent requests of two to four times the window with 1,024 output tokens and compacted again on the next step. When no checkpoint can fit the window, the turn ends with one message naming the history size, what would remain, the window in use and where it came from, and what to do. A compaction request rejected as too long now shrinks to the window's target rather than to 70% of its own size. The sidebar, prompt footer and mini footer show the window beside the context usage, for example `321.0K / 115.2K (279%)`.
- Show the Design approval card in the terminal transcript. The approval handoff message carries no description, so the transcript dropped it with other internal messages and the approval, with its link back to the review, never appeared.
- Capture the approval screenshot of real-sized Design prototypes. The capture cloned every element of the document, hidden screens and variants included, with every computed style, and gave up after 8 seconds, so a prototype with a few thousand elements always ended with "Preview screenshot unavailable". It now skips what is not rendered and writes only the styles that differ from the browser defaults, which produces the same image several times faster, and waits up to 20 seconds.

  A variant root without a box of its own (`display: contents`, a shell of fixed-position children) is recognised as the variant on screen, and a prototype that defines `module` or `exports` globals no longer keeps the capture runtime from loading. When a capture still fails, the notice states the reason.

- Record the outcomes of Design review notes one by one. One mistyped note id or one refused status used to void the whole `design_document` update, so every note of the round stayed open and approval stayed blocked. Each status is now judged on its own: the valid ones are recorded, and the result tells the agent how many were recorded, why each refused one was refused, and which notes still have no outcome, round by round, with the reviewer's words.

  With dual reasoning, the System One review of those outcomes no longer receives every note and every job of the design. It is sent only the notes being recorded as resolved or partial, each with what the reviewer asked and what the cited verify saw of it, so it stops failing with "Semantic evaluation unavailable" once a design has a few rounds. A review that is unavailable or inconclusive records the status and reports it as unverified instead of leaving the note open; only a note the review contradicts is refused.

  The verify report quotes each reviewer's note under what the verify saw of it, and the message that blocks approval names the `design_read` call that lists a round's notes with their text.

- Show a Design review's round and the number of notes it was sent with on its transcript card, in the terminal and in the app. A review stored by an older version that cut the message short now says so on its card, for example "8 of 14 notes reached the agent", instead of listing the surviving notes as if they were the whole review.
- Deliver every note of a Design review to the agent. A review message used to be cut at 8,000 characters, so a round of 14 notes reached the agent as 7 or 8 and the rest were silently lost. The message is no longer cut: a note on an element with its own data-design-id carries no redundant locators, a long message first shortens the page text captured with each note, then leaves out backup locators, and the words the reviewer wrote are never shortened.

  The agent can read a round's notes with their status, or one note with every locator, through `design_read` section `notes`. A review too long for one message is refused with a request to send it in two parts instead of being truncated, and the review page releases a refused review so its notes can be edited and sent again. The review feed reports the number of notes that were sent, including for messages stored before this change.

- Models on an OpenAI-compatible endpoint added through the connect wizard no longer get a 115,200-token window frozen into the global configuration when the endpoint does not report one. The wizard writes only the limits the endpoint reported or you entered; everything else is resolved from the models catalog every time the provider loads, so a model the catalog knows (glm-5.3-flash, mimo-v2.6-pro, ...) gets its real window and a configuration that an older version froze the guess into heals on load. The catalog lookup now tolerates the id shapes gateways use (case, leading vendor segments, `:free`/`:thinking`/`@region` suffixes, dots against dashes) without ever matching a bare family name.
- A model selected through a saved RedRouter or 9Router connection no longer keeps a guessed context window. The connection's saved catalog now holds only the limits the router reported; a limit the router left out follows the current models catalog every time the model is loaded, so a catalog refresh reaches saved selections without waiting for the router's list to change, and a guess frozen by an earlier version heals on load. A limit set in configuration under `providers.<id>.models.<id>.limit` now also applies to a model resolved through a saved connection.

## 0.72.2

### Patch Changes

- Make Run anti-slop audit the selected variant, correct the findings in one pass, publish the changed prototype and verify it once. Keep the optional focus and report remaining or unverified findings without an automatic correction loop. Ordinary end-of-round reviews still report findings without starting new edits.

## 0.72.1

### Patch Changes

- Keep the Design browser revision picker and live preview synchronized with CLI publications, including retries after a failed revision-list fetch. Preserve drafts and explicit history selections.

  Capture the current prototype viewport only on browser approval and attach it as a frozen $screenshot1 reference for Plan. Feedback rounds remain capture-free; approval retries reuse the image, and capture failures do not block the handoff.

  Add Run anti-slop to the variant menu with optional reviewer guidance. Run one audit of the selected variant and report findings without an automatic edit or publication cycle.

## 0.72.0

### Minor Changes

- Review Design once at the end of each round with artifact-specific checklists that reuse the recorded brief, direction and design system. Show Applying anti-slop during audit and verification jobs, preserve draft context after resume and compaction, and report findings as pending work without an automatic edit/publish loop.

## 0.71.6

### Patch Changes

- Keep Design previews following the latest revision after an update is deferred during interaction. Wait for export, audit and feedback verification jobs through native Session monitors, delivering terminal results and rendered evidence without repeated model polling. Align the built-in quality playbook with this native wait and resume flow.
- Keep public Design links on the owning server, including LAN sharing, while render jobs run in the separate Design app. Add a /design entry for loaded projects, session-backed Design tasks in the review and a session-scoped LAN sharing link. Queued exports no longer count as completed task verification.
- Add a fixed-candidate recovery evaluation comparing S2 self-review, generic S1 review and S1 guidance tied to explicit user requirements. Grade real edits and fresh tests independently, allow correct candidates to remain unchanged, and require complete paired cost evidence within 2x before accepting an improvement. This harness does not change the live dual policy or establish a measured quality gain.

## 0.71.5

### Patch Changes

- Fix /connect getting stuck when selecting a saved provider connection. Active connections now open their model picker, and switching credentials waits for the refreshed provider and model catalog before continuing.

## 0.71.4

### Patch Changes

- Track accumulated friction with the agent's work instead of averaging sentiment or satisfaction. Repeated corrections and unresolved failures raise the Context thermometer from 0 to 5; neutral continuation preserves it and confirmed improvement cools it gradually. Display a single vertical bar filling upward beside Context without a label or numeric score. Reuse existing S1 telemetry to guide S2 toward a more specific correction, verification, or focused clarification without extra model calls.
- Show connected integrations before popular providers in /connect and CLI login, keep active connections first in account and reasoning pickers, and make adding another connection explicit. Preserve the selected S2 credentials in CLI setup and keep different OpenAI-compatible endpoints on the same host from overwriting existing provider connections.
- Stop a provider stream when a raw GLM-style call to an available tool leaks into ordinary response text. Report a non-retryable format error instead of allowing the malformed argument body to keep streaming. Preserve native tool calls, reasoning telemetry, and fenced examples.

## 0.71.3

### Patch Changes

- Keep coding benchmark edits and test execution in their owned fixture directories while retaining Step snapshots for independent repair grading. Order message evidence chronologically before comparing initial and final answers and selecting the first repair candidate.
- Extend reasoning evaluation with executable coding fixtures, independent checks, isolated single/dual comparisons across model pairs and experiments, and explicit cost and evidence completeness gates.
- Preserve provider-reported request cost, including zero, while retaining RedRouter's billing headers. Bundle a verified full models.dev catalog with decision models and canonical identities, exclude specialized models from S2, and use compatible decision offerings when selecting S1 without substituting a static catalog for a Router connection.
- Measure automatic coding repairs against the actual pre-repair Step snapshot, preserving independent initial and final oracle evidence without modifying the final candidate.
- Align the dual-reasoning OpenRouter runtime with the SDK's typed `/api/v1/systemone` endpoint while preserving saved alpha Decisions configurations and the selected connection's URL and credential. Follow the RedRouter catalog's canonical endpoint, refresh discovery without a stale client cache, retain safe S1 diagnostic codes, and keep Jev Router available as a generative S2 model. Recognize canonical `red/` router chains without rewriting routed model IDs.
- Document locally measured single versus dual coding results, independent behavioral evidence, cost and latency limits, and interrupted attempts without presenting the earlier read-only accuracy gain as coding effectiveness.
- Update native monitor progress in place with bounded, coalesced events while preserving terminal delivery and recovery. Observe reasoning repetition with bounded per-attempt state and content-free diagnostics without altering provider output or interrupting generation.
- Repair incomplete tool histories before sending requests and keep system and reasoning-effort updates after pending tool results. This prevents interrupted tool calls or instruction updates from producing invalid provider requests.
- Run S1 prompt classification alongside S2 without its initial wait. Apply persisted advice at subsequent Steps for the same user request, preserving user satisfaction telemetry even when feedback arrives late. Superseded advice cannot steer a newer request, and late results do not restart completed Sessions. Report post-completion S1 collection separately in the evaluation harness while retaining its tokens and cost. Performance and accuracy gains remain unmeasured.
- Preserve provider response bodies in session errors, show the provider's explanation when a response or compaction is blocked, and recognize Together/TGI context overflows so existing compaction recovery can handle them.

  Sanitized session exports withhold provider response bodies while retaining the original diagnostics locally.

- Bound provider header and stream inactivity waits to five minutes by default, respect customized or disabled limits, and reduce timeout retries. Preserve Gemini thought signatures when replaying parallel tool calls through OpenAI-compatible providers.
- Add a separately selected challenge corpus to reasoning evaluations, with six new coding families and fixed calibration and reserved splits. Record corpus identities in detector and recovery artifacts and reject comparisons across corpora. Keep historical results separate; model accuracy gains remain unmeasured.
- Preserve complete coding benchmark streams across quiet gaps longer than ten seconds, retaining final usage and cost evidence under the existing campaign execution deadline.
- Add opt-in S1 review of actual code snapshots with one scoped repair capped at four Steps, using existing permissions and foreground test commands. Add an equally bounded single self-review control, fixed-candidate detector evaluation, pinned reasoning variants and repair-funnel evidence. Inconclusive revised responses are no longer described as approved. Accuracy improvement remains unproven until a complete independent model evaluation passes.
- Keep pending questions and permission requests alive during inactivity cleanup, preserve the original Location of running background shells after a session moves, and let the server restart when a persistent terminal handoff has expired or become unavailable.
- Improve MCP reliability with bounded retries for transient remote connection and catalog failures, actionable HTTP and process-exit diagnostics, and graceful legacy session termination. Authentication failures, local process startup, and tool execution are not retried by the transient recovery policy.

## 0.71.2

### Patch Changes

- Offer the current connection and model in Dual setup, preserve the discovered and tested RedRouter decision endpoint, and retry only failed connection checks. Discover advertised decision models even when the filtered model catalog is empty and recognize routed JEV model versions.
- Include accumulated session satisfaction in dual-reasoning S2 prompts, with a 0–5 score, trend and evidence count. Reuse persisted S1 evaluations without additional model calls, distinguish insufficient evidence, and exclude Observe samples from both the prompt and mood indicator.

## 0.71.1

### Patch Changes

- Use `/dual` as the primary TUI command for configuring S2 and S1, with clearer command-palette and evaluation-panel labels. Keep `/setup` as a compatibility alias and point connection guidance and documentation to `/dual`.
- Keep complete OpenAI-compatible catalogs above 500 models. Reuse resolved router definitions, avoid rebuilding unchanged catalogs on every refresh, and restore saved model selections one catalog chunk at a time without retaining a second copy of the full catalog.
- Show a clickable New session action beside the prompt with the configured keyboard shortcut in muted text. Keep it discoverable with session tabs hidden, show /new when its keyboard binding is disabled, and ignore repeated new-session commands while a session is already opening. Keep session creation independent of transient screen remounts and ignore stale synchronization results after navigation.
- Show session satisfaction as five half-blocks with a 0/5 to 5/5 rating, right-aligned beside Context. Distinguish insufficient evidence with ?/5 and preserve the evaluation-panel click and visibility controls.
- Add `redcode restart` as a shortcut for `redcode service restart`. Bound terminal shutdown requests so explicit restart and stop can reach process termination when the server is unresponsive, and let the TUI restart recover when terminal handoff fails.

## 0.71.0

### Minor Changes

- Add asynchronous S1 observation and per-session reasoning controls, structured completion evidence and continuation context, and explicit S1 monetary accounting. Keep inference caching in the router. Add independent opt-in experiments for bounded S2 verification, Code Mode tool selection, reversible context curation and reviewable learning proposals, with authenticated evidence inspection and offline regression coverage.

### Patch Changes

- Align the satisfaction thermometer with the Context heading in the sidebar. Show its pending state as soon as dual reasoning is active, respect session reasoning overrides, and keep the prompt footer uncluttered.
- Retire the Design preview after approval into Plan: remove the CLI link, stop the open review's iframe and polling, and return HTTP 410 from preview links. Keep the immutable approval package available to Plan and Build.
- Coalesce Design review refreshes, preserve revision pickers on unchanged polls, reuse unchanged HTML publications within the same feedback round and bound cancellable Design app job requests. Keep the files sidebar scoped to the current session location after a worktree move. Explain incomplete recorded tool executions with their durable history references instead of an ambiguous missing-result placeholder.
- Keep operational drawers free of settled monitors and exited terminal panes. Reconcile unattended terminal exits, clear stale selection and focus, and preserve completion notifications and session evidence.

## 0.70.7

### Patch Changes

- Keep the Design app connected to its agent through persisted session messages and live session events, even when durable event payload retention is disabled. Reconstruct replies, tools, feedback and published revisions on reload, preserve saved feedback retries, and validate the complete browser-to-agent-to-preview cycle.

## 0.70.6

### Patch Changes

- Emit individual Design conversation events over SSE so the browser receives agent replies, execution activity and published revisions, including after reconnecting.

## 0.70.5

### Patch Changes

- Provide the global Session, execution and goal services to browser Design feedback and approval requests so variant actions reach the active session. Display the prototype link as a compact Preview line using the Design agent color.
- Show feedback delivery progress and persistent HTTP errors beside the Design composer, preserve the failed draft across reloads, and confirm when the agent receives feedback. Verify saved-feedback retry and actual agent delivery in the shipped browser smoke test.
- Use System One to select focused correctness checks before System Two answers, omit unreliable classification labels, and review correctness even for plain answers. Reduce repeated evaluator instructions and add a reasoning evaluation gate requiring better accuracy, no case regressions, and known total cost within twice single reasoning.

## 0.70.4

### Patch Changes

- Allow signed Design review links to reach their session-scoped ticket authentication instead of prompting the browser for the service password. Invalid or expired tickets remain rejected, and review cookies do not grant service API or Design permission access.
- Add a reproducible single-versus-dual reasoning evaluation with independent fixture grading, pinned upstream model validation, S1/S2 token accounting, and HTTP latency and byte diagnostics. Document the first complete 0.70.3 sample and its limits.
- Show MCP and monitor actions once in the activity drawer footer, with clickable action labels and muted hotkeys. Keep the footer on one line and scroll it horizontally in narrow panels instead of growing the drawer or wrapping shortcuts.

## 0.70.3

### Patch Changes

- Include System One evaluation tokens in session and goal budgets, including evaluations from descendant sessions. Show evaluator usage with unknown pricing instead of reporting it as fully priced.
- Preserve reported S1 token usage when answers fail semantic validation or a later evaluation batch fails. Session and goal budgets include that usage while incomplete evaluations remain unavailable.

## 0.70.2

### Patch Changes

- Resolve setup generation checks in the selected project and wait for its provider plugins to activate, so saved connections are available to the S2 probe.

## 0.70.1

### Patch Changes

- Keep MCP and Monitor lists inside bounded scroll areas, including expanded tools and evidence, and give sidebar MCPs their own scrollbar.
- Make setup select a saved connection and then its model for S2 and S1. Remove manual S1 model entry and skipped selections, expose named evaluator accounts, and read RedRouter generation and decision capability catalogs while retaining legacy discovery. Keep connected routers selectable while their initial catalogs load and hide the previous account's model catalog while switching connections.
- Interrupt repeated edits with identical replacement text after one recovery warning, including calls that change file paths. Keep Design loop protection active when a session has inherited Build permissions. Explain how Design previews resolve dependencies and prevent misleading shell or symlink recovery instructions.
- Accept structured design-system metadata, keep Design, Plan and Build in the same session worktree including temporary worktrees, resolve hoisted project dependencies without manual symlinks, show a persistent prototype review link, and separate Design tasks from Build tasks with an approved-plan handoff.
- Keep the connection selected in S2 setup and sessions when another account becomes active. Router models resolve from that connection's persisted catalog and endpoint; missing credentials or models produce an explicit error instead of switching accounts. Native compaction checkpoints cannot be reused across saved connections.

  Upgrade older persisted router catalogs before exposing their models, so saved selections remain resolvable when the router is temporarily unavailable during an update.

  Show HTTP status, duration and response bytes on OpenAI-compatible discovery errors, record router catalog diagnostics, and distinguish a successful catalog check from a generation test. Expand mandatory CI contracts for model selection, session persistence, goal recovery, monitors and MCP authentication/lifecycle.

- Use port 35555 by default for the Redcode background service while preserving explicitly configured ports.
- Show upstream HTTP status, complete response time and received body bytes when testing remote model APIs. Check saved Router credentials against their actual catalog, report empty catalogs as failures with model counts, show persistent results after authentication and S1/S2 setup probes, and support rerunning checks from the account menu or `redcode auth check`.
- The stop-loss spend clock excludes time spent executing tools, counting overlapping tools once, so long builds and tests do not cause a time-spend warning on their own. The wait budget for an external job still uses wall time. Releases now require the vault coverage check and the smoke against the shipped binary to pass, and CI runs the restored harness, provider and Design regression suites.

## 0.70.0

### Minor Changes

- Connecting an OpenAI-compatible endpoint now recognizes a RedRouter (by its capabilities document, or by serving only System One models) and files it as the RedRouter integration, so the router keeps its catalog, routes, key role and capabilities however it was added. For any other endpoint, a model limit the endpoint's `/models` does not report is taken from the models catalog by model id, dropping router prefixes such as `openai/` or `cc/`, before falling back to a conservative guess that provider size refusals correct later.

## 0.69.0

### Minor Changes

- Connecting an OpenAI-compatible endpoint now asks for the API base URL and the key, and nothing else. The models and their context and output limits are read from the endpoint's `/models` (now also from the fields vLLM, LM Studio, OpenRouter and llama.cpp use), and the provider ID and display name come from the host, with a suffix if that ID is taken. The provider ID, display name, API, extra headers, model IDs and limits moved behind one "Customize the connection?" question that defaults to no.

### Patch Changes

- The model picker has a Refresh action (`ctrl+r`) beside Connect an integration and Favorite. It reloads the location's services, which asks every connected provider for its models again, then reads the list back into the picker.
- While the satisfaction indicator has not read enough prompts to show a stage, the footer now shows a quiet `mood 1/3` count in dual reasoning, so you can tell it is there and what it waits for. A count that stays at zero means System One is classifying your prompts without enough confidence to read a reaction from them.

## 0.68.0

### Minor Changes

- The composer panel has a new System tab after Terminals. It shows the Redcode version, the runtime and platform, the server's process, uptime and memory, and its URLs; the database, which is a local SQLite file with its path, size, write-ahead log and row counts, or a remote database by protocol and host only, never a token; and where the config, data, state, cache, log and temporary files live. It refreshes while it is open, and `r` reads it again. The server gains a `GET /api/system` endpoint for it.

## 0.67.0

### Minor Changes

- The satisfaction indicator now also reflects whether the work is getting where you asked. Turns the harness had to end (a stop-loss, goal, loop or step-limit stop) lower the stage a little, and work that picked up again after a hint raises it a little, over the last five prompts, never by more than what your own reactions say. `/satisfaction` shows or hides the indicator, and the choice is remembered.

## 0.66.0

### Minor Changes

- The prompt footer now shows how the user is taking the session: a block glyph that grows across five stages (frustrated, rough, steady, good, great), coloured from red to green. It is read from what System One already classifies for every prompt, how your message judges the previous work (approves, corrects, rejects) and how frustrated it sounds, weighting the latest prompts most, so it costs no extra model call and stores nothing. It appears in dual reasoning once three prompts have been read, works in any language, and clicking it opens `/intelligence`.

### Patch Changes

- Make the model picker larger: it now opens centered at the extra-large width and uses most of the terminal height instead of half.
- The Monitors tab now takes the same room as the other composer tabs: its empty message is one line like theirs, and its list shows at most five rows instead of six.
- The S1 evaluator step of the reasoning setup now lists only services that already have an active connection, like the S2 model step. It no longer asks for an API base URL or key inline for services that are not connected.
- The S1 indicator in the prompt footer now says what happened instead of "S1 needs attention", which read like something was down. It shows "S1 unavailable" (in the warning colour) only when System One could not be reached, and "S1 unsure" or "S1 flagged answer" (in the informational colour) when it answered without a confident reading or found a problem with the last answer. Click it or run `/intelligence` for the details.
- At the end of a turn with an active goal in dual reasoning, System One now judges the goal and reviews the final response at the same time instead of one after the other, so the turn settles in the time of the slower request rather than the sum of both. If the goal continues, the review that was started is cancelled.
- `redcode setup` and the web reasoning settings now choose the System One evaluator the way the terminal `/setup` does: only from services that already have an active connection, with that connection's own credential. The command no longer asks for an API base URL or an API key, and the web page no longer shows a key field. With no connected service it tells you to run `redcode auth login` first.
- The stop-loss now records what it decided not to do and whether its hints helped, so its calibration can be measured. A signal that System One read as no reason to intervene is logged as dismissed, and work that moves after a hint is logged as progress. `redcode debug guards` prints a Stop-loss section with how many signals were checked, how many System One let through, how many hints were given and how many were followed by progress, and its `--json` output carries the same counts.

## 0.65.0

### Minor Changes

- A project's secrets now live in its `.env` file, the convention every project already follows. The vault reads the `.env` at the root of the repository (the main checkout, from any linked worktree) and shows each variable as a reference: `GITHUB_TOKEN` is `{vault:github-token}`. A secret you paste, set with `/vault add` or `redcode vault set`, import, or that the agent asks you for with `vault_request` is written back to that file, under the variable it was assigned to when the text says so (`GITHUB_TOKEN=ghp_…`), and `.env` is added to `.gitignore` when the project is a git repository. Secrets survive a restart, edits you make to the file are picked up while a session runs, and forgetting a name removes its line. Only variables named like credentials, or holding a recognized secret, are hidden from tool output, so `PORT` and `NODE_ENV` stay readable. A token the agent captured from a tool's output stays in memory only. The guidance the agent receives now says secrets come from `.env`.

## 0.64.0

### Minor Changes

- `redcode acp` again accepts the governed RedSkills child Agent contract. A parent that sends `_meta.redskills.childAgent` with `session/new`, `session/load`, `session/resume` or `session/fork` gets the parent binding (version, parent session, worker and authority) back in the session response, in every prompt outcome including cancellation, and in every permission request of the turn. The child refuses to start with `invalid params` when the contract is malformed, when it inherits `GITHUB_TOKEN`, `GH_TOKEN` or any `REDSKILLED_*` variable, or when an MCP server points at redskilled, so GitHub and redskilled authority stay with the parent. Ordinary editor sessions are unchanged.
- Several features whose backend already existed are available in the interfaces again.

  The MCPs tab in the TUI can reconnect every enabled MCP server (`R`, asks first when a connection is live) and reload the MCP configuration (`L`), which re-reads the config files and drops servers added or turned off for this run. The API has matching `mcp.restart` and `mcp.reload` routes.

  `/worktrees` in the TUI shows each worktree's state (dirty, merged, clean or missing), size and last activity, and a clean action (`ctrl+l`) removes merged, idle worktrees without uncommitted changes after a confirmation, using the same rules as `redcode worktrees clean`.

  Removing a provider in the TUI (`ctrl+d` in the provider list, or "Remove provider…" in its accounts) and in the web provider settings now shows what will be removed, such as saved credentials, config entries and, for a router, its MCP server, and asks for confirmation, like `redcode auth remove`.

  The model pickers in the TUI, the S2 picker in `/setup` and the web model picker no longer list RedRouter pinned offers as separate models. `ctrl+o` in the TUI, or the offers row on the web, expands a model's offers with provider, price and availability, and choosing one selects that pinned offer.

  The web "Reasoning roles" settings can now set the reasoning mode, the S2 principal and fast models and the S1 evaluator. Connections are checked before saving. When a check fails, both the web and TUI `/setup` show the reason (credential, HTTP status, timeout or unreachable) and offer Retry.

- Secrets you paste into a conversation are moved into a per-project vault before the message is stored, and the model only ever sees a reference such as `{vault:github-token-1}`. Known token families (GitHub, GitLab, OpenAI, Anthropic, OpenRouter, AWS, Google, Slack, Stripe, npm), JWTs, PEM private keys, passwords in URLs, credential query parameters and literal values under secret names such as `API_KEY=…` are replaced in the prompt text, in queued and steered prompts, in text attachments and in the `/compact` focus; mentions keep pointing at the right text. Long random-looking strings that might be hashes are left as they are. A secret belongs to the session's project, which all worktrees of a repository share, and no other project can see or use it.

  The shell tool passes a vaulted value to the command through an environment variable set only for that process, so the command you approve, the stored tool call and the process list show the reference. `webfetch` URLs and MCP tool arguments resolve references in process when the call runs. No other tool resolves them. Tool results, shell output, background shell notifications, tool errors and the output of commands you run with `!` have every vaulted value of the project replaced by its reference before they are stored or sent to the model.

  The TUI shows a notice under the protected message and a toast, and `/vault` lists the names and kinds in the current project's vault and forgets an entry. Values are never shown. In this release the vault is kept in memory and is emptied when the service restarts. Anything you sent before it was vaulted stays in your history and with your provider, so rotate it.

- With dual reasoning, System One now also reads each new message for secrets or personal data written in prose that pattern detection cannot catch, such as "my password is …". It only ever sees the message after vaulted values became `{vault:name}` and recognized secrets became `[redacted:kind]`, and it judges that one message on its own. A message it flags is kept out of compaction summaries, their anchors and recent context, and titles from then on, and the TUI and the web app show a notice under it and a toast. The notice says the message is still in the current conversation, that the original stays in your local history and was already sent to your provider, and that anything real should be rotated. An answer System One could not give, or gave without a clear lead, counts as not checked, never as clean.

  Remove from context, in the message actions, in `/restricted` or under the notice in the web app, replaces a message with `[message withheld: restricted content]` in every later request to the model. It is never automatic, since the message may carry an instruction you still want, and stored history is not rewritten.

  Before a compaction checkpoint is saved, System One also reviews the checkpoint on its own for restricted content. A flagged checkpoint is rewritten once without it; if that fails or is flagged again, the pattern redaction that always runs is what protects it. An unavailable review neither approves nor blocks the checkpoint.

  The vault notice now says that the replaced secrets are no longer part of the context sent to the model from now on.

- `--yolo` is its own mode again. `--auto` approves permission prompts that no rule denies and leaves the repository guard in place, so destructive Git commands such as `git reset`, `git stash` or a forced push are still refused. `--yolo` (also `--dangerously-skip-permissions`) does the same and lifts that guard for the session. Deny rules, secret protection, authentication and automatic worktrees apply in both modes. Both flags now explain this in `--help`, and a session in yolo mode shows `yolo` in the warning color in the prompt footer and a toast when it starts.

  A turn whose agent sets no `steps` of its own is now bounded by `experimental.turn_steps` (default 400): the last step runs with tools off and asks for a report of what was done and what is left, and new input starts the count over. Set it to `false` to remove the ceiling. A V1 `turn_steps: { stop_at }` setting carries over.

  A language server that exits at startup because its Node runtime rejects a flag in the inherited `NODE_OPTIONS` restarts once without that flag instead of staying broken.

- The agent can now use, obtain and ask for secrets without seeing them. A `{vault:name}` reference works anywhere in a shell command, in single or double quotes, heredocs and JSON bodies, on bash, zsh, sh and PowerShell: the shell reads the command with the value written in on standard input, so it is not in the process arguments, while approvals and history keep the name. Secrets in shell, webfetch and MCP output, such as a token a login returns, are stored and shown as new references, and the shell tool's `capture` stores an opaque value by JSON path or pattern. The new `vault_request` tool asks you for a missing secret in a masked field in the TUI and the web app, and `/vault add`, `/vault import`, `redcode vault set` and `redcode vault import` pre-load secrets. The first time a secret goes to a new host, local command, MCP server or file you approve that pair once or always, and a token captured from a host may go back to it without asking. References become values only in `.env`-style files git ignores; other files keep them as text. The agent is told how the vault works and which references the project holds. Values still live only in memory until the service restarts.

## 0.63.0

### Minor Changes

- Give agents twice the room before Redcode stops, corrects or refuses them. Only the defaults change: a value set in `redcode.json` still wins, and the safety caps on output sizes, deadlines, permissions and quota waits stay as they were.
  - Loop guard (`experimental.loop_guard`): identical calls are corrected at 6 instead of 3 (`correct_at`) and end the turn at 10 instead of 5 (`stop_at`), a call whose answer keeps changing is pointed out at 24 instead of 12 (`nudge_at`), and failed todowrite calls end the turn at 16 in a row instead of 8.
  - Stop-loss (`experimental.stop_loss`): the same result or error is a signal at 6 instead of 3 and strong at 10 instead of 5, following the loop guard; no progress is a signal after 10 steps instead of 5 (`idle_at`), so the hard ceiling moves from 15 to 30 steps; spend is a signal at 300k new tokens instead of 150k (`tokens`) or 30 minutes instead of 15 (`minutes`), and spend alone ends a turn after 12 steps without progress instead of 6. Failed task updates are a signal at 10 instead of 5. Dual reasoning checkpoints come every 16 steps instead of 8 (`every`) with a cooldown of 6 instead of 3 (`cooldown`), a turn gets 4 hints instead of 2 before a persisting signal ends it, and a status check of an outside job may keep answering the same for 60 minutes instead of 30 before you are asked.
  - Goals: a goal started without a step budget gets 100 steps instead of 50, and it pauses after 4 continuations without verifiable progress instead of 2.
  - Subagents: nesting depth 2 instead of 1 (`experimental.subagent_depth`), so a subagent may start subagents of its own; 8 foreground subagents in flight instead of 4 (`subagent_limits.concurrent`), 24 new subagents per request instead of 12 (`subagent_limits.per_request`), 8 background subagents instead of 4 (`background_subagents_max`) and 8 foreground subagents running at once instead of 4 (`subtask_concurrency`).
  - Provider retries: a failing model call is retried 20 times instead of 10, about three minutes of backoff instead of one and a half. A quota or rate limit that resets more than 2 minutes away still ends the turn at once.
  - Code Mode (`experimental.code_mode`): a program may make 100 tool calls instead of 50 (`max_tool_calls`), run for 240 seconds instead of 120 (`timeout_ms`) and keep 2 MB of result and logs instead of 1 MB (`max_output_bytes`).

- RedRouter model suggestions appear on their own again. With a RedRouter model whose router serves its MCP server, Redcode now asks the router's `recommend_models` by itself when the session attaches images the model cannot see, needs tools it cannot call, reaches 85% of its usable context, keeps failing at the provider (two failures in a row), runs out of quota or is rate limited for longer than a retry waits, or when the catalog lists a model of the same connection at least 40% cheaper that keeps every capability. Each trigger is asked once per model (the cheaper equivalent once per session), in the background, so a step never waits on it or fails because of it. The card still never suggests a model that loses a capability the session needs, `keep` silences that trigger for the session, and nothing switches until you accept. Switching from the card (or `/switch-model`) now switches the session itself, so a retry that is waiting on the old model is retried at once on the suggested one. Turn suggestions off with `experimental.model_suggestions: false`.
- Close a batch of V1 port leftovers.
  - `redcode run` and the mini TUI work in the real working directory instead of a possibly stale `PWD`. With a prompt in the arguments, `redcode run` waits at most two seconds for piped input to start, so a wrapper that never closes stdin no longer hangs it; piped data that starts in time is still read in full, and a run whose only prompt is stdin still reads it to the end.
  - The ACP agent introduces itself as Redcode and offers `redcode auth login` (method `redcode-login`, as in V1). Updater messages and the GitHub agent's footer and logs name Redcode.
  - `--reasoning single|dual` on `redcode`, `redcode run` and `redcode serve` overrides the saved reasoning mode for that invocation, like `REDCODE_REASONING`. Outside `serve` it requires `--standalone`, since the shared background service keeps its own mode.
  - Form field descriptions, such as the plan under approval, render as Markdown like the transcript.
  - `design.gate: true` makes Design approval wait for a completed layout audit of the published revision at every configured viewport class, and `design.viewports` (`mobile`, `compact`, `desktop`) narrows the classes the audit covers. Both are off by default.
  - When the server listens beyond loopback, the Design review notices in the TUI and `redcode design` also give the review's address for another device on the network.
  - `REDCODE_DISABLE_WHITEBOARD_DOWNLOAD=1` stops the whiteboard bundle download again; the whiteboard then reports itself unavailable with the reason.
  - TUI plugin cleanups and TUI exit disposal stop waiting after two seconds, and an npm plugin install that does not finish within five minutes fails with a clear error instead of holding the install lock.

- RedRouter now hears what System One made of each request: the prompt classification sends `x-red-router-hint` (complexity, deliberation, tier, the user's feedback and frustration, and `needs_tool` when a skill was recommended) and turns the router's own decision layer off when System One already chose a skill. A router that reports no active account for the model is no longer retried: the turn ends with a message saying to connect one in the router's dashboard.

  Monitors announce themselves: `monitor.started`, `monitor.finished` and `monitor.expired` are published on the event stream, and the TUI Monitors tab and prompt footer indicator follow them instead of re-reading on heuristics and a background timer (the tab still re-reads while it is open and a monitor runs). A finished monitor no longer wakes a Session whose originating turn was interrupted, whose goal is paused or blocked, or whose person wrote since it started; its result waits for the next turn and says which of those happened. A monitor that ended without a result says the watched state is unknown.

  A router catalog refresh that changes the model list publishes `provider.catalog.updated`, and the TUI shows a toast such as `RedRouter catalog updated: +2/−1 models`.

- Tasks now have a short title next to their full text. `todowrite` and `plan_exit` tasks take an optional `title` (one imperative line of up to 80 characters) while `content` keeps the whole task and its acceptance detail, which is what the model reads back in results, reminders and blockers and what the completion gate checks. A task without a title, including every task written before this version, is labelled with the first line of its content, cut at its first sentence or at 80 characters on whole characters, so accents, CJK and emoji are never split.

  The sidebar Todo list shows one title line per task and at most one line of its reason, however long the model wrote them, instead of wrapping a long task over dozens of rows. Click a task to expand it in place with its full content, what it is done when, the reason, the request it came from and its evidence; click again to fold it. `redcode run` and the mini TUI print a task update as a single line of task titles, and any other tool whose input is not summarized is cut to one line instead of printing its whole input.

### Patch Changes

- Compaction no longer copies secrets pasted in chat into the checkpoint. `/compact` and automatic compaction redact API keys and tokens (OpenAI, Anthropic, OpenRouter, GitHub, GitLab, AWS, Google, Slack, Stripe, npm), JWTs, PEM private keys, `Authorization` headers, passwords in URLs and credential query parameters, and secret-named assignments such as `API_KEY=…`, `"password": "…"` or `token: …` before the summarizer reads the conversation, and again in the summary it writes, the quoted user requests, the file and identifier anchors, the verbatim recent part and the `/compact` focus. A redacted value reads as its kind, such as `[redacted:github-token]`, and the summary prompt tells the model to name a credential by what it is instead of repeating it. Session titles are generated from, and saved as, redacted text too.

  Checkpoints written by earlier versions keep what they copied in their stored history, which is left as it is; they are redacted as they are read into a model request and when the TUI and the app show them, and a later compaction no longer carries their anchors forward unredacted. The original messages stay in the session and were already sent to the provider, so rotate anything you pasted.

  A failed service boot's reason masks credentials with the same kinds instead of `***`.

## 0.62.0

### Minor Changes

- Approve and reopen a design from the app's Design tab. A design whose review is open shows Approve, which asks for confirmation before approving its published revision as a whole and handing the session to Plan; an ended review shows Reopen review. A refused approval, such as a feedback round whose notes have no recorded outcome yet, shows the server's reason in an error toast, and the list refreshes after each action. The new strings ship in English and Brazilian Portuguese.

  The browser review message and the approval handoff line are now written and read back from one shared definition, so the terminal and app transcript cards can no longer drift from what the Design agent receives.

- Add a Monitors tab to the TUI composer drawer. It lists the session's monitors, running ones first, with their state (running, succeeded, timed out, failed, cancelled), what they watch (the polled command or the probe, such as `probe: GET https://…`), the time left before the deadline, the last result or matched condition on one line, and whether the result was delivered. Enter expands the full evidence and ctrl+d stops a running monitor; the external job keeps running. `/monitors` now opens the drawer on this tab instead of a separate dialog.

  While a monitor runs, the prompt footer shows "N monitors", and a monitor that finishes while the tab is out of sight shows a short toast with its outcome. Sessions without monitors show neither. The list refreshes when a monitor starts or reports, when the session goes idle, and every two seconds only while the tab is open or a monitor is running. Add a storybook story for the tab.

- OpenCode Zen and Amazon Bedrock are opt-in again. A fresh install no longer loads OpenCode Zen's free tier through the public key, so no free Zen model becomes the default and the first prompt no longer fails with a Zen free-tier error. OpenCode Zen loads with an API key (environment, saved or configured), a connected Console account, or a `providers.opencode` (V1: `provider.opencode`) entry in the configuration; a bare entry still opts into the free models. Amazon Bedrock no longer loads just because AWS credentials are present in the environment or `~/.aws`: connect it with a Bedrock API key (saved or `AWS_BEARER_TOKEN_BEDROCK`), or add a `providers.amazon-bedrock` entry or a configured `profile`. System One's "OpenCode Zen — Jev Free" transport is unchanged.

  With no provider connected, sending a prompt in the TUI explains that none is connected and opens the connect dialog, and `redcode run` stops before creating a session with "No provider connected. Run `redcode` and use /connect, or set a provider key". When the default model is not configured, a model reached only through an anonymous free tier is chosen only if no connected provider offers one.

### Patch Changes

- Open the Design review in Chrome or Chromium again when one is installed, as the schema already promised: the TUI, `redcode design` and the app pick an installed Chrome, then Chromium, else the system browser, without starting anything to find them. `design.browser` (or `REDCODE_DESIGN_BROWSER`) now also accepts `chrome` and `chromium` to pick that family, and `app` to open the review as a Chromium app window (`--app=<url>`) without tabs or an address bar; `default` keeps the system browser, and an app name or executable path works as before. A picked browser that fails to start falls back to the system browser, and WSL keeps the Windows default browser.

  The web and desktop app now claim the review launch through the server like the TUI, so a review already open in another tab or requested moments ago from any surface is reported instead of opened twice. The web app opens the tab on the click itself, so a popup blocker no longer swallows it; when the tab is blocked anyway, the toast carries the link with an Open review action. `redcode design <session>` claims its launch the same way and still prints the link first. Review links follow the address the client reached the server at, so a client on another device gets a link it can open, and a client that connected to a wildcard bind address gets loopback instead of `0.0.0.0`.

- The background service answers its own routes again when it serves the web app. Legacy RPC (`POST /rpc`, used by `redcode-rpc-sidecar`) no longer fails with HTTP 405, and a Design review no longer opens blank: `/design/session/...` pages reach the server instead of receiving the web app's index page, whose `/_assets/*` scripts the Design app cannot serve.

## 0.61.1

### Patch Changes

- Explain why the background service failed to start instead of only reporting that it failed. The startup error, `redcode service status`, and the service's failed responses now carry a short redacted reason, the log file that holds the full cause, and the `redcode service restart` recovery command. Stop spawning new service processes once one fails to start, so a taken port or an invalid configuration is reported right away instead of retrying until the startup deadline.

## 0.61.0

### Minor Changes

- Restore the Design surfaces in the web and desktop app: a Design tab lists the session's designs with their review state, revision, approval and design system, opens the browser review, and comes forward once when the agent publishes a new preview. Browser review feedback shows as a compact card with the message, numbered notes and attachments, and an approved Design marks the transcript.

  Show System One response review notes in the app transcript, including answers revised after S1 review, add the RedRouter model suggestion card with switch and keep above the composer, and show the effective S1/S2 roles and their origin in the model settings. The new app strings ship in English and Brazilian Portuguese.

- Restore the V1 compaction controls on the V2 runtime. `/compact <focus>` steers the summary in the TUI and the web app: the focus travels with the compaction request (`focus` on `POST /api/session/:sessionID/compact`) and the summary gives it the most detail. A later `/compact` that joins a pending one keeps the first focus, and requests queued before this release still run.

  The recent history kept verbatim beside a summary now scales with the window: a tenth of the usable context, between 8k and 60k tokens and never more than a quarter of a small window, instead of a fixed 15k (`compaction.keep.tokens` still sets it exactly). A huge pasted request no longer rides every later request whole: once it exceeds its share it is kept as a head and tail around a `[middle elided: N tokens]` marker, and when the provider refuses a summary request whose newest exchange alone is too large, that exchange is sent the same way instead of failing the compaction.

  When less than 5% of the context is left and automatic compaction is off or paused, the model gets one chronological reminder to finish the current step and hand off cleanly; it drops out once a compaction frees room.

  Add `compaction.background` (off by default): shortly before the threshold, the summary is prepared beside the running step and committed at the next step boundary that needs it, as long as the history it covers is unchanged. Preparation never writes a checkpoint, is cancelled when the session goes idle, and its usage is billed as compaction.

- Restore the full Design mode instructions on the V2 runtime: targets (web, app and presentation) and their viewports, the design-system contract with `.red/DESIGN.md`, variants and variant operations, screens, params, stable `data-design-id` markers, the feedback-round verify protocol, the two-cycle quality loop and todo evidence. Design mode again edits only the prototype and never replaces product code with prototype markup.

  Plan and Build receive the approved Design requirements, selected variant, target product files and implementation contract as Session context again, so they survive resume and compaction instead of living only in the approval message. With dual reasoning, a Design turn or a request System One routes as design starts identifying the design system in the background, so creating a design no longer waits for it. Add `design_history` to list a design's revisions and restore an older one as a new revision.

- Restore the Design review cards in the TUI on the V2 runtime: browser feedback shows as a compact card (target, revision, variant, operation, numbered notes, attachments) instead of the full `<design-review>` message, an approval shows the approved variant with a link back to the review, and a created design shows its target and design-system chip with the identification line, also when tool details are hidden. Add a storybook story for the cards.

  Open the browser review at most once per review again. The server counts connected review pages and grants one launch per 15 seconds, so `/review`, `/design-review` and a newly published revision open no duplicate tab; a publish opens the review only when no page follows the session, a failed launch gives its claim back, and an already open review is reported instead of opened. `REDCODE_NO_BROWSER` still prevents every launch and shows the link. In app mode, review and presenter links to redcode's own server now redirect to the design app, through a waiting page with download progress while the app downloads or starts, and the TUI shows the first download's progress as a toast. `redcode design --target web|app|presentation [--platform ios|android]` skips target detection again, running the session on a private server that receives the forced target.

- Restore Redcode observability on the V2 engine. The TUI Context sidebar and the app's context tooltip show the latest step's latency and output speed. Latency runs from the request to the first text, reasoning or tool input; speed counts tokens between the first output and the end of the response, so tool runs never count, and when the provider reports reasoning that did not stream, only the visible output is rated. Nothing is shown when there are too few tokens or too short a window to mean anything. Assistant messages gain `time.first`.

  The running prompt footer says what the assistant is doing (waiting for the model, thinking, responding, running a tool) and which step a long run is on, says plainly when nothing has arrived for 90 seconds, and shows the latest stall or loop guard warning of the run.

  A failed provider request names its provider, model and request URL, with credentials, query string and fragment removed, in the TUI, in `redcode run` and in the log. An unexpected server error answers with a 500 whose body carries the cause's first line, an `err_xxxxxxxx` reference logged next to the full cause, and the log file to read.

  Add a global `--verbose` flag (also `REDCODE_VERBOSE=1`) that traces the boot phases to stderr until the TUI takes the terminal, writes the trace to the log, and logs activity at debug level. `redcode debug startup` prints the same phases, and `redcode debug memory` reports this process's heap and resident memory, the background service's resident memory, the database size and session counts.

- One `/goal` command replaces the five goal entries in the TUI slash menu. `/goal <objective>` sets a goal, `/goal pause|resume|drop|status` and `/goal budget $5` (or `5$`, `200k tokens`, `40 turns`) control it, and `/goal` alone shows the goal's status with the actions that apply. A goal budget in turns sets its step budget: `40 turns` lets the goal use 40 model steps. In dual reasoning, other text is read by System One in any language ("pausa isso por enquanto"), and the TUI asks when the reading is unsure, never dropping or replacing a goal below 85% confidence without confirmation. Without System One the text becomes the goal when none is unfinished, and the TUI asks otherwise. `/goal-pause`, `/goal-resume`, `/goal-drop` and `/goal-budget` keep working when typed, hidden from the menu. The new `POST /api/experimental/session/:sessionID/goal/command` reads a `/goal` text without acting on it.
- Restore the /goal loop on the V2 runtime: an active goal continues through a durable synthetic prompt after the agent stops, until goal_complete verifies it or it is blocked, paused, out of budget, interrupted or stops making progress. With dual reasoning, System One judges each stop as progressing, stalled or blocked and never completes a goal itself. Subagents receive the parent's goal, and the parent waits while background subagents run.

  Restore per-prompt System One classification with bounded session context. It feeds the Design target, task priority and a skill shortlist, and never blocks a prompt. With dual reasoning, System One also reviews the final response: an established issue gets one repair pass, and an unresolved or unavailable review leaves a visible note instead of approving the answer silently.

- End the turn at once when a rate limit or quota resets more than two minutes away, with a message naming the provider, model, and local reset time (`quota exhausted until …; switch model with /model or wait`), instead of waiting up to fifteen minutes. The reset is read from Retry-After, the router's retry-at header, or an "until <time>" in the error. Selecting another model while a retry wait is pending ends the wait and continues with the new model on fresh attempts.

  Restore the `/connect` wizard for any OpenAI-compatible endpoint: base URL, provider ID, display name, Chat Completions or Responses API, optional model IDs, extra headers, and context and output limits. Connecting checks the key and URL against the endpoint's `/models`, discovers its models, writes the provider to the global configuration, and keeps the key in the credential store.

- Restore self-update for mise installs of `github:reddb-io/redcode`: `redcode upgrade` and automatic updates move the mise pin, confirm the new version is the active one, and explain when mise's `minimum_release_age` holds a release back. Honor every `REDCODE_*` environment variable as an alias of its `OPENCODE_*` name, and load `config.jsonc`, `config.json` and `redcode.json(c)` from `~/.red/code` again, above `opencode.json(c)`.
- Restore RedRouter cooperation on the V2 engine. Requests tell a detected RedRouter what it advertised it reads: the `x-red-router-hint` for combos that pick their member per request, the reasoning header (a person's own variant is never overridden), and the token saver and decision layer turned off where the prompt must stay whole. Responses report the model that served each step and its cost, which the step's spend now counts, and a new catalog version refreshes the router's models at once.

  Models whose router accepts automatic reasoning offer an `auto` variant first, which leaves the effort to RedRouter's reasoning autopilot. Flat model ids carry their offers, and every offer with a pin id can be selected as its own model with its provider, route, price, limits and thinking levels. Combos plan for their strictest member when they state no parameters of their own, and never ask for a forced tool choice that any member refuses.

  The RedRouter key's role and MCP server are read on each catalog refresh and saved on the provider, and the key's MCP server is registered automatically (a server you configure under the same name wins). Its key-management tools (creating or listing API keys, reading another key's usage) always ask, can only be allowed once, and are never approved by permission rules, saved approvals, auto-accept or `--yolo`.

- Restore RedRouter model suggestions on the V2 engine. When the router's `recommend_models` tool offers a usable model of the same connection (vision the current model lacks, a larger context, a much cheaper equivalent), the session records it and the TUI shows a compact card above the prompt with the reason and the price, context and capability deltas. `/switch-model` selects the suggested model for the session, `/keep-model` dismisses it and stops that kind of suggestion for the session; nothing switches until you accept. Turn suggestions off with `experimental.model_suggestions: false`.
- Restore the V1 repository guard on the V2 shell tool. `git reset`, `stash`, `clean`, `restore`, `checkout`, `read-tree`, `checkout-index` and `update-ref`, forced or deleting pushes, branch deletion, discarding switches, worktree removal, `reflog expire`, Git directory overrides and a recursive `rm` of the repository or one of its parents are refused before any prompt, with a message saying nothing ran and what to do instead. The guard reads the parsed command words (quotes, paths such as `/usr/bin/git`, `sudo` and `bash -c` scripts included), never prose, and a permission rule you write for the command, such as `{ "action": "shell", "resource": "git stash *", "effect": "allow" }`, lifts it; a wildcard default does not.

  Interrupted tool calls tell the model what it needs to know. A call cut off by a cancel, a stall or a dead process now reads "its outcome is unknown: it may not have run, or it may have partly run. Check the current state before repeating it" (a read-only tool says nothing changed), a stopped foreground shell command carries up to 2,000 characters of what it printed, and the next message you send carries one reminder to check state before repeating side effects. Truncated tool output whose full copy cannot be saved (a full disk, an unwritable data directory) now returns the bounded preview with a notice instead of failing the tool call.

  The TUI folds consecutive failed `todowrite` calls, across assistant messages, into one "Todo update failed ×N" row with the latest refusal; clicking it lists every refusal, and a single failure fixed on the next call is hidden. Question, permission and plan approval dialogs no longer freeze: an answer the server has not confirmed after 10 s (30 s for a remote server) shows a notice and re-reads the pending requests, so a request the server no longer has closes its dialog, and dismissing twice within 5 s (Ctrl+C or Esc) closes it locally. Other errors keep the dialog open with the message.

  Session budgets can come from the configuration: `session.budget` (`max_cost_usd`, `max_tokens`) in the global or project config applies to every session without a budget of its own. `redcode run --max-cost 2.50` and `--max-tokens 500k` set the session's budget for the run, and `redcode run` exits 1 when a budget stopped it. Nothing is limited unless you set a limit, and the model never sets one.

  The models catalog keeps working on networks that block the public endpoints: `REDCODE_MODELS_URL`, then the global `models.sources` list, then `https://models.opencode.ai/api.json` and `https://models.dev/api.json` are tried in order, each with a 30 s timeout. A source that answers 401, 403, 407 or 451, fails with a proxy or TLS error, or returns a page that is not a catalog is skipped for 1h, then 6h, then 24h; the backoff is persisted, the source logs one warning, and a block page never replaces a good cache.

- Keep several TUIs, `serve`, `run` workers and the design app working on one shared database: write transactions take the write lock as they begin and retry whole with jittered backoff when another process holds it, migrations run under the write lock, the WAL switch tolerates a concurrent opener, and a failed statement names its kind and SQLite code.

  Turn Code Mode off by default and advertise tools directly again. Set `experimental.code_mode.enabled` to `"on"` to call tools through `execute`, with each program limited to 50 tool calls, 120 seconds not counting permission prompts, and 1 MB of output (`max_tool_calls`, `timeout_ms`, `max_output_bytes`).

- Restore Enter-steers and Alt+Enter-queues on the V2 engine. While the agent works, Enter steers: your prompt reaches the agent at its next step. Alt+Enter (`prompt.queue`, in every encoding: kitty `CSI 13;3u`, modifyOtherKeys `CSI 27;3;13~`, and `ESC CR` once the terminal has reported Shift+Enter on its own) or the new `/queue <text>` command queues it for after the turn instead; `<leader>return` still queues too. When the session is idle, Enter and Alt+Enter both just send. With an empty prompt, Enter steers the most recently queued prompt. The busy hint reads `enter steer · alt+enter queue`, or names `/queue` where Alt+Enter may not arrive. Mini follows the same keys and `/queue`. In the web app Enter steers, and Alt+Enter (like Mod+Enter) or `/queue <text>` queues; the submit hint now shows Alt+Enter.

  The new `prompt.steer` keybind is unbound by default; a config that still sets `"input_steer": "alt+return"` keeps Alt+Enter steering, and V1 `input_queue` and `input_steer` settings migrate to `prompt.queue` and `prompt.steer`. `redcode run`, ACP and SDK callers are unchanged: a prompt without a delivery still steers.

- Restore subagent supervision on the V2 engine. The subagent tool takes `scope`, `done_criteria` and `return_format` and hands them to the subagent after its prompt. With dual reasoning, System One reviews the brief before the subagent starts: a brief that needs revision fails the call with the issues and the questions to answer, and a second rejection for the same request lets it start with a warning. An unavailable System One never approves silently, and single reasoning checks the structure only. When the brief has structure, the result is checked against it (empty result, criteria never mentioned, no successful change, files changed outside the scope, failing verification commands), then by System One in dual reasoning, with one repair round in the same subagent. The verdict (verified, needs revision, inconclusive or unverified) is appended to the result the parent reads, kept on the task part and in the child session's metadata, and a result the stop-loss cut short is handed back as incomplete.

  Cap subagent fan-out in code with `experimental.subagent_limits.concurrent` (foreground subagents in flight per session, default 4), `experimental.subagent_limits.per_request` (new subagents per user message, default 12), `experimental.background_subagents_max` (default 4) and `experimental.subtask_concurrency` (foreground subagents running at once, default 4); a call over a cap fails with the reason and what to do instead.

  Subagent task rows in the TUI and task cards in the app show a verdict badge (✓ verified, ? inconclusive, ! needs revision, ~ unverified) and where the stop-loss left the subagent. Inside a subagent the TUI shows the brief it was launched under, collapsed to its goal until clicked, and its checkpoint history.

- Session worktrees can live in the temporary directory again. Pass `--tmp` to `redcode`, `redcode run` or `redcode serve`, set `REDCODE_WORKTREE_LOCATION=tmp` (or `repo`), or set `"worktree": { "location": "tmp" }` in the config, and the worktree prepared when Build starts goes to `<tmpdir>/redcode-worktrees/<repository>-<hash>/<name>`, created with `git worktree add` from the repository on a branch of the same `<name>`, and `.git/info/exclude` is left alone. The flag and the environment variable override the config; with the background service they apply to the Sessions started from that terminal only. `worktree.tmpdir` replaces the system temporary directory. The worktree and its branch are named after the Session title or its first prompt (`fix-login-redirect`, then `fix-login-redirect-2`) instead of `redcode-<hash>`, and a toast names the worktree the Session moves into, with `temporary worktree <path>` for a temporary one. `redcode worktrees list` marks temporary worktrees `tmp`, and so does `/worktrees`. `redcode worktrees clean` removes the merged or stale ones with the rest, prunes those whose directory is gone, and never removes a worktree with uncommitted changes. `--yolo` sessions get the same worktree: YOLO only skips permission prompts. A repository with no commits yet keeps the Session in its directory instead of failing the prompt, and `worktree.auto: false` or `REDCODE_AUTO_WORKTREE=0` still turn automatic worktrees off.

### Patch Changes

- Compact the S2/S1 model line in the TUI prompt footer: `Gemini 3.7 Flash·high ⁄ JEV 1.13` instead of `S2 Gemini 3.7 Flash · high ⁄ S1 JEV 1.13 RedRouter » Antigravity · RedRouter`. The variant sits right on the S2 model in the accent color, a discreet `⁄` separates the S1 evaluator (or a clickable "S1 setup" hint when it is not configured yet), and the route chain (`RedRouter»Antigravity · RedRouter`) moves to a dim, right-aligned hint shown only when the terminal has spare width. On narrow terminals the route hint disappears first, then the S1 name truncates; the S2 model name is never shortened for width.

  Show what a RedRouter key may do again: the TUI's `/connect` and `/setup` say "standard key" or "admin key", and so do the web app's provider settings. The retry status now names the model it waits for and, for a quota, when it resets: `Retrying in 42s · Gemini 3.7 Flash quota exhausted until 14:05 · attempt 2 · …`.

- Never send a forced tool choice to models that refuse one (Claude Opus 5.5 and later, Fable, Mythos, or a RedRouter model whose parameters say so): requests ask for the tool through `auto`, and structured output asks for the JSON object, validates it against the schema and repairs it once. Classify the `too_many_tokens`, `input_too_long`, `prompt_too_long`, `max_prompt_tokens_exceeded`, `max_context_length_exceeded` and `context_window_exceeded` codes, including ones a router forwards in its error body, as context overflow on 400, 413 and 422, so the session compacts and learns the provider's real limit. Keep output tokens when an OpenAI-compatible server counts reasoning apart from the completion, so cost, budgets and compaction see all of them. RedRouter and 9Router discovery now read `max_input_tokens`, OpenRouter's `top_provider` limits and the models catalog, and give a model nobody describes a 128K context held back by 10% instead of 8K.
- Stop the stop-loss from interrupting productive work. Different edits, task updates and commands that print nothing return the same acknowledgement whatever they did, so a run of them is no longer a repeated result; the same call with the same arguments, failures that repeat and read-only checks that keep answering the same still are. Spend counts only the new context a step read uncached, measured against the largest context earlier in the turn, so a provider that reports its cache differently between steps or a step without usage no longer looks like hundreds of thousands of new tokens, and token spend needs the steps to have cost at least $0.10 when they report a cost.

  System One's checkpoint answers are read one by one on how far the chosen answer leads the next, so an unsure state no longer discards a sure decision. System One continues a session it reads as progressing and ends a turn only on a sure stop or question backed by a stop-loss signal and a state that is not progress; otherwise it can only steer. An unsure System One falls back to the same rules as single reasoning, and those checkpoints are labelled `Stop-loss` instead of `Stop-loss (unverified)`. Task quality reviews accept a task that System One reads as more likely sound, instead of noting every question it answered above 0.1.

- Restore Ctrl+Shift+V as a paste key alongside Ctrl+V for text and images, and insert the clipboard once when a terminal both forwards the key and performs its own bracketed paste. Keep single-line pastes visible up to 250 characters before folding them. A bare Ctrl+C or Ctrl+D on an empty prompt now asks to be pressed again within two seconds before the TUI exits.

  `REDCODE_NO_BROWSER` stops every browser and system-opener launch and shows the link to open instead. Design review links honor `design.browser` and `REDCODE_DESIGN_BROWSER`. Hooks and commands whose process exits without reading its input no longer crash Redcode with EPIPE. A lock left by a process that is no longer running on this host is taken over at once instead of after the stale timeout, and Windows lock contention is retried instead of failing.

- Keep the active session directory, Git worktree, and branch visible in the main TUI, including while Build runs and after the session moves to its worktree.
- `"worktree": { "location": "tmp" }` now also places the worktrees created from `/worktrees` or `redcode worktrees create` under `<tmpdir>/redcode-worktrees/<repository>-<hash>/`, as it already did for the worktree prepared when Build starts; a server started with `--tmp` or `REDCODE_WORKTREE_LOCATION=tmp` does the same. A new session worktree takes the next free directory name from the worktree service, and its branch keeps that name unless a branch of that name already exists.

## 0.60.1

### Patch Changes

- Restore the session's project directory, Git worktree, and branch in the TUI sidebar. Prepare a dedicated Git worktree when Build starts, before the first prompt or continued model step, while preserving changes in the original checkout.

## 0.60.0

### Minor Changes

- Add an MCPs tab to the session drawer with server status, tool discovery, and runtime controls to add, connect, disconnect, and unload servers.

### Patch Changes

- Honor RedRouter and 9Router model parameters for context and output limits, modalities, tool support, and advertised reasoning levels. Keep native provider parameters on their existing provider adapters and avoid sending tools to models whose catalog forbids them.
- Add Alt+1 through Alt+0 to select open session tabs directly, and keep Ctrl+Tab and Ctrl+Shift+Tab for cycling tabs without Zellij shortcut conflicts.
- Restore the separate System Two transformations model in setup and summary compaction, allow a configurable compaction summary output limit, and simplify S1/S2 setup with a shortcut for saved roles and provider-first model selection. Reconnect 9Router with endpoint and model discovery, and show Redcode branding on OAuth callback pages.

  Restore readable S1/S2 model names and route labels in the prompt, model picker, setup, and intelligence status. Preserve router catalog owners, aliases, and exact model IDs while enriching missing names from the bundled models.dev catalog.

## 0.59.5

### Patch Changes

- Preserve conversation history when a V2 compaction checkpoint is incomplete or fails to reduce context. Accept a complete checkpoint when the provider stops at its output limit. Carry bounded user and file anchors across summaries and pause automatic compaction after repeated ineffective checkpoints, with the pause stored in session metadata.
- Restore Redcode project hooks on the V2 runtime: configuration, trust fingerprints, explicit Claude hook import and the /hooks dialog. Reconnect prompt admission, tool execution, permissions, compaction, message and session lifecycle, and subagent hooks while preserving trust invalidation and bounded command output.
- Use the saved RedRouter endpoint for both System One and System Two. Complete System One model setup in the CLI and show the effective S1/S2 selections and their origins in the TUI.
- Restore the Redcode experience on the V2 engine: open real blank sessions at startup and through /new and /clear, restore the Redcode default theme and stable built-in agent colors, and keep Context, Workers and Subagents visible in the session workspace.

  Restore the persisted task sidebar through the V2 session API and preserve the existing Goal slash commands.

  Restore session modified files and language-server status in the sidebar, and reconnect /monitors to authenticated V2 list, inspect and cancellation APIs with session isolation and bounded evidence.

  Keep the modified-files sidebar cumulative across the full session instead of displaying only the latest interaction.

- Restore Redcode's sidebar widths from v0.57.0 and keyboard resizing on the V2 TUI. Keep Context in the right sidebar and move Workers and Subagents into the bottom activity drawer, sharing worker status with the full management page.

  Preserve the empty Context summary and separate project/worktree/branch lines, with text fitted to the sidebar width. Keep legacy sidebar keybinding names; leader+w opens the activity drawer and leader+Shift+w closes a V2 session tab.

  Restore the Todo title, bracketed task markers and status colors, the original section order, and collapse controls only for lists with more than two entries.

  Restore subagent model details and open/steer/kill controls using V2 prompt admission and interruption, including confirmation before stopping a child.

  Restore /context, /subagents, /thinking and /timestamps. Keep /thinking as the display toggle; model effort remains available through /variants and /effort.

  Preserve the historical red scrollbar and informational colors in both light and dark Redcode themes.

  Restore `/pending` over the V2 durable inbox, including queued and steering prompts, timestamps, attachment counts, send-now, discard, discard-all and an explicit empty state. Keep the pending management panel available in direct mode even when the queue is empty.

  Restore `/budget` and Goal cost/token budgets on the V2 runtime. Enforce session, parent-session and Goal limits before each model step, count descendant usage, and show configured limits in the Context sidebar.

  Restore the RedRouter connection endpoint prompt and persist the selected API URL with its credential while continuing to read pre-migration connection metadata.

  Show RedRouter as the first connection option in the Popular group.

  Restore the Redcode session epilogue and clearly show whether Redskilled is on or off in the Workers drawer.

  Remove remaining upstream product branding from Redcode's visible TUI and CLI messages, links, window titles and crash reporting.

- Consolidate validation and releases into one independent Redcode workflow. Keep Linux and Windows product contracts and service startup checks, with Changesets SemVer versioning, npm publication and GitHub releases from main.
- Show a compact Redskilled status beside Server in the TUI's bottom bar. Keep the Workers drawer concise and make connection details available on demand.

## 0.59.4

### Patch Changes

- Wait for plugin activation before listing agents from a newly started server, so `agent list` and `debug agents` include Redcode's built-in and configured agents on their first request.

## 0.59.3

### Patch Changes

- Restore Redcode's S1/S2 setup and evaluation history, Design conversation commands,
  and voice dictation into the composer after the OpenCode V2 migration. Preserve
  Redcode branding and the `/mcp` shortcut. Remove inherited upstream automations
  from the active CI/CD workflow set.
