import { LLMEvent } from "@opencode/ai"
import { Schema } from "effect"
import { LoopGuard } from "../src/session/loop-guard"
import { SessionMessage } from "../src/session/message"

const [scenario, repetitionsArg, baseline] = process.argv.slice(2)
const repetitions = Number(repetitionsArg)
if (
  (scenario !== "mixed" && scenario !== "repeat" && scenario !== "short") ||
  !Number.isSafeInteger(repetitions) ||
  repetitions < 1
)
  throw new Error("Pass mixed, repeat or short, repetitions, and optionally the baseline source")

let loaded = false
Bun.plugin({
  name: "loop-guard-output-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]session[/\\]loop-guard-v2\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { assess } = await import("../src/session/loop-guard-v2")
if (!loaded) throw new Error("The comparison source was not loaded")

const assistant = Schema.decodeUnknownSync(SessionMessage.Assistant)
const user = Schema.decodeUnknownSync(SessionMessage.User)
const settled = (index: number, name: string, input: unknown, content: unknown) =>
  assistant({
    id: `msg_${index}`,
    type: "assistant",
    agent: "build",
    model: { providerID: "test", id: "model" },
    time: { created: index, completed: index },
    content: [
      {
        type: "tool",
        id: `call_${index}`,
        name,
        state: { status: "completed", input, content },
        time: { created: index, completed: index },
      },
    ],
  })

const input = { pattern: "TODO", path: "src" }
const historical = Array.from({ length: 64 }, (_, index) =>
  settled(index + 1, "read", { path: `file-${index}` }, [
    { type: "text", text: `Read file ${index}` },
    ...(scenario === "short"
      ? []
      : [
          {
            type: "file",
            mime: "image/png",
            uri: "data:image/png;base64," + Buffer.alloc(512 * 1024, 65 + (index % 26)).toString(),
          },
        ]),
  ]),
)
const repeated =
  scenario === "repeat"
    ? Array.from({ length: 5 }, (_, index) =>
        settled(65 + index, "grep", input, [
          { type: "text", text: "first match" },
          { type: "text", text: "second match" },
        ]),
      )
    : []
const messages = [
  ...repeated.toReversed(),
  ...historical.toReversed(),
  user({ id: "msg_user", type: "user", text: "Find pending work", time: { created: 0 } }),
]
const next = LLMEvent.toolCall({ id: "call_next", name: "grep", input })
const verify = () => {
  const decision = assess(messages, next, LoopGuard.LIMITS)
  if (scenario === "repeat") {
    if (
      decision.type !== "correct" ||
      decision.streak !== 6 ||
      !decision.message.includes("result: first match\nsecond match")
    )
      throw new Error("Expected the same correction and quoted result")
    return
  }
  if (decision.type !== "ok") throw new Error("Expected the distinct call to pass")
}

for (let index = 0; index < 3; index++) verify()
Bun.gc(true)
const cpu = process.cpuUsage()
const start = performance.now()
for (let index = 0; index < repetitions; index++) verify()
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
console.log(
  JSON.stringify({
    variant: baseline ? "baseline" : "candidate",
    scenario,
    repetitions,
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss: process.resourceUsage().maxRSS * 1_024,
  }),
)
