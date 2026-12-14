# Desktop editor parity experiment

This lab checks whether the editor already available in the Rust desktop and a small CodeMirror 6 setup in Electron can perform the same source edits. It makes no changes to the distributed clients, app preferences, workspace documents or server API. See the [architecture assessment](../../docs/evaluations/zed-architecture-2026-12-13.md) for the product implications.

## Reproduce on Windows

Use a working Redcode checkout with its regular Bun dependencies, the Electron binary installed for `packages/desktop` and the native desktop build prerequisites. Use the repository's toolchain and Cargo cache settings. If dependencies are missing, install the usual workspace dependencies first. The lab's private package has its own lockfile outside the app workspaces.

From the repository root, run the [Rust example](../../apps/desktop-gpui/examples/editor_parity.rs) with the desktop's existing test support. The profile override below reduces dependency optimization in this experiment. A warm run can also use `--offline` if the crates are cached.

```powershell
cargo run --locked --profile test --config 'profile.test.package."*".opt-level=0' -j 2 --package redcode-desktop-gpui --example editor_parity
```

Run the Electron lab from its own directory. The [launcher](probe.ts) bundles the [renderer](view.ts) into `.out` with Bun and resolves Electron from the desktop package. The [main process](main.cjs) opens a hidden sandboxed window with Node integration disabled. The launcher uses a new temporary user data directory and removes it when the process exits.

```powershell
Set-Location experiments/editor-parity
bun install --frozen-lockfile --ignore-scripts
bun run probe
../../node_modules/.bin/tsgo.exe --ignoreConfig --noEmit --target ESNext --module ESNext --moduleResolution bundler --strict --skipLibCheck --resolveJsonModule --types bun view.ts probe.ts
```

Both executables must exit successfully and report **16 cases passed** each. A successful build alone does not run the Rust assertions. The electron process has a 60 second timeout. Neither runner opens a project, contacts an agent or saves the sample files.

## What is exercised

| Input | Oracle | Cases per client |
| --- | --- | ---: |
| [Accepted source edits](cases.json) | Exact text after replacement, caret after insertion, original text after undo, new text after redo | 7 |
| [Invalid source edits](cases.json) | Adapter refuses stale version, split surrogate, out-of-bounds range, mixed line endings and reversed range | 5 |
| [Accepted review edit](review.json) | Select the second of two identical excerpts, check its source identity, edit that entire source in the widget and check caret, undo and redo | 1 |
| [Invalid review edits](review.json) | Adapter reports the expected reason for stale revision, crossing files or touching separator text | 3 |

The input convention is zero-based, half-open UTF-16 code units in LF-normalized text. Insertions use LF. For a test with `prefixLines`, offsets start after the generated prefix. The harness reconstitutes uniform CRLF for text comparison in memory. The Rust boundary oracle scans Unicode scalars to compute UTF-8 byte offsets. Its linear scan is for testing. A production editor needs indexed conversions. The fixtures cover a combining sequence, a tab, non-BMP characters, empty text and an edit after 10,000 generated lines. They do not define grapheme navigation or a general encoding detector.

The review adapter builds a projection once from two LF source documents. The numeric edit range belongs to that exact projection. Each span maps the range to its owning file and revision. Only the selected full source is mounted. The synthetic separator never reaches the editor. The lab does not display a live multi-file editor, rebase incoming edits, or synchronize multiple views.

## Recorded run on 2026-12-13

- Redcode base `50a4557d` on Windows. Rust used the existing GPUI Kit 0.11.0 editor with `gpui-fast` in a headless window. Electron 44.4.5 used CodeMirror state 6.7.6, view 6.44.3 and commands 6.11.2 in a Chromium renderer. Both runs passed 16/16.
- Both windows requested 820 × 460. On the long fixture, GPUI reported 23 visible rows and CodeMirror mounted 36 line elements before editing. DOM overscan and the native visible range are different measures. The assertions only check that a nonempty subset is reported.
- Bun 1.4.5 produced a 245,910-byte minified, uncompressed JavaScript bundle including the harness and fixtures, without language packs. This is a lab build. Measure the actual lazy chunk in the product before estimating installer impact.

These are programmatic widget and adapter checks. They do not measure latency, memory, CPU, GPU behavior, startup, accessibility, IME, keyboard routing, disk safety, language services or live agent behavior.
