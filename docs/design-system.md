# Design system integration

Redcode vendors `reddb-io/design-system` at the immutable release selected in
`design-system.manifest.json`. Desktop and web share the Solid UI adapters in
`packages/ui` and the application shell in `packages/app`. The embedded designer
receives the same Application theme, light and dark schemes, all four densities,
fonts and favicon through its generated `brand.gen.ts`. A review inherits its
host's density when one is set; otherwise it uses tiny on narrow viewports and
compact on wider ones. Editable text and toolbar controls retain the DS touch
floor on devices with a coarse pointer.

The web and GPUI kits pin `v2026.12.44`. The web shell uses the official compiled
React distribution and GPUI uses the source kit. Rune Home uses native Rune
controls with spacing, typography and series colors generated from the same GPUI
tokens. [The generator](../apps/desktop-rune/home.ts) checks that the web receipt
has the same revision. GPUI uses the kit's compact rail dimensions and caption
sizes. Home places project and worktree selectors together in the wrapping
activity filters, keeping the connection summary clear of those controls.
Settings and the migrated web shell surfaces consume native
React controls through canonical Base, App and Data imports. Shared service adapters
retain the existing router, persistence, server subscriptions and extension owners.
See [React GUI migration](react-gui-migration.md) for the current boundary and
validation evidence.

### Session and workbench toolbars

The React and GPUI clients use Base `ExpandableToolbar` for secondary commands.
Changes, Terminal and the workbench toggle stay visible. The workbench keeps
the panel launcher, app shortcuts and restore controls outside the layout group.
Hover or focus previews commands. Activate the ellipsis to pin the group and
press Escape to dismiss it.

On the web and in Electron, each toolbar measures its own column, adjacent
controls and the current density's touch target. If the expanded row would
crowd the remaining controls, the same commands open in a Base `DropdownMenu`.
Below 768 px the session keeps its mobile tabs and searchable More drawer.
Extensions can supply a `Panel.headerAction` for a simple panel toggle. Custom
header views such as usage and session details keep their own slots.

The Agents Layer validates fixed choices in agent clarifications through A2UI.
The existing dock submits the validated values through the session form API.

The Sync wrapper retains renderer-free `contracts/*`, logo and platform-asset
exports for the remaining Solid consumers. These are compatibility seams, not a
second component delivery. The delivered package contains no Svelte renderer.

## Synchronizing

Run the pinned producer from the Redcode root:

```sh
bun scripts/sync-design-system.ts
```

The wrapper archives the manifest's exact tag without changing the neighboring
Design System checkout, runs that release's own producer, copies its platform icons and
regenerates the embedded designer's theme. The delivery receipt records the
upstream commit and file hashes. Its consumer section preserves the upstream
package-manifest hash before adding compatibility exports; the delivered hashes
include that adaptation and the platform icons.

On Windows the wrapper and the upstream compiler use directory junctions for
build dependencies. The compiler runs under Node with its pinned TypeScript loader.

The sync wrapper requires matching Electron and GPUI release tags. The current
release builds both deliveries with the unmodified producer.

Run `bun run check` and the affected application regression tests after updating.
Do not edit vendored components or generated theme files by hand.

The v2026.11.12 Base kit adds `VoiceInput` and `AudioMeter`. `VoiceInput` is a
controlled microphone button with a six-segment level indicator while recording;
the host owns microphone permission, capture, recording state and errors. The composer
bridges it to the existing Solid voice owner and shows a stop glyph while recording,
separate cancellation and the current draft protection.
`AudioMeter` accepts a measured 0–1 level, or caller-supplied signed time-domain
samples for a waveform, with a compact option and accessible meter semantics.
Voice settings use it with the existing measured level;
a waveform requires collecting real samples rather than inferring them from that
scalar. The TUI browser recorder is self-contained HTML and cannot directly import
this React delivery, so it needs a separately supported adapter. Neither component
implements recording, playback, provider selection or transcription.

