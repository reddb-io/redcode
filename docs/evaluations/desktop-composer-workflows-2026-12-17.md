# Desktop composer and follow-ups · Windows · 2026-12-17

This pass uses the Electron v0.94.3 [composer and queue cases](https://github.com/reddb-io/redcode/blob/v0.94.3/packages/app/e2e/regression/session-queue.spec.ts), [tab ownership cases](https://github.com/reddb-io/redcode/blob/v0.94.3/packages/app/e2e/regression/tabs.spec.ts) and [evaluator selection](https://github.com/reddb-io/redcode/blob/v0.94.3/packages/app/e2e/regression/reasoning-models.spec.ts) as behavior references. The [earlier audit](electron-rune-regression-audit-2026-12-17.md) covers other screens.

## User paths

- In Rune, open **S1/S2** in the conversation toolbar or search the command palette for **Composer settings**. The toolbar folds on narrow layouts. The searchable dialog contains delivery, permission review, session reasoning and saved evaluator connections. Per-session overrides require an active conversation.
- In GPUI, open **Settings → General → Default Follow-Up Delivery** or **Settings → Models** for System One and System Two. The composer offers per-session reasoning. A fresh draft can request a mode when creating its session.
- Choose a configured connection to request models. Search the catalog, select one result and verify it. **Verify and save** keeps the current principal and enablement. **Verify and enable** explicitly assigns the displayed model as System Two for the server. A new activation keeps single reasoning as the default. Session overrides can then use Observe or Dual.
- Edit a queued row, save it or press Escape to return to the separate draft. Drag the row in Rune or use the GPUI move buttons. Undo returns a queued message to the composer. Remove withdraws it.

The GPUI panel uses the vendored design system. Rune uses the Redcode workbench and native Rune controls. The shared [settings contract](../../apps/shared/reasoning_setup.rs) binds discovery, probe and save to the selected account. Neither client starts remote discovery simply by rendering settings.

## What ran

Both clients used the isolated Windows fixture with an authenticated local Redcode service and two dormant queued prompts. Each test run starts with its own temporary project, data directory and profile. The harness checks server state as well as rendered controls.

| Behavior | Rune desktop harness | GPUI headless application |
| --- | --- | --- |
| Session reasoning | Click Single, then restore the default. Read the effective source after each change. | Apply Single, clear the override, then apply Dual after explicit setup. Read the daemon state. |
| Evaluator | Search 32 options for item 24, reject a failed probe, then verify a successful save and compare settings. | Click discovery, filter to item 24, reject a failed probe, then explicitly enable with the displayed principal. |
| Preferences | Reopen the same profile and check Queue. Cancel permission review and keep Ask first. | Round-trip the delivery preference and thread and new-session drafts through the actual preference file format. |
| Draft ownership | Reopen the profile, switch between a thread and a new draft, then cancel a queue edit. | Switch drafts, keep selection and undo history, finish a delayed file drop in its owning thread. Preserve newer input on send confirmation and preserve the draft on failure. |
| Queue | Drag both ways, fail the second replacement, verify the originals, edit the first row, undo and remove. | Click move, edit, undo and remove. Force the second admission to fail, then retry and verify order and text with the service. |
| Delivery and races | Verify dormant queue submissions and the restored composer. | Inspect Queue and Steer request bodies, including a file URI with a space. Reject promotion, simulate interruption races and fail worktree creation. |

Remote model listing and the paid evaluator probe are simulated. Settings reads, successful settings writes, queue admissions and withdrawals use the service. The tests inject rejected requests and simulated interrupt outcomes, and intercept generation. They do not measure real inference, external authentication or model quality.

## Reproduce

Set `REDCODE_TEST_NATIVE_PACKAGE` to a Windows archive folder containing the Redcode service and the rebuilt Rune executable. From the repository root run `bun run test:native-turns`. The harness writes Rune trees and screenshots to `target/native-turns`.

Run `cargo test --locked -p redcode-client -p redcode-desktop-gpui` with the workspace toolchain. For the separate GPUI scenario, build with `cargo test --locked -p redcode-desktop-gpui --no-run`, set `REDCODE_TEST_GPUI` to the resulting test executable and run `bun run test:native-turns gpui`. The [fixture](../../apps/desktop-rune/turn-smoke.ts) starts the daemon for the [native scenario](../../apps/desktop-gpui/src/tests_turns.rs). The scenario accepts only its local loopback target.

## Remaining differences

- The service exposes append and withdraw operations. Queue rewrites require several server requests. The client stages replacements first. A concurrent worker consuming a row or a failed withdrawal can still require reconciliation. Check the refreshed queue before retrying.
- The [rich context follow-up](desktop-attachment-context-2026-12-17.md) covers restoring structured references and testing multimodal delivery. Delayed drops in Rune still need dedicated coverage.
- The GPUI run uses a real view with headless input. Native Windows focus, system file dialogs and full visual equivalence across all densities remain separate checks. Other Electron settings pages are outside this pass.
