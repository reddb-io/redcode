# Public agent interfaces in Redcode

Reviewed on Windows on December 16, 2026. Rune and GPUI send provider checks to the same server.
The executable and its account belong to the selected execution host. This review covers the built-in
adapters and model connections. User-provided executables, custom ACP agents and third-party plugins
have their own behavior.

## Findings and changes

| Area | Previous behavior | Current behavior |
| --- | --- | --- |
| Codex | Native app-server coexisted with inherited browser and headless grants for a private endpoint. | The official [app-server](https://developers.openai.com/codex/app-server/) handles native sessions and device authorization. Retired grants are neither resolved nor automatically converted. |
| ChatGPT | A legacy grant could be relabeled using stored metadata. Some model requests copied Codex session headers. | Redcode registers its own client through [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source). Its Responses model is restricted to the public provider and HTTP endpoint. The managed Codex profile uses the documented [token command](https://developers.openai.com/codex/config-reference/). |
| Claude Code | Older or unidentified CLIs could fall back to handwritten control messages. The catalog requested experimental usage details. | The [Agent SDK](https://code.claude.com/docs/en/agent-sdk/typescript) owns the protocol. Redcode checks CLI version and billing when probing, launching and resuming. It uses `supportedModels()` and does not request subscription quotas. |
| Antigravity | The client could assume an unadvertised sign-in method and accept arbitrary sign-in links. | The [ACP](https://antigravity.google/docs/ide/extensions/acp/) client selects an advertised method and accepts only HTTPS Google Accounts links. On 1.5.32 and newer it checks [login status](https://antigravity.google/docs/install/?tab=cli) by exit code. The official CLI remains responsible for authentication and quota reporting. |

## Operating limits

- Sign in with ChatGPT supports eligible open-source deployments. Hosting, paid distribution and moving a grant between machines have additional requirements. Keep a host's authorization on that host.
- Redcode takes a conservative approach to [Anthropic's billing guidance](https://code.claude.com/docs/en/legal-and-compliance). SDK runs require a key, key helper or supported cloud provider. People can still use their own subscription directly in the unmodified CLI.
- [Google's terms](https://antigravity.google/terms/) allow the unmodified agent runtime behind a client. Do not pool accounts or turn the agent into a raw model proxy. A temporary Windows configuration directory can still see a Google account through the host's shared sign-in.
- Existing retired credentials are preserved so their owners can remove them or reconnect. No fallback to a different account is performed for a pinned model.
- Vendor terms can change. Interface conformance alone cannot guarantee uninterrupted account access.

## Repeatable checks

From `packages/server`, set `REDCODE_CODEX_CLI`, `REDCODE_TEST_CODEX_EXECUTABLE`, `REDCODE_AGY_CLI` and `REDCODE_CLAUDE_CLI` to the official binaries before running the following tests. The two Codex variables point to the same executable.

```powershell
bun test --isolate test/agent-cli-contract.test.ts test/claude-cli-contract.test.ts test/codex-effort-native.test.ts
bun test --isolate test/harness.test.ts test/antigravity.test.ts --timeout 60000
```

The handshake test does not initiate sign-in. The Claude and Codex execution tests use a local model stub.
In Windows validation, Codex 0.172.0 reported 11 models with its temporary profile. Claude Code 2.1.335
rejected SDK launch without an eligible billing method. Antigravity 1.5.32 reported 20 models and four
usage windows for the account already recognized by Google. Catalog counts are observations, not test constants.
No live inference was required for these provider checks.