The v2026.11.6 Data kit adds candidates for future desktop work. `StatsExplorer`
accepts caller-supplied numeric observations and units, making it a candidate for
the existing host metrics panel. `ActivityTimeline` can visualize recorded task
or automation activity, and `GraphExplorer` could complement agent lineage when
the host supplies navigable nodes and relationships. `QueueExplorer` is a candidate
for inspecting queued work with caller-owned actions, provided the Redcode queue
can be mapped faithfully to its message and event contract. `ProjectionChart` explicitly
distinguishes recorded and forecast data; use it only if Redcode has a defensible
projection and labels its uncertainty. Validate density, narrow layouts, keyboard
navigation, streaming costs and actual data availability before adopting these
components. The existing compact `CompositeChart`, `Sparkline`, `KpiCard` and
`RadialProgress` remain available; a new component is not an automatic replacement.
For numeric parameters, the Base kit's `Slider` supplies a visible value, units
through `formatValue`, keyboard control and field validation. Pair it with exact
numeric input where fine adjustment matters, and use actual product bounds rather
than inventing limits merely to fit a slider.

Delivery now offers an opt-in compact `Graph` of the actual session family while
the adjacent tree retains keyboard selection. The automation panel uses
`ActivityTimeline` to mark recorded admission times; its existing list owns
accessible details. The usage dashboard offers an optional `ProjectionChart`:
it extrapolates the selected period's recorded daily average for seven days and
explicitly describes missing costs, changing estimates, and the partial current
day. Worker batch rows show the coordinator's recorded queue reason. The current
`GraphExplorer` and `QueueExplorer` add database-specific controls and English-only
copy that do not yet match these workflows; do not fabricate database metadata or
hide functional controls to force those explorers into the product.

Delivery's optional task flow uses the Data kit's native `WorkflowDiagram` in a separate lazy
chunk. It draws recorded prerequisites and exposes task criteria and assigned conversations
through the existing overview snapshot, without additional queries or inferred progress.

The App kit owns the rail width, tile size, insets and both gaps. Redcode leaves
`itemGap` and `labelGap` unset. Older `navigationGap` preferences are ignored.

The delivery retains the complete font policy. Upstream's optional `ui` profile offers
smaller 400–700 resources with original-face fallback; adopting it also requires the
embedded designer's font inliner to handle the profile's `web-fonts/` paths.

## Adapter contracts

- Primary actions explicitly request the primary button variant. The upstream
  default is secondary; the shared Solid button already defaults to neutral.
- Card bodies own spacing between ordinary blocks. Bodies with an explicit flex
  or grid gap disable the default block spacing with `space-y-0`, so the two
  layout mechanisms do not accumulate.
- Selection lists use collision handling and the available viewport height from
  Kobalte. Long options wrap and remain scrollable on short screens.
- Switch tracks and thumbs use Density tokens independently of their interactive
  target, including the minimum touch target on mobile.
- The desktop rail follows Density. Dense (`tiny`) shows icons with accessible
  names. Wider densities show captions too. Counts above 99 display as `99+`
  and the accessible description retains the exact count. The Electron rail
  uses the kit recipe to keep shortcut hints and the server address in tooltips.
  GPUI keeps one `SidebarRail` instance for keyboard focus and scroll position.
- The floating edge button toggles the sessions panel and leaves the rail in
  place. Electron uses `SidebarPanel` for its controls and scrolling body. Its
  dock slots let the shell synchronize the button, shortcut and saved state.
  GPUI uses `SidebarPanel`, the workspace splitter and a native button anchored
  to the same edge. The kit currently exposes the dock slots only on the web.
  When updating the kit, check both clients against `app/src/core/sidebar-panel`
  for the minimum, initial and maximum widths (208, 272 and 400 px).
- Mobile uses `BottomNavigation` with Home, Browse, Agents, Search and More.
  Browse opens the current contextual sidemenu; More retains new-session,
  settings, server and help actions. The dock participates in shell layout, so
  the composer and settings keep their space above it. Safe-area padding belongs
  to the dock or, when selected, the bottom titlebar, and is not added twice.
  Dismissing the contextual sidebar returns focus to Browse. Programmatic dialogs
  restore their connected opener unless an explicit focus callback takes over.
  The mobile Agents header also exposes its current section through the shared
  searchable selector. Changing sections keeps the selected host in the URL;
  dismissing a search preserves both. New session remains a labelled touch
  action, and the workspace uses density-aware insets instead of fixed padding.
