import { createHash } from "node:crypto"
import type { Part } from "../src/session/stop-loss"

const [fixture, repetitionsArg, baseline] = process.argv.slice(2)
const review = fixture?.startsWith("review-")
const scenario = review ? fixture.slice("review-".length) : fixture
const repetitions = Number(repetitionsArg)
if (
  (scenario !== "ascii" && scenario !== "unicode" && scenario !== "short") ||
  !Number.isSafeInteger(repetitions) ||
  repetitions < 1
)
  throw new Error("Pass ascii, unicode or short (optionally prefixed with review-), repetitions, and baseline source")

let loaded = false
Bun.plugin({
  name: "stop-loss-digest-benchmark",
  setup(build) {
    const filter = review ? /[/\\]intelligence[/\\]subagent-review\.ts$/ : /[/\\]session[/\\]stop-loss\.ts$/
    build.onLoad({ filter }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { digest, DIGEST_CALLS } = review
  ? await import("../src/intelligence/subagent-review")
  : await import("../src/session/stop-loss")
if (!loaded) throw new Error("The comparison source was not loaded")

const count = scenario === "short" ? 8 : review ? 120 : 96
const unit = scenario === "unicode" ? "Validação concluída 🧪.\n" : "Build step complete.\n"
const body = unit.repeat(scenario === "short" ? 1 : Math.floor((50 * 1024 - 32) / Buffer.byteLength(unit)))
const parts = Array.from({ length: count }, (_, index): Part[] => {
  const tool = `build_${index}`
  const output = body + `Result ${index}`
  return [
    { type: "text", text: "Reviewing the build result." },
    {
      type: "tool",
      tool,
      state: {
        status: index % 8 === 0 ? "error" : "completed",
        input: { configuration: "release", targets: ["cli", "desktop"], index },
        ...(index % 8 === 0 ? { error: output } : { output }),
      },
    },
  ]
}).flat()

const warmup = parts.slice(-2)
for (let index = 0; index < 5; index++) digest(warmup)
Bun.gc(true)
let result = digest([])
const cpu = process.cpuUsage()
const start = performance.now()
for (let index = 0; index < repetitions; index++) result = digest(parts)
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
const peakRss = process.resourceUsage().maxRSS * 1_024
const shown = Math.min(count, DIGEST_CALLS)
if (result.total !== count || result.calls.length !== shown || result.omitted !== count - shown)
  throw new Error("The digest did not retain the expected call counts")
console.log(
  JSON.stringify({
    scenario: fixture,
    variant: baseline ? "baseline" : "candidate",
    repetitions,
    count,
    bytesPerOutput: Buffer.byteLength(body),
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss,
    digest: createHash("sha256").update(JSON.stringify(result)).digest("hex"),
  }),
)
