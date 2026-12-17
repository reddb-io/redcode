# Redcode desktop handoff for December 17, 2026

## Current state

[Desktop commit a8d196937](https://github.com/reddb-io/redcode/commit/a8d196937cef45ae57d0650dd18f1699a42c46b1) is on `main`. It includes the Rune and GPUI changes and seven patch changesets. There is no desktop PR to merge. The latest public release at handoff is [v0.94.5](https://github.com/reddb-io/redcode/releases/tag/v0.94.5). The release workflow has **not** been dispatched for this work.

**Start with the intermittent pause when opening Accounts in Rune.** Account switching works in the Windows tests, but the UI can still take seconds to respond. Investigate this before publishing the next release.

## What changed

- Rune starts the deferred plugin queue once per window and yields before starting its first deferred VM. Dev builds use embedded plugin bytecode and optimize the script interpreter. A cold or empty catalog now opens the same searchable picker as a populated catalog.
- GPUI puts saved accounts within reach on the Providers page. An in-progress sign-in keeps priority. The new interaction test verifies activation in the reloaded view and through an independent server read.
- The same commit restores other desktop workflows. The [Electron 0.94.3 comparison](electron-rune-regression-audit-2026-12-17.md), [providers](desktop-provider-workflows-2026-12-17.md), [composer and queues](desktop-composer-workflows-2026-12-17.md), [attachments and context](desktop-attachment-context-2026-12-17.md) and [settings](native-settings-2026-12-17.md) reports describe coverage and remaining differences.

## Windows evidence

| Check | Result |
| --- | --- |
| Project lint and types | Lint clean. All 27 typecheck tasks passed. |
| Rust | 153 GPUI tests and 41 client tests passed. The opt-in account switch test also passed separately. |
| Model resolution and sign-in | 54 model resolver tests and 4 targeted server tests passed. Browser consent was outside these tests. |
| Source reproducibility | Fresh Rune sync matched all 1,670 compared Rust files. Both development and optimized Windows builds compiled. |
| Disposable account test | GPUI switched B → A → B, confirming UI and server state after each click. Rune checked B, switched to A and verified the service selection. Cleanup removed both synthetic credentials. |
| Real providers | Earlier runs used one existing OpenAI account and one existing OpenRouter account in each client. Same-provider switching used only synthetic accounts as agreed. No new paid calls were made during this final check. |
| Rune cold catalog | The development build passed both empty and 348-model cases. The final optimized build passed both cases. Each had 0 of 100 frames over 200 ms after the first frame. The harness reported p95 of 31.8 ms empty and 45.3 ms populated in those two runs. |

The local Windows harness used the CLI from the checkout with an isolated profile. See `empty-release.log` and `full-release.log` in the local test folder below. The results above cover source builds. The account round trip used the optimized build just before the final picker change. No public archive contains these changes yet.

## Reproduce the remaining pause

1. Read [the provider test instructions](desktop-provider-workflows-2026-12-17.md). Use a matching Windows test package with `REDCODE_TEST_NATIVE_PACKAGE` and the GPUI test executable with `REDCODE_TEST_GPUI`. Run `bun run test:native-providers` for the disposable round trip. Keep the user's real default account unchanged.
2. Run `bun run test:rune-responsiveness` and `bun run test:rune-responsiveness --empty-catalog`. The normal script opens the picker at 5 seconds, enters a model ID, opens Settings at 12 seconds, selects Providers at 14 seconds and clicks Accounts at 17 seconds. The empty case keeps the search field open. Both cases run at 5 fps with 100 measured frames after the first.
3. Compare repeated cold and warm runs on an idle Windows machine. The previous runs shared CPU and memory with several Rust builds. A 200 ms budget is specific to this harness. The timing includes forced frames and waits. It cannot establish interactive frame rate or isolate server latency.
4. Capture a trace with Rune's `--trace` flag on the disposable test only. Inspect `quality.cpu_ms` around the 17,000 ms event, including any wait for the target element. One development trace took 13.85 s there despite the account key appearing at 14,000 ms. A separate optimized account-switch run reported a maximum frame of 17.92 s. Other runs were much faster. Neither the popup nor the harness has been established as the cause. Check the visible window as well as the script before declaring the issue fixed.

Start at [the script](../../apps/desktop-rune/responsiveness-smoke.ts) and [the popup test](../../apps/desktop-rune/provider-smoke.ts). In the generated Rune workspace follow `features/settings/src/pages/providers.rs` from `account_menu` through `popup::open` and `handle_account_pick`. Compare the script wait, event handling, rendering and server request separately. Local traces and logs are under `target/repair-945/turns/` on the development machine, including `picker-a-obs.jsonl`, `validated-providers.log` and `lasttrace.log`. They are untracked and may contain local data.

## Shipping and boundaries

- Keep Rune and GPUI in parallel, use the vendored design system and keep UI strings in English. Use official provider interfaces. Keep the Home dashboard separate from New session.
- Persist Rune changes in [desktop-rune](../../apps/desktop-rune/), including [responsiveness.patch](../../apps/desktop-rune/responsiveness.patch) and [sync.ts](../../apps/desktop-rune/sync.ts). The generated `vendor/opencode-rune` tree can be replaced by sync. GPUI provider code is in [provider_setup.rs](../../apps/desktop-gpui/src/provider_setup.rs) and [settings_deep.rs](../../apps/desktop-gpui/src/settings_deep.rs).
- The development checkout also contains separate untracked session editor and TQ catalog work. Keep those files and their changesets separate. Check the committed changesets on `origin/main` when planning the release.
- After the pause is understood and both clients pass, follow [AGENTS.md](../../AGENTS.md) and [redcode.yml](../../.github/workflows/redcode.yml). The expected patch is `0.94.6` if the public version and release plan have not changed. Let the workflow version the packages on `main`. Verify the GitHub archives and npm publication before announcing the release.