- The Design session panel uses the App kit's `SidebarPanel` toolbar, action and
  body contracts in both desktop and web. Its existing approval, refresh and
  external-browser actions retain their behavior.
- `SearchSelect` adapts the DS appearance and accent-insensitive filter to
  Kobalte's Solid combobox. Agents uses it for host scopes, connected machines,
  remote project paths, coding agents, native sessions and task worker placement. Search is local;
  only explicit selection changes the host, checkout or selected run. Active search text and focus survive metadata refreshes. Names,
  descriptions and supplied aliases participate in filtering.
- Remote worker setup and dispatch use density-aware forms with persistent action
  footers, essential connection fields first and optional settings in a disclosure.
  Draft task cards show their saved routing, tags and resource requirements across
  the full available width. Metadata refreshes preserve worker row identity and an
  explicit selection; an unavailable registered target blocks dispatch without
  changing the saved task to automatic placement.
- Machines adapts Base `Steps` and App `SidebarPanel` into a guided connection
  flow: select or add a server, explicitly check access, check an existing project
  directory, then open a session or register its checkout as a worker. Returning
  to earlier steps retains the draft. Choosing another machine invalidates its
  checks, and editing the directory invalidates project verification. Failed
  checks retain the current step and expose a retryable explanation. The bounded
  panel scrolls its content independently from navigation actions on mobile and
  desktop. Checks do not execute project commands, start an agent or dispatch
  work; registration still requires a coordinator-reachable address and credential.
- Host resources composes App `MultiColumnLayout`, `ListRow`, `SidebarPanel` and
  Base `StatusIndicator` into a searchable fleet and a single selected inspector.
  On mobile, details replace the list; Back restores its search and focused row.
  Resource polling belongs only to the open inspector, rather than every worker
  in the fleet. Closing it on mobile stops those reads. A removed selection stays
  visibly unavailable instead of switching to the coordinator, and failed reads
  hide previous measurements rather than presenting them as live.
- Worker patch review and worktree review use the same `SidebarPanel` contract:
  the diff scrolls independently while Back and contextual actions remain visible.
  On phones, review takes the place of setup and task inventory; returning restores
  focus to the original action and preserves unsent setup or dispatch drafts.
  Worker patches identify their task and worker and remain downloads. Worktree
  review shows the integration target and source/target revisions; integration
  retains its revision checks and archiving still requires confirmation.
- Worker task inspection adapts App `SidebarPanel`, Base `StatusIndicator` and
  the searchable-select filter contract. Search and state filters run locally
  over the current coordinator report. The selected task shows its saved
  assignment, checkout, requested model and admission budgets, session identifiers
  and queue/recovery reasons. Inline and inspector controls share one action
  implementation and instruction draft. Mobile details replace the inventory;
  returning restores focus and filters. Refresh failures disable those controls,
  and a removed task remains unavailable instead of selecting another. The report
  has no transition timestamps or duration, so this surface does not synthesize
  a historical timeline. A task without a report is labelled unreported, not queued.
- Worker execution uses shared Tabs to separate Tasks, Workers and New batch.
  Base `Progress` and `Badge` compose with App `NodeBadge`, `ListRow` and
  `MultiColumnLayout`. A single task inventory uses human-readable prompts and
  switches between worker lanes and a list, rather than repeating the same tasks
  in a map and action list. Selection uses the neutral DS role; task outcomes
  retain feedback tones. The existing inspector owns actions and drafts, with
  execution IDs and report metadata behind disclosures. Mobile uses the list and
  full-width inspector. Progress counts successful executions across the whole
  batch, remains explicit when filtered, and honors reduced motion. Execution
  completion is distinct from validation. The view adds no report, resource or
  transcript reads.
- Native harness details use `SidebarPanel` with a persistent header and an
  independently scrolling body. Closing details does not stop the harness.
  Shared Tabs separate native sessions from agent setup, retaining drafts in each.
  `MultiColumnLayout` places session details beside the workspace when its container
  has room. Agent navigation groups execution, workspaces and infrastructure.
  Mobile prioritizes that inspector over setup, provides a shortcut to pending
  requests and collapses output/execution controls. Its maximum height follows
  the measured Agents content region. Reopening the same run retains drafts;
  selecting another clears them. Hidden inspectors pause their detail polling.
  Inbox requests retain their button identity across metadata refreshes. On
  mobile, the selected review is placed first, and explicit back navigation
  restores focus without submitting or advancing to another request.
