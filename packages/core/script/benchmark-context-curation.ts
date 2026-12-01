import { tool, user } from "../test/intelligence/fixtures"

const [scenario, repetitionsArg, baseline] = process.argv.slice(2)
const repetitions = Number(repetitionsArg)
if (
  (scenario !== "older" && scenario !== "ineligible" && scenario !== "short") ||
  !Number.isSafeInteger(repetitions) ||
  repetitions < 1
)
  throw new Error("Pass older, ineligible or short, repetitions, and optionally the baseline source")

let loaded = false
Bun.plugin({
  name: "context-curation-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]session[/\\]context-curation\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { candidates } = await import("../src/session/context-curation")
if (!loaded) throw new Error("The comparison source was not loaded")

const longOutput = "Resultado concluído 🧪\n".repeat(2_000)
const older = Array.from({ length: scenario === "short" ? 0 : 72 }, (_, index) =>
  tool(`msg_result_${index}`, scenario === "ineligible" ? "edit" : "read", {}, { output: longOutput + index }),
)
const small = Array.from({ length: scenario === "short" ? 8 : scenario === "older" ? 16 : 0 }, (_, index) =>
  tool(`msg_short_${index}`, "read", { path: "src/index.ts" }),
)
const protectedMessages = [user("msg_previous"), tool("msg_protected", "read", {}), user("msg_latest")]
const messages = [user("msg_initial"), ...older, ...small, ...protectedMessages]
const warmup = [user("msg_initial"), ...small.slice(0, 4), ...protectedMessages]
for (let index = 0; index < 10; index++) candidates(warmup)
Bun.gc(true)
const cpu = process.cpuUsage()
const start = performance.now()
let result: ReturnType<typeof candidates> = []
for (let index = 0; index < repetitions; index++) result = candidates(messages)
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
const ids = result.map((message) => message.id).join(",")
if (ids !== small.slice(-12).map((message) => message.id).join(",")) throw new Error("Curation candidate order changed")
console.log(
  JSON.stringify({
    scenario,
    variant: baseline ? "baseline" : "candidate",
    repetitions,
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss: process.resourceUsage().maxRSS * 1_024,
    ids,
  }),
)
