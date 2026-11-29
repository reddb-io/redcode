import { expect, test } from "bun:test"
import { Effect } from "effect"
import { chooseBackgroundQuit, type Choice } from "./background-quit"

test.each([
  { name: "the first local quit", choice: "quit", offered: true, remembered: true, result: "quit" },
  { name: "an ordinary later quit", seen: true, result: "quit" },
  { name: "an external server", local: false, result: "quit" },
  { name: "external server options", local: false, alwaysAsk: true, choice: "quit", offered: false, result: "quit" },
  { name: "cancelling the prompt", choice: "cancel", offered: true, result: "cancel" },
  { name: "an adopted server", owned: false, choice: "stop", offered: false, result: "failed" },
  {
    name: "confirmation from preferences",
    alwaysAsk: true,
    seen: true,
    choice: "stop",
    offered: true,
    stops: 1,
    remembered: true,
    result: "quit",
  },
  { name: "the local stop fails", choice: "stop", offered: true, stops: 1, stopSucceeds: false, result: "failed" },
  {
    name: "system shutdown while the dialog is open",
    choice: "stop",
    offered: true,
    systemQuits: true,
    result: "cancel",
  },
] satisfies {
  name: string
  choice?: Choice
  offered?: boolean
  remembered?: boolean
  result: "quit" | "cancel" | "failed"
  local?: boolean
  alwaysAsk?: boolean
  owned?: boolean
  seen?: boolean
  stops?: number
  stopSucceeds?: boolean
  systemQuits?: boolean
}[])("chooses safe cleanup for $name", async (scenario) => {
  const calls = { offered: undefined as boolean | undefined, stop: 0, remembered: false }
  const result = await Effect.runPromise(
    chooseBackgroundQuit({
      local: scenario.local ?? true,
      alwaysAsk: scenario.alwaysAsk ?? false,
      seen: scenario.seen ?? false,
      interrupted: () => !!scenario.systemQuits && calls.offered !== undefined,
      service: {
        owns: Effect.succeed(scenario.owned ?? true),
        stop: Effect.sync(() => {
          calls.stop++
          return scenario.stopSucceeds ?? true
        }),
      },
      choose: (owned) =>
        Effect.sync(() => {
          calls.offered = owned
          return scenario.choice ?? "quit"
        }),
      remember: () => {
        calls.remembered = true
      },
    }),
  )
  expect(result).toBe(scenario.result)
  expect(calls).toEqual({
    offered: scenario.offered,
    stop: scenario.stops ?? 0,
    remembered: scenario.remembered ?? false,
  })
})
