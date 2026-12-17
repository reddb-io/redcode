# Native composer attachment verification

Windows · 17 December 2026 · Reference tag `v0.94.3`

## Behavior

The comparison uses the archived Electron sources in `packages/app/src/composer`, especially `request.ts`, `comment-note.ts`, `schema.ts` and the queue and draft code. A member of the team can extract that tag with `git archive` without changing the current checkout.

| Case | Expected result | Coverage |
| --- | --- | --- |
| Undo a queued prompt | Restore the editable display text, an inline note, a selected line and the image. A review card owns the selected file. | Native Undo and send in both clients |
| Retain a draft | The previous editor is no longer the source of truth. A queue edit keeps the original draft independent. | Rune starts a second process with the same profile. GPUI parks the tab, saves preferences to a temporary file, clears the parked state and reloads the serialized draft. |
| Edit in place | A changed prompt has one review instruction and preserves the file URI, line, image and text bytes. | Rune edit and re-admission against the isolated service, plus GPUI request construction and queue tests |
| Structured context | Keep repeated mentions distinct, convert offsets after non-BMP characters, retain descriptions and omit transient browser handles. Removing a path reference removes its model instruction. | Rust tests for restoration, removal and serialization |
| Presentation | The composer excludes generated instructions. The composer and sent image previews fit the source image inside their frames. A file reference, a review comment and an inline file have distinct controls. | Rune rendered tree and PNG. GPUI design system Card, Text and compact controls in the native test window. |

The layout test opens separate 1320 × 860 and 960 × 680 GPUI windows and verifies their viewport sizes. It checks that the controls for three cards and the send button are visible, fit the window and do not overlap. It clicks the reference and review removal buttons, checks the surviving file and verifies the draft text. The compact cards share a single horizontally scrollable row. The GPUI preview cache drops entries as cards leave the strip.

Rune derives attachment spacing and radius from the vendored compact spatial roles. It renders those values with Rune primitives. The synchronization check compares 1,663 generated Rust files against a fresh extraction, including the queue rewrite and session view code.

## Live acceptance

The [opt-in runner](../../apps/desktop-rune/context-live.ts) creates a temporary workspace and session on the registered loopback service. A separate local service supplies the test sidebar and desktop profile. The runner forwards only the synthetic session operations and supplies the selected catalog entry. It never exports the user's history or changes the default model.

The prompt starts dormant. A native action withdraws the row and a second native action submits the restored draft. The checks count requests, compare the file URI including the encoded space and line query, check the submitted and persisted bytes, and require the selected provider and model in the reply. Three fresh random codes exist only in the inline note, the selected line and the review respectively. The image check requires the black letter R from the RedDB platform icon.

Each final run verifies the service returned a session-wide deny rule before submission and rejects any response with a tool call. An earlier run relied on the prompt instruction alone. The model invoked the shell to locate the test files. The run was interrupted and archived. Earlier model responses that omitted marker or color information failed their checks. One Rune 2.5 response returned all codes but lowercased part of one marker. The stored bytes were correct. The runner now explicitly requests uppercase markers and keeps the exact string comparison.

| Model via OpenRouter | Rune | GPUI |
| --- | --- | --- |
| Gemini 2.5 Flash Lite | Passed | Passed |
| Gemini 3.1 Flash Lite | Passed | Passed |

A pass requires one withdrawal, one accepted outgoing request, the expected data in the persisted message, all three marker codes, the letter and its color. Model output can vary between runs. The checks do not permit a fallback provider or a retry with a weaker assertion.

An earlier Rune test closed the process while an optimistic bubble was still waiting for a connection. It failed the outgoing request assertion. The second render now leaves more time for server acknowledgment on a loaded Windows machine. The runner archives its own session and deletes its temporary note. Live requests can incur charges. Only use a service and model approved for testing. The archived conversation remains in that service. Local proof files contain the selected model and boolean results. Rune screenshots and element trees show only the synthetic project.

## Regression checks

- `bun run check` passed lint and 27 typecheck tasks.
- The Rust test suites passed 41 client and 147 desktop tests. Ten tests are opt-in or ignored by default.
- Rune passed the 17 prior workflow scenarios and the additional rich queue edit. The separate GPUI native turn scenario also passed. These scenarios use a disposable daemon and simulated failures. Only the explicit live runner exercises paid model inference.
- The live model checks cover the restored composer. The queue mutation tests separately check order, cancellation and rollback behavior.

## Reproduce

Use the workspace toolchains and the rebuilt Windows archive in `REDCODE_TEST_NATIVE_PACKAGE`. Set `REDCODE_TEST_GPUI` to the GPUI test executable printed by `cargo test --locked -p redcode-desktop-gpui --no-run`.

```powershell
bun run sync:rune
bun run check
cargo test --locked -p redcode-desktop-gpui -p redcode-client
bun run test:native-turns
bun run test:native-turns gpui
bun run test:native-context rune openrouter google/gemini-3.1-flash-lite
bun run test:native-context gpui openrouter google/gemini-3.1-flash-lite
```

Use `target/native-turns` for regression artifacts and `target/native-context` for live proofs. A passing request check alone does not constitute a passing model check.

## Scope

The GPUI tests mount the real root view in the headless Windows harness. They do not capture the OS compositor. The live test starts at queued delivery, so it does not exercise a native file dialog, a drag from Windows Explorer, a remote filesystem, every supported file type or every DPI setting. The current GPUI profile stores inline draft content with local preferences. Large file drafts can increase the size of this file. No installer or release is produced.
