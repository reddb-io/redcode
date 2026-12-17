# Desktop provider workflows

Baseline [Electron v0.94.3](desktop-functional-parity-2026-12-16.md). The comparison covers the provider and model selection paths reported on Windows in v0.94.5.

| Workflow | Electron reference | GPUI | Rune |
| Select a model | [Search, favorites and recent choices](../../packages/app/src/providers/models/list.react.tsx) | Both composers share a searchable picker with 24 results per page, per-provider favorites and recent choices. Settings has its own catalog search. | The native picker supports ID search, keyboard selection and account refresh. The compact drawer shares the refresh controls. |
| Select a model | [Search, favorites and recent choices](../../packages/app/src/providers/models/list.react.tsx) | Both composers open the same searchable picker. It pages through 24 results at a time. Select a model for default effort or select an effort button. | Existing native model picker. Its keyboard coverage still needs a separate comparison. |
| Connect a model provider | [Provider connection dialog](../../packages/app/src/providers/connect/dialog.tsx) | Settings → Providers lists server methods and saved accounts independently of the model catalog. Search includes account names. Key, browser, command and external flows use the server's integration ID and workspace. | Native connect dialog and provider catalog for the active workspace. |
| Manage accounts | [Provider settings](../../packages/app/src/settings/providers/controller.ts) | Activate, add, rename and confirm removal. A shared identity carries a separate warning. | The account menu switches the active credential. The options menu includes reconnect, rename and confirmed removal. |
| Check connectivity | Check the selected integration. | Check uses the active account. Refresh models addresses the provider ID. | Check active account and Refresh models live in the options menu. Refresh providers reloads the catalog. |
| Configure an executable | [Agent configuration](../../packages/app/src/shell/navigation/agents-harnesses.tsx) | Settings → Providers → CLI agents or Agents → Harnesses. | Agents → Harnesses (ACP) → Configure or Add ACP agent. |
| Start a session | Choose a provider instance before opening a run. | Start uses the current workspace and default permissions. Advanced agent session also accepts a model override and selected workspace MCP servers for ACP and Antigravity. | Start agent accepts the workspace and an optional model. Send prompt queues an instruction on the chosen run. |
| Check CLI access | Poll the selected instance's sign-in attempt. | Check installation and account state, sign in, cancel or start. | Check provider, sign in, cancel while pending or start. |

## Connection boundaries

A model API connection and a CLI agent have separate lifecycles. Checking the OpenAI provider does not test Codex. Codex uses its app-server interface. Antigravity uses the official agy ACP command. A generic ACP server takes an executable and a JSON argument array. Claude Agent SDK access uses a supported API or cloud billing configuration. Saved managed Codex accounts use provider sign-in.

A successful HTTP response can contain a failed check. Read the returned result and its message. A catalog-only check does not establish that an individual model can generate. A rejected, expired or missing credential must never switch to a different account silently.

## Acceptance

- Run the GPUI headless tests with a 348-model catalog and a 1067 × 735 settings window. Check search focus, page changes, selection, Escape, button bounds and the requests emitted by the browser sign-in and agent launch buttons.
- Run the Rune Agents smoke cases `cli-config`, `cli-login` and `cli-prompt` on Windows. These use an isolated profile and intercept writes. They exercise configuration, pending-to-complete status and queued delivery.
- On Windows, set `REDCODE_TEST_NATIVE_PACKAGE` to the directory containing the test CLI and Rune executable. Run `bun apps/desktop-rune/provider-smoke.ts` to create two synthetic accounts in a disposable service. The fixture intercepts the generation check. Account changes use the real local credential API.
- To exercise the GPUI window with the local service's account metadata, set `REDCODE_TEST_PROVIDERS` to a comma-separated list of saved providers and run `cargo test -p redcode-desktop-gpui saved_provider_directory_renders_on_windows -- --ignored`.
- With explicit consent, set `REDCODE_TEST_PROVIDER` to one saved integration ID and run `cargo test -p redcode-client --test provider_live active_provider_check -- --ignored --nocapture`. This sends a generation request that can incur provider charges. It verifies that the active credential stays the same. For a CLI probe use `REDCODE_TEST_AGENT` and the `agent_account_check` filter.

## Windows verification on December 17, 2026

An existing OpenAI browser sign-in failed before making an HTTP request on the installed build. The corrected local service generated successfully with HTTP 200. OpenRouter initially returned HTTP 400 because the selected Toolcall model requires tools. The corrected check used the free router and returned HTTP 200. Both checks preserved the active account. The official Codex and Antigravity probes listed 12 and 20 models respectively. The test service used an explicit search path for the official Antigravity executable. The installed service could not discover it by default.

