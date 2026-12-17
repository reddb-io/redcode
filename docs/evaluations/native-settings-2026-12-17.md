# Native desktop review · December 17, 2026

## Review queue

Run `bun run sync:rune` to prepare the pinned sources and `bun run audit:desktop` to rebuild [the review queue](../../target/desktop-review/index.html) and [its data](../../target/desktop-review/audit.json). The [historical inventory](../../target/electron-reference-945/index.html) also includes the paths, declaration bodies and revisions for packaged, performance, IPC, mobile and browser tests.

The queue groups 445 Electron v0.94.3 desktop test declarations by 48 areas. A parameterized declaration can cover many cases. Open means the exact behavior has yet to be assessed. Partial links to related native checks. A route gap refers to a missing navigation path. None of these counts measure completed features. The script checks the reference commit, settings route coverage, area assignments and cited test markers. It does not run the referenced tests.

Electron lists 16 settings identifiers. Its [legacy agent-tools route](../../packages/app/src/settings/route.ts) opens Extensions → Tools. The Rune route table has 13 matching top-level IDs and the Tools subtab. GPUI exposes all 16 IDs. Native routing remains distinct from parity of individual fields and actions.

## Native workflows

| Workflow | Rune | GPUI | Further verification |
| --- | --- | --- | --- |
| Provider setup | In-app Settings → Providers → CLI agents opens the selected host's harnesses, including Configure. The detached settings window has no workspace navigation. | Settings → Providers exposes the installed agent controls and provider methods. | Fresh consent, cancellation, expiration and revocation for each provider. Check the chosen instance by generating a reply. |
| Accounts | An isolated server accepted two synthetic accounts, activation and rename. Rune selected the account and displayed a declined generation check. | The form and activation recorder checks cover conditional fields and cancellation of removal. | Use two distinct live accounts, reconnect and verify the selected account and catalog after restarting. |
| Host tools | Settings → Extensions → Tools, including compact navigation. | Settings → Agent Tools. | Installation, browser extension preparation, command editing, timeout editing, Rift initialization and two physical hosts. |
| Usage reporting | Settings → Usage reporting. | Settings → Usage reporting. | Host rotation during a pending request, RedDB transport on a live destination and delivery outside the fixture. |
| Short windows | The Rune smoke test uses the compact menu at 1067 × 735. | Provider controls and a 348-model selector at 1067 × 735. Both expanded toolbars at 920 × 640 and 1320 × 860, all four densities. | Native focus, scaling, actual Windows compositor and screenshot comparison across themes. |

The host tools contract reads the host inventory, restricts actions by support and installation, preserves the full settings object and reloads after writes. A failed request prompts a refresh. The reporting contract reads nested counters, restricts retries to pending and failed deliveries and omits blank credentials. Failed saves preserve the input until the page is reset. The clients use native controls and share the field and action rules in [host_tools.rs](../../apps/shared/host_tools.rs) and [usage_reporting.rs](../../apps/shared/usage_reporting.rs).

## Acceptance on Windows

- Set `REDCODE_TEST_NATIVE_PACKAGE` to the test archive containing `redcode.exe` and `desktop-rune/redcode-rune.exe`. Build `cargo test -p redcode-desktop-gpui --locked --no-run` and set `REDCODE_TEST_GPUI` to its test executable.
- Run `bun run test:native-settings`. The disposable service must persist disabled reporting without returning the synthetic signing secret and preserve disabled Rift options. The loopback relay checks a rejected save, resubmission, refresh, retry destinations, disabling and enabling a configured tool, and probing. No installation or external report is performed. Rune produces screenshots in `target/native-settings`. GPUI uses a headless test window.
- Run `bun apps/desktop-rune/provider-smoke.ts` for the isolated account lifecycle and `cargo test -p redcode-desktop-gpui -p redcode-client --locked` for the non-interactive checks.
- The installed service was also probed separately. Codex reported authentication and 12 models. Antigravity was unavailable to the installed service. Claude was installed and reported unauthenticated. The live probes do not establish successful generation. No changes were made to installed provider settings.

## Generation checks

The installed Windows service rejected the OpenAI authorization method before making an upstream request. Its OpenRouter check returned HTTP 400. With the same accounts on a temporary loopback service built from the workspace source, OpenAI generated successfully (HTTP 200). OpenRouter returned HTTP 429. A retry after the provider limit resets is still needed. All four checks preserved the active account. These checks used the shared client through the service. They do not prove that each desktop can complete a live conversation.

## Remaining work

1. Compare [provider workflows](desktop-provider-workflows-2026-12-17.md) with real onboarding and the selected account in both composers. Keep CLI instances separate from model-provider credentials.
2. Restore the Voice settings path in Rune. Compare provider selection, credential changes, model loading, recording cancellation and partial transcription. Rune already has dictation code.
3. Compare GUI extension discovery, permissions, installation and isolation with the Electron implementation. The existing Plugins tab alone does not demonstrate this behavior.
4. Exercise interrupted queue edits, delayed attachment drops and context restoration in both clients. See the [composer](desktop-composer-workflows-2026-12-17.md) and [attachment](desktop-attachment-context-2026-12-17.md) checks.
