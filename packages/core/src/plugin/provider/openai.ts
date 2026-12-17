import { define } from "@opencode/plugin/effect/plugin"
import type { SessionRequest } from "@opencode/plugin/effect/session"
import { Effect } from "effect"
import { Provider } from "../../provider.js"
import type { PluginInternal } from "../internal.js"

// Codex CLI owns its own sign-in. Only the separate ChatGPT plugin registers
// an OAuth flow for the public Responses API.
export const OpenAIPlugin = define({
  id: "opencode.provider.openai",
  effect: Effect.fn(function* (ctx) {
    yield* ctx.provider.transform((providers) => {
      if (!providers.get(Provider.ID.openai)) return
      providers.update(Provider.ID.openai, (provider) => {
        provider.settings = Provider.mergeOverlay(provider.settings, {
          transport: provider.settings?.transport ?? "websocket",
        })
      })
    })
    // The ChatGPT backend rejects a requested output limit, and OpenAI counts one against rate limits.
    const omitOutputLimit = (evt: SessionRequest) =>
      Effect.sync(() => {
        delete evt.options.maxTokens
      })
    for (const name of ["context", "compaction"] as const)
      yield* ctx.session.hook(name, omitOutputLimit, { providerID: Provider.ID.openai })
  }),
} satisfies PluginInternal.InternalPlugin)
