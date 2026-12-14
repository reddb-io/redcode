# Zed architecture and a two-client plan for Redcode

**Decision record · 13 December 2026 · Research and isolated experiments**

Start with the moment an agent finishes a change. A user should be able to select a hunk, inspect the complete source at its original location, make a small correction, and return to the same run. Preserve the option to hand the file to an external IDE at every step. The first deliverable is a precise, read-only round trip. A guarded save and language support follow separately.

Use the current GPUI Kit editor in Rust and evaluate a lazy CodeMirror 6 view in Electron. Share document identity, revision rules, source locations, commands and acceptance tests. Keep input, focus, layout and rendering local. The [paired experiment](../../experiments/editor-parity/README.md) passed 16 checks on each stack. It tests feasibility on in-memory fixtures. Neither installed app gained an editor from this study.

## Evidence and reuse boundary

| Source | What was inspected | Implication |
| --- | --- | --- |
| [Zed stable build](https://github.com/zed-industries/zed/releases/tag/v1.32.0) at [5304912](https://github.com/zed-industries/zed/blob/53049128656d3c46bf910399794d78b2ae83c10e/Cargo.toml) | Workspace-local GPUI and SumTree dependencies | A checkout of this tag has a different dependency layout from the development branch. |
| [Zed development snapshot](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/Cargo.toml#L505) | Editor, workspaces, project services, text, language, diffs and ACP at `e67381a803f66c832951f40a3b1759c3d5e7e59e` | All source links below use the pinned revision. Development behavior may differ from the stable app. |
| [GPUI split](https://zed.dev/blog/gpui-own-repository) and [pinned GPUI](https://github.com/zed-industries/gpui/tree/66c3bc717f3930b216031296cecaadd5b5f78767) | Development Zed points to a separate repository for GPUI and `gpui_sum_tree` | Evaluate toolkit upgrades separately from editor features. |
| Redcode `50a4557d637bd0731d8d75b2cefe57863d19851c` | [Desktop dependencies](../../apps/desktop-gpui/Cargo.toml#L17), [design system](../../vendor/design-system-gpui/rust/reddb-io-design-system-gpui/Cargo.toml#L83), [Windows patches](../../Cargo.toml#L32) and both client implementations | The current build uses GPUI Kit 0.11.0 with `gpui-fast` and patched platform crates. Keep that build as the baseline. |

The [Zed license overview](https://zed.dev/software-overview) distinguishes reusable components from the application. The pinned [GPUI](https://github.com/zed-industries/gpui/blob/66c3bc717f3930b216031296cecaadd5b5f78767/crates/gpui/Cargo.toml) and [SumTree](https://github.com/zed-industries/gpui/blob/66c3bc717f3930b216031296cecaadd5b5f78767/crates/sum_tree/Cargo.toml) manifests specify Apache-2.0. Zed's [rope](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/rope/Cargo.toml), [text](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/text/Cargo.toml), [language](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/Cargo.toml), [multi_buffer](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/Cargo.toml), [editor](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/Cargo.toml), [project](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/Cargo.toml), [workspace](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/Cargo.toml), [buffer_diff](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/buffer_diff/Cargo.toml), [terminal](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/terminal/Cargo.toml) and [acp_thread](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/Cargo.toml) specify GPL-3.0-or-later. To preserve the existing [Redcode distribution model](../../LICENSE), use the application architecture as a reference and implement the behavior independently. Review license and notice obligations before incorporating any dependency. This study imports no Zed implementation.

There is also a technical cost to extracting Zed's editor. The pinned manifests contain 70 direct entries in `editor`, 78 in `project`, 46 in `workspace` and 24 in `multi_buffer`, counting only their ordinary `[dependencies]` sections. Those counts overlap and do not estimate binary size. The editor expects the rest of Zed's entity and project model. Rust types from different GPUI crate identities are distinct, even when named `Entity`, `Window` and `Context`. Keep the design system's re-export throughout the native UI. Reconsider upstream GPUI after a separate Windows build, input, rendering and resource comparison.

## Follow a file through Zed

```mermaid
flowchart TD
  W[Workspace] --> P[Pane group and panes]
  P --> I[Item / Editor view]
  W --> J[Project]
  J --> T[Worktree store and filesystem]
  J --> S[Buffer store]
  S --> B[Language buffer]
  B --> R[Text snapshot and rope]
  J --> L[LSP store]
  L <--> B
  I --> D[Display map]
  D --> M[MultiBuffer]
  M --> B
  A[Agent thread and diff] --> M
  A --> H[Base and proposed text]
```

Arrows show responsibility or reference. One editor can display many source buffers. One source buffer can be shown by many editors. Both relationships matter for agent review.

### 1. Opening and splitting

[Workspace.open_abs_path](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/workspace.rs#L5263) and [open_path](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/workspace.rs#L5313) resolve paths in a project. [PaneGroup](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/pane_group.rs#L30) organizes splits. A [pane](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/pane.rs#L1054) handles opening, activating and closing items, including a [preview slot](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/pane.rs#L411). The [Item contract](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/item.rs#L170) covers focus, rendering, events, splitting, dirty state and saving. [SerializableItem](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/workspace/src/item.rs#L411) is a separate restoration contract.

The [editor implementation](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/items.rs#L636) implements those operations. During a [split](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/items.rs#L881), the [cloned editor](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/editor.rs#L1880) keeps the same underlying buffer and project and initializes separate display state. A file tab can be closed while a second view remains alive. Only the last view of a dirty document needs the final discard decision.

**Transfer.** Model a pane as a list of view IDs. Keep document IDs separate. An agent run, diff, file and terminal each implement focus, open, close and restore commands. Store navigation targets and view positions separately from unsaved text. Preview tabs may be reused only if clean and unpinned.

### 2. Finding and owning the bytes

[Project](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/project.rs#L216) coordinates stores. [Worktree lookup](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/worktree_store.rs#L535) maps a path to an owning tree, backed by [snapshots](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/worktree/src/worktree.rs#L185) and [file I/O](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/worktree/src/worktree.rs#L944). [BufferStore](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/buffer_store.rs#L34) indexes in-flight loads by project path and open buffers by buffer ID. Concurrent opens can [join one task](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/buffer_store.rs#L930). [Saving](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/buffer_store.rs#L391) captures text and file metadata, including line endings, encoding and BOM. The [language buffer](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/buffer.rs#L104) tracks its saved version, [dirty state and conflicts](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/buffer.rs#L2459), [save completion and reload](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/buffer.rs#L1577).

**Transfer.** Resolve a server, worktree and path before sharing requests. A relative path alone collides across worktrees. A path is a lookup key, while an open document gets a stable ID. A confirmed rename updates the lookup. A delete plus an unrelated create must invalidate the old target. Keep load failures, previews and editable bytes as distinct result types.

### 3. Text, versions and positions

[SumTree](https://github.com/zed-industries/gpui/blob/66c3bc717f3930b216031296cecaadd5b5f78767/crates/sum_tree/src/sum_tree.rs#L212) uses shared nodes and [summaries and dimensions](https://github.com/zed-industries/gpui/blob/66c3bc717f3930b216031296cecaadd5b5f78767/crates/sum_tree/src/sum_tree.rs#L33) for seeking. Zed's [rope](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/rope/src/rope.rs#L26) uses chunks, supports [replacement](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/rope/src/rope.rs#L124) and [UTF-16 conversions](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/rope/src/rope.rs#L372). Its [text snapshot](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/text/src/text.rs#L113) includes visible and deleted text, fragments, version information and undo state. [Operations](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/text/src/text.rs#L903) and [undo](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/text/src/text.rs#L1342) participate in a replicated editing model. An [anchor](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/text/src/anchor.rs#L11) records an insertion identity, an offset within it and a bias for subsequent insertions. A bare line number loses that information.

**Transfer.** Keep local editor history for a single writer. For comments and selections, track a versioned source range and an explicit left or right bias. Map through known edits. If the edit history is missing or intersects the target ambiguously, show a stale target and offer to reopen the source. Start with this rule before considering replicated editing. Use indexed conversions for [source coordinate systems](https://zed.dev/blog/zed-decoded-text-coordinate-systems). Byte offsets, UTF-16 offsets, columns on screen and grapheme boundaries serve different purposes.

### 4. Multi-file review and rendering

[Editor.for_buffer](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/editor.rs#L1861) wraps even a single document in a [singleton MultiBuffer](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/src/multi_buffer.rs#L1327). Multiple [excerpts](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/src/multi_buffer.rs#L961) can reference disjoint ranges. Its [snapshot](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/src/multi_buffer.rs#L783), [edit routing](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/src/multi_buffer.rs#L1469) and [source mapping](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/multi_buffer/src/multi_buffer.rs#L1999) let navigation and review reuse the editor. See the [user-facing multibuffer behavior](https://zed.dev/docs/multibuffers).

[DisplayMap](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/display_map.rs#L208) layers inlays, folds, tabs, wrapping and blocks over this projection. An [editor snapshot](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/editor.rs#L3125) links a view to its display state. [GPUI Element](https://github.com/zed-industries/gpui/blob/66c3bc717f3930b216031296cecaadd5b5f78767/crates/gpui/src/element.rs#L53) separates layout, prepaint and paint. Zed's editor [requests layout](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/element.rs#L8633), [prepares visible content](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/element.rs#L8717) and [paints](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/editor/src/element.rs#L10254). A diagnostic block can occupy space without introducing text into the document.

**Transfer.** Start with read-only review excerpts. Project source ranges into visible sections and route edits to a full source buffer. Keep headers, deleted rows, separators, expanded context, folds and visual wrapping outside persisted coordinates. Avoid allocating a live editor for every hunk. Mount one for the selected source and render the rest with the existing review components.

### 5. Language services

[Language buffer edits](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/buffer.rs#L2782) drive [reparsing](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/buffer.rs#L1868). A [syntax map](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/language/src/syntax_map.rs#L376) can adjust old ranges before a fresh parse completes. [LspStore](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/lsp_store.rs#L3184) registers documents with servers, accounts for [sync modes on edits](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/lsp_store.rs#L10104), handles [save events](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/lsp_store.rs#L10224), and provides queries such as [definitions](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/lsp_store.rs#L7616) and [completions](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/project/src/lsp_store.rs#L8315).

**Transfer.** Use local syntax for immediate feedback and one shared server-side coordinator for language operations per workspace and draft owner. Cancel obsolete queries, route responses by document and version, and expire results when context changes. Keep typed characters visible even when a language server is offline. Start with diagnostics and go-to-definition. Enable rename or code actions only when every affected document can participate in a validated edit.

### 6. Agent sessions and change review

The [agent connection](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/src/connection.rs#L106) distinguishes creating, loading and [resuming](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/src/connection.rs#L197) sessions. A [submission](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/src/submission.rs#L20) has its own identity and separate response states. A [pending diff](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/src/diff.rs#L511) holds base text, a new buffer, a multibuffer, diff and revealed ranges. [Finalized diffs](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/acp_thread/src/diff.rs#L677) have their own state. [BufferDiff](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/buffer_diff/src/buffer_diff.rs#L88) can query [hunks intersecting a range](https://github.com/zed-industries/zed/blob/e67381a803f66c832951f40a3b1759c3d5e7e59e/crates/buffer_diff/src/buffer_diff.rs#L364). [Zed's external agent support](https://zed.dev/docs/ai/external-agents) is a useful reference for capability differences.

**Transfer.** Preserve the server's existing [runtime registry](../../packages/server/src/agent-runtime/registry.ts) and [capability-aware ACP resume](../../packages/server/src/agent-runtime/acp-resume.ts#L15). A transport failure after a submission can leave acceptance unknown. Reconcile using run and submission IDs before offering a retry. Never infer that an agent can stage proposals or steer an active turn merely because it supports chat. A terminal transcript is a separate output surface. Give it links to the same documents and diagnostics, keeping PTY lifecycle independent from editor tabs.

## Where Redcode can start

| Capability | Rust and GPUI today | Electron today | Shared decision |
| --- | --- | --- | --- |
| Source load | [open_fs_file](../../apps/desktop-gpui/src/app_actions.rs#L2252) stores up to 16,000 characters and formats errors as text. [Preview rendering](../../apps/desktop-gpui/src/workbench_deep.rs#L2107) can redact, format and cap output at 24,000 characters. | [File model](../../packages/app/src/workspaces/files/model.tsx#L166) coalesces scoped loads and also handles virtual skills. [File view](../../packages/gui-extensions/src/file/view.tsx#L192) handles previews, selection and comments. | Keep previews. Add a separate complete, lossless document load with an explicit read-only reason. A preview, sampled checksum or error message must never become save input. |
| Review and comments | [Diff conversion](../../apps/desktop-gpui/src/diff.rs#L135) redacts patches and can synthesize fallback hunks. [Comments](../../apps/desktop-gpui/src/app_actions.rs#L1782) already feed the composer. | [Review model](../../packages/gui-extensions/src/review/model.ts#L26) tracks Git, branch and turn scope, selection and per-session state. | Attach source identity and side to real diff metadata before rendering. For synthetic, redacted or unverified hunks, allow file navigation only when authorized. Never guess an exact edit range. |
| View lifetime | [Selected content](../../apps/desktop-gpui/src/state.rs#L463) and [path tabs](../../apps/desktop-gpui/src/app_actions.rs#L4084) need per-document ownership. | [Workbench](../../packages/app/src/runtime/extension/workbench-model.ts) already has two groups, placement, ratio, expansion and maximization. | First introduce typed items inside each shell. Preserve the existing layout. Add arbitrary split trees after two-view tests. |
| External handoff | [Project directory menu](../../apps/desktop-gpui/src/workbench_deep.rs#L2054) exposes VS Code, Cursor, Zed and PowerShell. | [Open in app](../../packages/gui-extensions/src/file/open-in-app.tsx#L93) checks installed apps and local server context. | Offer `Open in IDE` for the resolved file. Add line and column only where supported. Never treat a remote path as a local file. |
| Agent control | [Steering checks](../../apps/desktop-gpui/src/harness_control.rs#L39) already consider runtime capability. | The web renderer can use its existing extension SDK and server client. | Use the same server-reported actions for Antigravity, ACP, Claude and Codex. Keep explicit provider configuration and existing permissions. |
| Terminal and tasks | [Native terminal state](../../apps/desktop-gpui/src/vt100.rs) already exists. | [Terminal search](../../packages/gui-extensions/src/terminal/search.ts) provides a navigation surface. | Reuse PTYs. Normalize file locations from test failures so a failing check can open the same source view as a review comment. |

Two issues deserve focused regression tests. The native open path checks an app generation before assigning a shared content slot. If A and B open within one generation and A completes last, a late result may paint into B's slot. This is a code review finding that still needs reproduction. Key completion by document and request ID. The [native text helper](../../crates/redcode-client/src/client.rs#L581) interpolates a relative path into the request and uses lossy UTF-8 conversion. Test path segment encoding for spaces, `#`, literal `%` and non-ASCII names. Verify complete bytes before enabling edits.

### Native editor choice

The [design system](../../vendor/design-system-gpui/rust/reddb-io-design-system-gpui/src/lib.rs#L19) already exposes the [GPUI Kit editor](https://github.com/longbridge/gpui-kit/blob/e97fe438129c5e4ccab504f2e6fafd9a4e396bba/website/base/primitives/editor.md). The installed `gpui-base 0.11.0` source in `src/input/base/state.rs` puts the rope, focus and scroll state together in `InputBaseState` (lines 441–537). `set_selected_range` accepts UTF-8 byte offsets (line 3799). The [example](../../apps/desktop-gpui/examples/editor_parity.rs) exercises it using the current dependency graph.

Begin with one writable editor entity per open document. Before enabling two writable views, test whether each view can independently own focus, scroll, folds and selection while consuming changes from one text history. Simply sharing an `EditorState` couples those properties. Creating two full histories creates divergent undo. Until the adapter or toolkit supports separate views reliably, a second pane can follow a read-only projection. Keep this rule identical in Electron.

The installed graph already includes Ropey and LSP types. The Windows normal dependency graph inspected here did not include a Tree-sitter parser. The presence of highlighting and diagnostics hooks is insufficient evidence of working language integrations. Probe one Rust and one TypeScript grammar on demand before adding a bundle of parsers.

### Electron editor choice

Mount [CodeMirror 6](https://codemirror.net/docs/guide/) on explicit source open from the GUI file extension. Load the editor and language packages lazily. Use the existing client SDK for document operations. Keep Node access in the desktop boundary. Dispose of the view on unmount, retain document history across tab switches, and keep per-view selection and viewport outside the shared history. Use transaction origin IDs to avoid replaying a mirrored change into its source view. Preserve the current diff and artifact renderers for read-only work.

[Monaco](https://github.com/microsoft/monaco-editor) remains a candidate if the paired tests expose missing editing or accessibility behavior. No comparative Monaco build was measured. The experiment establishes a working CodeMirror path and leaves production bundle cost open. A shared Rust text engine compiled to WebAssembly would introduce another ownership and synchronization boundary. Revisit it only if the same semantic tests repeatedly diverge or profiling shows a common bottleneck.

## Proposed contract for the two clients

This is a design sketch. It does not add endpoints to Redcode. Put the shared types in Schema and Protocol, orchestration in Core and Server, and client adapters in the generated client and Rust client. Keep the renderer on its SDK boundary. Regenerate the client after a public API change.

| Concept | Minimum fields | Owner and invariant |
| --- | --- | --- |
| Document key | server ID, worktree ID, server-resolved relative path | The server checks access and resolves aliases under the selected worktree. Preserve case according to the filesystem. Never construct a write target from display text. |
| Source snapshot | document ID, durable revision, full content or explicit read-only result, encoding, BOM, EOL, write capability | The server ties the revision to the exact bytes read and their file identity. The host cannot promote a partial response to editable content. |
| Draft | host ID, document ID, base revision, increasing edit sequence, current history head, saved history head | One host owns local typing and undo. Multiple hosts may hold drafts. Only the server confirms durable writes. Undo back to the saved head clears dirty state even though sequence numbers increase. |
| View | view ID, item ID, selection, scroll anchor, focus, folds | Each pane keeps its own view state. Closing one view does not discard another view's text. |
| Review target | run ID, turn or submission ID, review mode, hunk ID, old or new side, source snapshot, range, projection generation | Each visual span maps to exactly one source revision. Deleted lines refer to a historical snapshot. Header and separator rows have no source. |
| Edit request | document ID, base revision, expected draft sequence, range, insertion, origin and operation ID | Reject stale, malformed or mixed-source requests. Associate the operation ID with its payload and recorded result for safe retry. |

### Coordinates and updates

Use zero-based, half-open UTF-16 offsets into LF-normalized text for the paired desktop contract. Keep the original byte representation metadata for serialization. One rocket emoji occupies two UTF-16 units and four UTF-8 bytes. The same visible column can cover a different source offset after a tab, wrap or combining mark.

1. Convert a view position through the projection captured when the user selected it. Confirm the exact revision and side. For a zero-width insertion shared by adjacent spans, require explicit ownership.
2. Map the resulting source range through known local edits or refuse it. Check order, bounds and Unicode scalar boundaries. Do not silently round a position between surrogate halves. Honor normal grapheme navigation in the actual widget.
3. For GPUI, convert the source offsets to byte boundaries using an indexed line or rope summary. For CodeMirror, use offsets in its normalized document. For [LSP](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/), convert to line and character under the negotiated encoding, defaulting to UTF-16 if none is negotiated.
4. Group an accepted agent proposal into one undo transaction on the owning document. Send ordered batches for diagnostics when needed. Local typing and caret updates should not wait for a server round trip. Drop obsolete results, detect sequence gaps and request a full resync before accepting more edits.

### A safe route to saving

The [current file handler](../../packages/server/src/handlers/fs.ts#L50) accepts a path and bytes on write. Its [weak cache validator](../../packages/server/src/handlers/fs.ts#L74) uses size and modification time. The [file protocol](../../packages/protocol/src/groups/fs.ts#L33) also supports partial reads. None of those operations establishes ownership of a particular base revision. Do not wire the editor's Save command directly to this write path.

- **Open.** Return the complete authorized snapshot and revision together. Initially allow strict UTF-8 with optional BOM and uniform LF or CRLF. Preserve final newline and all unrelated bytes. Keep binary, mixed-EOL, unsupported, virtual, oversized, partial and redacted inputs read-only. Never pass source contents to agent context or logs implicitly.
- **Edit.** Capture the base and keep all changes local. On an external change, reload a clean document after verifying identity. Preserve dirty text, freeze application of stale agent proposals and show a comparison for conflicts. Treat [watcher events](../../packages/core/src/filesystem/location-watcher.ts) as invalidations only. A missed event must not disable conflict detection.
- **Save.** Send the captured revision, exact draft sequence, operation ID and proposed bytes. Check scope, identity and revision again under per-document coordination. Use a conditional write supported by the storage backend. Detect unsupported semantics explicitly. A lock covering only Redcode writers cannot serialize an independent IDE. A hash check followed by atomic replacement still leaves a race between the check and replacement. Keep in-place save disabled where the promised guarantee is unavailable and offer a separately authorized save to a new file with exclusive creation.
- **Acknowledge.** Associate success with the exact submitted snapshot. If another keystroke arrived, advance the base and keep the later draft dirty. If a commit response was lost, reconcile by operation ID and revision. On conflict or write failure, retain the draft and offer compare, reload with confirmation, or save a copy.
- **Language service.** The [LSP client](../../packages/core/src/lsp/client.ts) reads saved files for agent tools. A separate editor connection serializes draft snapshots and checks the version of incoming diagnostics. A background file event must never replace an active draft with disk contents.

### Two different agent workflows

| Agent output | Available action | Failure behavior |
| --- | --- | --- |
| Proposed change with a verified base | Preview, apply to the matching draft as one undo step, or dismiss without writing | If the user or an IDE changed the base, preserve both sides and refresh the comparison. |
| Change already applied to disk | Inspect the actual worktree, comment, open source, or explicitly request a new inverse patch | Recompute and validate against current text before any inverse change. Reviewing or dismissing must never revert unrelated edits. |
| Only an unverified patch, a truncated excerpt or a log | Show the existing safe view and enable verified file navigation where possible | Disable precise source edits. Keep the agent run accessible even if the file is gone. |

For example, suppose Antigravity reports two files with `let answer = 1;`. The user chooses the second hunk. Resolve its worktree, target side and source revision before opening `b.rs`. If Cursor changes that file while Redcode has a draft, keep the draft and show the new disk version beside it. If the change was already applied by Antigravity, the user may comment on it without triggering another write. This scenario is the proposed first end-to-end test.

## Experiment and next decisions

The [lab instructions and fixtures](../../experiments/editor-parity/README.md) describe two independently implemented adapters. The Rust runner mounted GPUI Kit's editor in a headless window. The Electron runner mounted CodeMirror in a hidden sandboxed BrowserWindow. Both operated on the same synthetic sources.

| Check per client | GPUI | Electron |
| --- | ---: | ---: |
| Exact edit, caret, undo and redo on the base corpus | 7/7 | 7/7 |
| Invalid source edits rejected by adapter | 5/5 | 5/5 |
| Correct source selected and edited from two identical excerpts | 1/1 | 1/1 |
| Stale, crossing or separator edits rejected by adapter | 3/3 | 3/3 |
| **Total** | **16/16** | **16/16** |

The long fixture changes text after 10,000 lines. The native view reported 23 visible rows. The Chromium renderer had 36 mounted line elements. The counters measure different things. Neither provides a speed or memory comparison. The lab's minified JavaScript, including fixtures and runner, was 245,910 bytes. It excludes language packs. No production client size change was measured.

The projection test resolves `[31, 32)` in [two identical excerpts](../../experiments/editor-parity/review.json) to the digit in `b.rs` at revision 9, past a non-BMP character in preceding source. The adapters build the projection in memory and mount only the targeted full source in the editor. Live multi-file UI, native OS input, disk writes, agent transport, recovery, LSP and independent splits remain untested.

## Agent Review implementation

In both desktops, choose **Open source** on a changed file. A verified current line can start a review comment. Use **Edit** for a manual change or **Revert in draft** to restore one complete group of replaced lines or remove one group of additions. A partial selection, context line or deletion without a current line cannot be reversed this way. Keeping the current worktree version requires no write.

Move between files with **Previous file** and **Next file**. In Electron you can also select a file from the tree. The editor keeps unsaved text and undo history in memory while switching files. **Back to review** returns to the diff. **Resume draft** opens a draft for the same server, session, directory and path.

The tab strip groups open files in the current session and worktree. A dot marks a pending draft or a retained recovery copy. Save or discard it before closing that tab. Opening a search result outside the diff leaves the review file list unchanged. Comment and revert actions require a verified change in the review.

Choose **Search workspace** and press Enter or select **Search** to run a query. Both desktops show up to 100 matches from the same server endpoint. Searches use saved files. Drafts stay in the editor and line numbers can shift after edits.

| Mode | Source |
| --- | --- |
| Files | Ranked workspace paths |
| Text | Case-insensitive literal matches in saved files |
| Symbols | Workspace symbols from connected language servers |
| Outline | Symbols in the active saved file, including nested declarations |
| Problems | Language server diagnostics for the active saved file |

**Outline** and **Problems** can start a configured language server for the open file. Run the search again after saving or connecting a server.

### Navigate and rename symbols

In a local session, put the caret on a symbol in the Review editor. Both desktops use an installed language server and the current buffer, including unsaved edits. Other files come from the worktree. The desktop does not install a language server for these commands.

| Command | Action |
| --- | --- |
| **F12** or **Definition** | Jump to a single definition or choose a result. |
| **Shift+F12** or **References** | Choose a location by file, line and column. |
| **Alt+Left** and **Alt+Right** | Retrace symbol jumps within the current server, directory and session. |
| Hover or **Symbol info** | Read type details and documentation as plain text. |
| **F2** or **Rename** | Enter the new name, preview affected files and counts, then select **Apply to drafts**. |

The [navigation handler](../../packages/server/src/handlers/editor-navigate.ts) accepts buffers up to 512 KiB and returns up to 100 locations. It keeps UTF-16 columns for CodeMirror and the language server. [GPUI](../../apps/desktop-gpui/src/review_source/symbols.rs) converts them to and from byte offsets.

Rename supports text edits across up to 32 files and 2,000 replacements, with a 2 MiB combined limit for original and proposed text. Overlapping changes, resource operations and unsafe targets block the preview. Resolve other affected drafts or kept copies first. To rename the original declaration across modules, start there. Renaming an import can create a local alias.

**Apply to drafts** leaves the worktree untouched. Inspect each tab and save or discard each file separately. Saving several files is not atomic. Each save checks the original bytes for conflicts.

### Syntax and live diagnostics

The editor and disk comparison use syntax colors for recognized file extensions. Electron loads the matching CodeMirror grammar on demand. GPUI reuses the native diff highlighter for the visible lines. Large files can lose context for multiline tokens. Unsupported languages remain editable as plain text.

In a local session, open a file and turn on **Live checks**. After a 500 ms pause the desktop sends the current buffer to the local Redcode server, including unsaved edits. The first matching installed language server checks that version. Select a diagnostic to reveal its line. Starting another edit clears the previous results. Switching files, reloading or leaving the editor turns checks off. The editor shows up to 100 issues for a buffer of at most 512 KiB. Secret detection applies before sending the text and before rendering messages.

The server keeps one dedicated language server per active workspace for these checks and releases it after one idle minute. Each check opens and closes a versioned document without saving it. The server accepts document diagnostic responses and versioned diagnostic notifications. A server that only sends unversioned notifications cannot provide reliable live results. The **Problems** search remains available for the saved file. Diagnostics that require a compiler run on save may differ from live results.

The [server regression tests](../../packages/server/test/fs.test.ts) use the pinned TypeScript language server for consecutive invalid and valid edits. A separate stdio fixture checks concurrent requests and outdated notifications. The desktop tests use controlled HTTP responses.

For a local session, **Keep locally** stores a plain-text copy of the draft and the original in the desktop profile. Each desktop uses its own storage. The copy survives a restart. Open the same file from Review or search to recover it. Use **Keep locally** again to capture later edits. Saving or explicitly discarding the draft clears its copy. Undo history stays in memory. There is no automatic backup, synchronization between desktop apps or recovery browser. Secret detection also applies to local copies.

**Save** compares the original UTF-8 bytes with the file on the server. The server preserves the original BOM and uniform LF or CRLF endings. It only replaces an existing regular file of at most 2 MiB in the local worktree. Linked files, mixed line endings and files flagged by secret detection are excluded. Cooperating Redcode writers use the same process-local lock. An independent IDE can still write between the final comparison and the rename.

After a conflict, compare **On disk** with **Your draft**. Incorporate external changes manually in the editable pane. **Use disk as base** records the displayed disk version as the new comparison target and leaves the draft untouched. **Save** checks that version again before replacing the file. If the file cannot be read safely, the draft is available for copying or discard.

The [shared source cases](../../packages/gui-extensions/src/review/source.cases.json) cover navigation and the contents of reverted drafts. The [renderer tests](../../packages/app/e2e/regression/review.spec.ts) and [headless GPUI tests](../../apps/desktop-gpui/src/review_source.rs) exercise editing with controlled server responses. The [server tests](../../packages/server/test/fs.test.ts) use temporary worktrees and HTTP requests to exercise actual writes, search and a [test language server](../../packages/core/test/fixture/editor-lsp.ts) over stdio.

## Delivery order and acceptance criteria

Each row is a paired deliverable. Use the same named fixtures and command results in both clients. Ship a capability only after both clients meet its acceptance criteria. Keep English product copy and preserve user data verbatim.

| Order | GPUI implementation | Electron implementation | Required joint test |
| --- | --- | --- | --- |
| 1. Review → source → return | Resolve a trusted target before diff rendering. Open a dedicated read-only source item with a per-document request token. | Extend review selection and the file extension with the same location and return target. Load CodeMirror on demand. | Navigate two identical hunks in separate worktrees, then return to the same run, scroll and comment. Reverse A/B load completion, try a deleted line and an expired target, and check supported IDE handoff. |
| 2. Local editing and recovery | Use the existing editor for the active draft, with a byte conversion index and one owner for undo. | Route CodeMirror transactions through the same draft rules. Keep text and history when changing tabs. | Run the shared corpus, actual keyboard, IME, clipboard, high DPI, accessibility, dirty close, reopen and crash recovery. No accidental source disclosure in session metadata. |
| 3. Durable save and agent proposals | Add typed Rust client results and conflict UI. | Consume the generated API and the same conflict reasons. | Exercise two clients, an independent IDE, same-size external edits, renames, lost acknowledgement, typing during save, disk failure and unavailable conditional storage. Verify bytes and preservation of all drafts. |
| 4. Code intelligence and checks | Bind local syntax, diagnostic markers and navigation to the active snapshot. | Use lazy language support and decorations. Route test output to source commands. | Diagnose an unsaved Rust and TypeScript edit, navigate to a definition, discard a late result, restart a server and return from a failing test. |
| 5. Multiple views and workspace restoration | Split item state from document history. Track pane-specific focus and scroll. | Extend existing workbench groups and synchronize transactions once. | Show the same file twice. Edit in A, undo in B exactly once, preserve independent cursors and restore the layout after restart. |
| 6. Self-contained development workflow | Connect project search, symbol navigation, file operations, Git hunks, tasks and terminal to the same item model. | Reuse the GUI extensions and the same command contracts. | Finish a real cross-file fix from agent request through review, edit, tests and Git staging without requiring a second IDE. Repeat the flow with an external editor taking over midway. |

**Resource gate.** Repeat the [existing Windows baseline methodology](upstream-review-2026-12-12.md#windows-native-desktop-benchmark) with paired release builds on an otherwise idle machine. Track executable and installer bytes, process-tree private memory and working set, idle and streaming CPU, cold first paint, first editable source, p50 and p95 key-to-paint time, and retained memory after closing tabs. Keep the server separate, include all Electron helpers and label cold and warm samples. Compare each shell against its own baseline.

Test chat alone, an active run plus a 10,000-line source, a large single line, repeated tab switches and a multi-file review. The chat-only path should load no editor language packages or start a language server. Capture raw runs and agree on budgets from measured distributions before making a performance claim. The earlier first-request timing does not measure a visible or editable frame.

**Decision after the first paired delivery.** Verify that a user can move from a real Antigravity change to a precise source location and back in both clients while keeping their current IDE open. If source identity or revision is missing, fix the originating event or server contract first. A new renderer cannot recreate missing provenance.