- Host resource details compose thin Base `RadialProgress` rings with accessible
  meter semantics for sampled CPU usage and available RAM as a proportion of the
  visible limit. `Statistic` keeps the numeric readings and change feedback. The
  cards and charts adapt to the inspector's width. Unknown readings show no ring;
  failed refreshes or samples older than fifteen seconds hide the current readings,
  even when the host returns an identical old payload successfully. The view does
  not infer capacity thresholds or add resource requests. Technical measurement
  notes remain available in a disclosure.
- Usage composes native `KpiCard` and `Sparkline` readings with a token `BreakdownBar`
  and a thin coverage radial. Its denominator is the accounting-record count; its
  numerator includes reported and estimated records, separately from unknown and
  legacy records. Missing or empty coverage has no radial. A known denominator with
  no reported/estimated records reads zero percent. Coverage does not measure agent
  success, price accuracy or invoice completeness. Existing project/period filters,
  linked daily-chart cursors and exact daily rows retain their owners.
  Resource history uses compact three-row plots. Usage combines its KPI summary,
  charts and accounting details in one analytics surface. Its wider activity
  column uses a 128-pixel plot and its complementary cost column uses 96 pixels.
  Base `ToggleGroup` exposes the two period choices directly. Summary counts use
  locale-aware compact notation, while accounting details retain exact numbers.
  Intermediate widths omit KPI sparklines to keep the three readings together;
  narrow layouts stack the readings and restore their small trends.
  Date endpoints and interactive legends include exact values for the inspected
  day, or the latest recorded day when the cursor is clear. Inline usage plots
  omit grid and axis furniture; maximizing restores
  the full axes and native chart legends. One-pixel lines, unfilled sparklines,
  narrow columns and small thin radials keep the readings light; text retains its
  readable Theme roles. Coverage and token detail sit below the main plots, with
  numeric table columns aligned for comparison and accounting notes in a disclosure.
  Usage has two composed plots: Activity pairs step columns with a lightly filled token area on
  independently labelled axes; Cost composition stacks each model and unattributed
  costs in USD beneath the recorded total-cost line. Hiding a model changes only
  its visibility, preserving the total's recorded values. Both plots share the same
  date cursor and selected period. Daily table rows show the newest date first in
  a bounded scroll area with a persistent header.
- The serialized designer uses the panel's spatial roles in its shadow-root
  CSS. Feedback, Assets, Details and Params keep persistent tabs, keyboard
  navigation and scrollable bodies; changing sections preserves unsent notes.
  At narrow widths, the canvas fills the workspace and the Inspector button
  opens those same sections in a modal sheet. History and device controls are
  under More → Preview settings; approval remains available in More. The sheet
  restores focus when closed, and resizing to desktop restores the side panel.
- Fixed Design frames (mobile, slides and creatives) adapt the `PanZoomViewport`
  interaction to the existing native iframe host. Zoom anchors at the viewport
  center; Fit restores framing and Actual size uses 100%. Pan enables a separate
  gesture surface, leaving prototype scrolling and controls available when off.
  Focused canvas shortcuts are `+`/`-`, `0` for Fit and `1` for Actual size;
  arrow keys pan only while Pan is enabled. Annotation cards use the measured
  frame transform, and zoom/pan do not remount the preview iframe.
- Implementation evidence shows completed checks for the current revision and
  applicable variant, severity counts and measured reuse. A missing measurement
  is not displayed as zero. Assessment cards retain the backend's judgments,
  evidence and limitations, and explicitly identify unavailable results. They
  add no inferred score, confidence or approval.

## Available upstream patterns

For the current desktop, the next useful compositions are:

- **Monitors:** `KpiCard` summaries of recorded running, failed and unconfirmed tasks,
  plus `EventLog` where actual lifecycle history is available. Task snapshots alone
  must not be presented as a historical event stream.
- **Automations:** `Gantt` for saved next-run times and recorded dispatch timestamps,
  with explicit missed/admitted states. Admission is separate from agent completion;
  no execution duration is available from an admission receipt alone.
