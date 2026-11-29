import { mkdir } from "node:fs/promises"
import path from "node:path"
import { Effect } from "effect"
import { HttpClient } from "effect/unstable/http"
import { App } from "@opencode/core/app"
import { Credential } from "@opencode/core/credential"
import { chatGPTProfile, fetchModels, resolveChatGPTAccess } from "@opencode/core/plugin/provider/chatgpt"
import { IntegrationID } from "@opencode/schema/integration-id"
import { createCodexTokenBroker } from "./codex-token"

export const codexChatGPTMethod = "chatgpt-token-sharing"
export const codexChatGPTProvider = "openai_token_sharing"
const prefix = "codex-chatgpt-"
const integrationID = IntegrationID.make("openai")

export function isManagedCodex(id: string | undefined) {
  return !!id && /^codex-chatgpt-[0-9a-f]{64}$/.test(id)
}

export type CodexChatGPTAccount = { id: string; label: string; profile: string }

export type CodexChatGPT = ReturnType<typeof codexChatGPT>

export function codexChatGPT(
  credentials: Credential.Interface,
  app: App.Info,
  http: HttpClient.HttpClient,
  run: <A, E>(effect: Effect.Effect<A, E>) => Promise<A>,
) {
  const accounts = Effect.gen(function* () {
    const saved = (yield* credentials.list(integrationID)).toSorted((a, b) => b.id.localeCompare(a.id))
    const result = new Map<string, { account: CodexChatGPTAccount; saved: Credential.Info }>()
    for (const entry of saved) {
      const profile = chatGPTProfile(entry.value)
      if (!profile || result.has(profile)) continue
      result.set(profile, { account: { id: `${prefix}${profile}`, label: entry.label, profile }, saved: entry })
    }
    return result
  })
  const access = (profile: string) =>
    accounts.pipe(
      Effect.flatMap((current) => {
        const entry = current.get(profile)
        if (!entry) return Effect.fail(new Error("Reconnect the original ChatGPT account to resume this Codex thread."))
        return resolveChatGPTAccess(credentials, entry.saved, profile, app, http)
      }),
    )
  const broker = createCodexTokenBroker((profile) => run(access(profile)))
  return {
    async accounts() {
      return [...(await run(accounts)).values()].map(({ account }) => account)
    },
    access: (profile: string) => run(access(profile)),
    models: (profile: string) =>
      run(
        access(profile).pipe(
          Effect.flatMap((token) => fetchModels(token, app)),
          Effect.provideService(HttpClient.HttpClient, http),
          Effect.map((models) =>
            models.map((model) => ({ id: model.slug, label: model.display_name, recommended: false })),
          ),
        ),
      ),
    async runtime(directory: string, profile: string) {
      const home = path.resolve(directory, "codex-chatgpt", profile)
      await mkdir(home, { recursive: true, mode: 0o700 })
      const ticket = await broker.arguments(profile)
      const executable = path.basename(process.execPath, path.extname(process.execPath)).toLowerCase()
      // Releases invoke the same compiled Redcode binary. A source checkout runs its entry with Bun.
      const args =
        executable === "bun" ? [path.resolve(import.meta.dir, "../../../cli/src/index.ts"), ...ticket] : ticket
      const settings = [
        `model_provider=${JSON.stringify(codexChatGPTProvider)}`,
        `model_providers.${codexChatGPTProvider}={name="ChatGPT plan",base_url="https://api.openai.com/v1",wire_api="responses",requires_openai_auth=false,supports_websockets=false,auth={command=${JSON.stringify(process.execPath)},args=${JSON.stringify(args)},timeout_ms=75000,refresh_interval_ms=60000}}`,
      ]
      return {
        args: settings.flatMap((setting) => ["-c", setting]),
        environment: { CODEX_HOME: home, OPENAI_API_KEY: "", OPENAI_BASE_URL: "", ACCESS_TOKEN: "" },
      }
    },
    close: broker.close,
  }
}