Both native Windows settings views displayed the existing accounts. The Rune options menu opened against the test service with real connections. On a separate disposable server, the Rune menu switched accounts and the server confirmed the new active ID. GPUI sent the expected activation request after cancellation of a removal. The GPUI form test verified conditional answers and API key clearing.

Existing sessions were left signed in. The tests do not establish fresh OAuth consent, revocation, restart persistence or recovery from expired sign-ins across every provider. The Claude account used a consumer login without supported SDK billing. Multi-account testing used synthetic credentials on a separate service.

## Account and picker acceptance on Windows

The December 17 run used the Windows native clients, disposable UI profiles and the service from this checkout. The test relayed only a sanitized provider entry, the enabled models for that provider and a new test session to each client. The account and model calls reached the local service. The model requests used the saved connections. No credential was copied to the test clients. Each session denied tools and was archived after use.

| Provider | Enabled models | Model | Rune | GPUI |
| --- | ---: | --- | --- | --- |
| OpenAI | 12 | `gpt-6.3-astra` | Passed | Passed |
| OpenRouter | 336 | `google/gemini-2.5-flash-lite` | Passed | Passed |

Each native client opened the composer picker, searched by ID, changed from a different model and sent one short prompt. The test required the expected response marker, the selected provider and model on the completed assistant message, zero tool calls and the same active account before and after the turn. Both OpenAI cases also refreshed the account catalog once with the query present. OpenRouter supplied a static catalog. A separate GPUI settings run loaded both saved account entries from the installed service.

To repeat, use the Windows package and GPUI test binary from the same checkout. Set `REDCODE_TEST_NATIVE_PACKAGE` to the unpacked native test package and `REDCODE_TEST_GPUI` to the test executable printed by `cargo test -p redcode-desktop-gpui --no-run`. The runner uses the local service registration or an explicit `REDCODE_SERVICE_FILE`. Each requested client, provider and model triple incurs one real generation.

```powershell
bun apps/desktop-rune/provider-live.ts rune openai gpt-6.3-astra gpui openai gpt-6.3-astra
bun apps/desktop-rune/provider-live.ts rune openrouter google/gemini-2.5-flash-lite gpui openrouter google/gemini-2.5-flash-lite
```

The first runs exposed a race when opening an individual integration before plugin activation. The HTTP regression test starts with a direct integration request. Account setup and catalog routes now wait for plugin activation. The four model runs used an initial default-model request before this server fix. The current runner starts directly with the account request.

After the fix, a separate cold-start test queried the existing OpenAI and OpenRouter accounts directly in a fresh directory on the updated service. Each provider returned one saved credential and the same active ID after loading its catalog. The service listed 12 and 336 enabled models respectively. This check used no model calls. Unrelated MCP servers were disabled for this run.

The server OAuth tests start the advertised ChatGPT login method on loopback, check cancellation with two pending attempts, and reject the retired login method with HTTP 400. They stop before browser consent. The two-account Rune test ran against an isolated service from the updated checkout, then confirmed the active ID and removed both test accounts. In GPUI, both activation clicks were verified against the reloaded settings view and an independent integration read on the server. The test rejects unexpected activation IDs and removes the two synthetic accounts. The Rune debug harness logged long frames under load. These runs measure correctness only.

For the two-account round trip, use the Windows test package and GPUI test binary described above. Run `bun apps/desktop-rune/provider-smoke.ts --both` for both clients, `--gpui` for GPUI alone, or omit the option for Rune alone. The runner uses a disposable local server.

## Startup and switching regression checks

Use `bun run test:native-providers` to test both clients together. The test creates two synthetic credentials under a disposable service, checks which credential the server selected, and removes both credentials. It does not change the active credential in a personal profile.

With `REDCODE_TEST_NATIVE_PACKAGE` set, run `bun run test:rune-responsiveness` on Windows. It loads a session with 12 messages and a 348-model catalog, opens the picker, types a model ID, dismisses the picker and checks both account labels in Settings. Pass `--empty-catalog` to verify the searchable picker remains available while provider discovery has no results. The harness requests five frames per second for 20 seconds. Its timing output includes forced idle frames. Set `REDCODE_TEST_MAX_SLOW_FRAMES` to limit the number of frames over 200 ms after the first frame on a controlled runner. Compare cold runs under matched system load and keep the first frame separate.

Local Rune builds use embedded plugin bytecode by default. Start a debug binary with `--plugin-hot` to develop with disk overrides, or build with `OPENCODE_RUNE_EMBED_PLUGINS=0` to use disk-only built-ins. Release builds always embed built-ins.
