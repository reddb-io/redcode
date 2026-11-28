import { Effect } from "effect"

export type Background = { readonly owns: Effect.Effect<boolean>; readonly stop: Effect.Effect<boolean> }
export type Choice = "quit" | "stop" | "cancel"

export const chooseBackgroundQuit = Effect.fn("Desktop.chooseBackgroundQuit")(function* (input: {
  readonly local: boolean
  readonly alwaysAsk: boolean
  readonly seen: boolean
  readonly interrupted: () => boolean
  readonly service?: Background
  readonly choose: (owned: boolean) => Effect.Effect<Choice>
  readonly remember: () => void
}) {
  if (!input.alwaysAsk && (!input.local || input.seen)) return "quit" as const
  const owned = input.local && input.service ? yield* input.service.owns : false
  if (input.interrupted()) return "cancel" as const
  const choice = yield* input.choose(owned)
  if (input.interrupted() || choice === "cancel") return "cancel" as const
  if (choice === "stop" && (!owned || !input.service || !(yield* input.service.stop))) return "failed" as const
  if (input.local) yield* Effect.sync(input.remember)
  return "quit" as const
})