- **Host resources and usage:** compose existing sampled `MetricChart` series with
  `MetricStrip` and optional sparklines. Missing samples stay unavailable, not zero.
- **Task and agent progress:** `RadialProgress` supports thin rings through `thickness`;
  use counts with a known denominator, and keep unknown work indeterminate. Existing
  `WorkflowDiagram` activity markers can reflect observed execution, respecting visibility
  and reduced motion.

These components are already delivered in the selected Base, App and Data kits;
vendoring makes them available without automatically changing feature behavior. The
upstream full-page recovery references are examples, rather than new application routes
in this consumer.

The vendored App and Base kits also provide labelled rails, responsive navigation
docks, contextual sidebar panels, searchable selects and inline editing. New React
surfaces consume their canonical leaf imports; remaining Solid surfaces retain their
interaction adapters. Each adoption needs a product-specific use case; vendoring
the components does not enable them automatically.

The Data kit is included for the Hosts and native Usage surfaces. Both consume native React
`CompositeChart` components through leaf imports, keeping drawing engines lazy. Hosts uses
`createChartStream` with at most 600 observations and ten minutes of retention. Only the selected,
visible inspector polls, at the existing five-second cadence. Pause freezes the published view
while bounded reception continues; history is discarded when the view closes. Missing and stale
observations remain gaps. The stream does not supply transport or persistent telemetry.

Tasks uses `StatusBreakdown`, `EntityInspector`, `EntityJourney` and `WorkspaceTabs`. Journey
states come from the current reconciliation report and application receipt; they do not infer
elapsed durations or treat execution completion as acceptance. Inactive task panels stay mounted.
The Designer iframe remains under its existing owner. Native-slot configuration uses `ChangeReview`
for one explicit setting; Git candidates continue using the existing whole-candidate review and apply
contract. `ShortcutHelp` reads the registered commands and their effective keybindings. Render
failures are contained by `ErrorBoundary`; request failures retain their separate handling.

Usage charts request daily native statistics for seven or thirty days, optionally filtered by
project. Model-message usage, title generation, compaction and auxiliary evaluator charges are counted once. Costs
retain provenance, and charges without a reliable model attribution remain a separate series.
These totals are recorded subtotals, not provider invoices or external CLI usage.
`SecretValue` is available in the delivery; no new secret-read or reveal permission is introduced.

The analytical-chart delivery adds React `BarChart`, `PieChart`, `DonutChart` and
Base `RadialContent`, with configurable circular centers and ring thickness.
Categorical charts can select scheme-aware ten- or forty-color palettes automatically;
explicit item colors and Series Roles still take precedence. Share an identity palette
across filtered views when the same model or agent must retain its color.

The session **Delivery** extension uses `SidebarPanel`, `TreeView`, `TaskList`, `Badge`,
`RadialProgress` and `RadialContent` for the shared objective, native session family,
recorded task completion and objective checks. It opens the existing change review and
leaves execution and acceptance under their current owners. The sidemenu offers saved
attention/project grouping through the existing navigation recipes and controls.
Delivery's `Tabs`, `Input` and `Select` controls separate the overview, linked resources and
checkout skills. Native harness identities stay distinct from the session tree; their output
loads only after selection. Skill source remains inert preview text until explicitly loaded.

**Settings → Appearance → Desktop density** stores the wide-screen density preference:
Dense uses the official `tiny` spatial tokens, Compact uses `compact`, and Comfortable uses
`comfortable`. Dense is the default. Typography keeps its existing size and line height; mobile
continues using its own `tiny` layout and the design system's coarse-pointer target floor.
Session navigation rows and Delivery section gaps derive their spacing from these tokens.

Further session components should use recorded data:

| Component                | Candidate use                                        | Data boundary                                                                                     |
| ------------------------ | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `WorkflowDiagram`        | Inspect task dependencies beside the conversation    | Use recorded task relationships; keep native and external execution identities explicit.          |
| `TraceWaterfall`         | Inspect execution timing and parallel work           | Requires recorded start/end times; current states alone cannot establish durations.               |
| `BarChart`, `DonutChart` | Compare recorded model usage and cost contributions  | Preserve reported/estimated/unknown provenance and keep unavailable values out of numeric totals. |
| `Scatter`, `Quadrant`    | Explore measured quality, latency and cost tradeoffs | Use comparable evaluation samples; model names alone do not establish quality.                    |

These further charts remain available imports. The sidebar and inspector can adopt them
incrementally without replacing the conversation or introducing new telemetry.

## Opportunities by surface

The opportunity inventory began with [v2026.10.20](https://github.com/reddb-io/design-system/releases/tag/v2026.10.20); the concrete integrations above describe the current pinned delivery.
The manifest and receipt identify the delivered version; a later showcase commit
does not move that pin. The tables distinguish integrated adapters from the
opportunities that still require product work.

### Desktop

The [native Computer Use integration](evaluations/native-computer-use-2026-12-15.md#design-system-coverage-and-requests) maps the GPUI, Rune and browser controls to the vendored kit and tracks gaps in access prompts, action history, compact charts and the Rune adapter.

Desktop renders the shared application through
[`DesktopApp`](../packages/desktop/src/renderer/desktop-app.tsx). Most UI adoption
therefore benefits the browser too; native window controls and Electron browser
ownership remain desktop concerns.

| DS capability                                 | Concrete opportunity                                                                                                    | Integration boundary                                                                                                                                                                                                                                                                                                                |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SidebarRail` and navigation markers | Identify destinations and surface background work and approvals. | The [Electron rail](../packages/app/src/shell/navigation/rail.react.tsx) and [GPUI workspace](../apps/desktop-gpui/src/view.rs) follow Density. Running counts remain on Agents and per-session approvals remain in the sidemenu. |
| `SidebarPanel`                                | Give Design and browser inspectors a consistent toolbar, independent scrolling body and contextual actions.             | The Design session panel already adopts these slots. The review itself remains in the browser pane beside its chat; its embedded mode continues to omit duplicate conversation content.                                                                                                                                             |
| `SearchSelect`                                | Search hosts, harnesses and remote project directories by name, path or alias instead of scanning a long native select. | Integrated in [`Agents`](../packages/app/src/shell/navigation/agents-machines.tsx) through a shared Solid adapter. Model/provider selection retains its existing state owner.                                                                                                                                                       |
| `TerminalSession`                             | Standardize terminal appearance, resize, loading failure, retry and read-only views.                                    | Keep the current terminal engine and PTY transport. The DS supplies presentation and adapter lifecycle; a Solid adapter must retain abort/dispose behavior and avoid importing the engine before the terminal opens.                                                                                                                |

### Web and installed PWA

Web uses the same shell with different constraints: browser permissions, narrow
screens, safe areas and no Electron browser service.

| DS capability                                          | Concrete opportunity                                                                                                                        | Integration boundary                                                                                                                                                                                                                                                                                                                   |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Responsive `SidebarLayout` with labelled dock          | Offer four stable primary destinations plus More on phones, giving clearer discovery than an icon rail while preserving conversation width. | Integrated with the shared navigation controller. The dock's normal layout height reserves its space, Browse opens the current scope, and More preserves the other actions. Resized mobile viewport and touch navigation are covered; physical-device keyboard and installed-PWA safe-area behavior still require device verification. |
| `SidebarPanel` and Drawer                              | Turn host/workspace details into a drawer on narrow screens and a contextual panel on wide screens.                                         | Native harness details use a bounded inspector. Host resources now has a searchable list and selected inspector that replaces the list on mobile and restores focus on return. Workspace drawers remain future work.                                                                                                                   |
| Data `Table`, `KpiCard`, `BreakdownBar`, `MetricChart` | Make worker fleets comparable with filtering, sorting and CPU/RAM/capacity summaries.                                                       | [`agents-hosts.tsx`](../packages/app/src/shell/navigation/agents-hosts.tsx) retains timestamped samples locally while its inspector is visible, with linked native charts. An unavailable or stale sample remains visibly different from zero.                                                                                         |
| `TraceWaterfall`, `Diagram`, `SequenceDiagram`         | Explain coordinator → worker dispatch, queue time, execution and retries.                                                                   | Supply actual task/session events, timings and stable identities. DS selection opens the existing task details; it does not acquire execution ownership or infer a successful retry.                                                                                                                                                   |

### Designer: web pages, mobile, slides and creatives

The designer has two compositions: the session panel in
[`gui-extensions/design`](../packages/gui-extensions/src/design/panel.tsx), and
the serialized review in [`core/design/ui`](../packages/core/src/design/ui/review.ts).
The latter runs both embedded and standalone. Updating the global app stylesheet
alone cannot update that shadow-root interface.

| DS capability                                        | Concrete opportunity                                                                                                                                            | Integration boundary                                                                                                                                                                                                                                                                                                    |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Density and editable type roles                      | Keep the standalone review and embedded review consistent, with compact reading and usable touch controls.                                                      | All four density styles are now generated into the designer. The toolbar uses DS control/target roles, fields use editable text roles, and density changes follow the host or viewport.                                                                                                                                 |
| `SidebarPanel`, tabs and `ScrollArea` plain          | Organize Screens/Slides, Variants, Parameters and Feedback into contextual sections with one independent scrolling body and persistent approval/export actions. | The current inspector adopts spatial roles, persistent scrollable tabs and keyboard-scrollable panels. Screens and variants retain their existing canvas navigation; consolidating those sections is future work.                                                                                                       |
| `SearchSelect` and `InlineEdit`                      | Find a screen, slide, revision or variant quickly; rename a supported item in place.                                                                            | Search can use the existing identifiers. Renaming needs a real persistence operation with validation and revision conflict handling; a visual edit alone must not imply it was saved.                                                                                                                                   |
| `PanZoomViewport`                                    | Add keyboard zoom, fit and touch navigation around a page, slide or creative canvas.                                                                            | Native iframe adaptation is integrated for mobile, slides and creatives, using DS spatial roles and anchored zoom behavior without importing the optional Data kit. Web pages retain their responsive width selector; free canvas navigation for responsive pages remains future work. The whiteboard keeps its engine. |
| `Meter`, `KpiCard`, `BreakdownBar`, optional `Radar` | Show structure, accessibility, implementation checks and creative-analysis results with evidence and confidence.                                                | Check summaries and a native neutral reuse meter now use existing audit results. Assessment judgments expose recorded evidence and limitations. The current schema provides no numeric confidence or quality score, so neither is synthesized. Charts and richer Data-kit compositions remain future work.              |
| `VirtualList` and thumbnail compositions             | Keep large screen/slide/creative libraries responsive without mounting every inspector card.                                                                    | Use the fixed-height list contract only where rows have stable heights. Preserve selected items and keyboard focus; retain the existing session timeline's virtualization.                                                                                                                                              |
| SVG diagrams and static visualizations               | Put structured analysis and architecture figures into reviews and exported reports.                                                                             | Static DS output is HTML with inline SVG and surrounding styles, not a self-contained SVG download. [`export.ts`](../packages/core/src/design/export.ts) must still resolve fonts/assets and validate PDF or raster output.                                                                                             |

## Adoption sequence

1. Keep the current compiled pin, integrity receipt and shared adapters reproducible.
   The Design panel and density integration are part of this step.
2. Adopt searchable host/project/harness selection and contextual inspector
   panels across desktop and web. These use existing data and need no new worker
   telemetry service. The selectors, native harness inspector, guided machine setup and selected host
   inspector are integrated; responsive workspace drawers remain pending.
3. Design the labelled rail and responsive mobile dock together, including measured
   widths/heights, keyboard focus, badges and composer clearance. The labelled
   rail and mobile dock are integrated; physical-device PWA verification remains.
4. Reorganize the designer inspector, then add canvas navigation and structured
   feedback presentation. Preserve review state and annotation geometry at each
   cutover. Density spacing, persistent tabs and keyboard panel scrolling are
   integrated. On narrow screens, the live preview fills the workspace and the
   same inspector opens as a modal sheet. History and device controls move into
   its Details panel, while canvas actions stay in one row. Preview iframes keep
   their DOM parent and state when the inspector opens or the layout changes.
   Fixed-frame zoom/pan, annotation anchoring and structured check/
   assessment evidence are also integrated; responsive-page canvas navigation
   and richer Data-kit visuals remain pending.
5. Route the Data kit for a concrete fleet or analysis surface. Add history/event
   inputs before charts that depend on them, and load optional chart/terminal
   engines only when the relevant panel opens.
