import { Token } from "../src/util/token"

const [mode, repetitionsArg, baseline] = process.argv.slice(2)
const repetitions = Number(repetitionsArg)
if ((mode !== "ascii" && mode !== "unicode") || !Number.isSafeInteger(repetitions) || repetitions < 1)
  throw new Error("Pass ascii or unicode, repetitions, and optionally the baseline source")

let loaded = false
Bun.plugin({
  name: "compaction-elision-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]session[/\\]compaction\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { elideMiddle } = await import("../src/session/compaction")
if (!loaded) throw new Error("The comparison source was not loaded")

const budget = 8_000
const head = (mode === "ascii" ? "A" : "字").repeat(budget * 2)
const tail = (mode === "ascii" ? "Z" : "🧪").repeat(budget * 2)
const body = mode === "ascii" ? "x".repeat(2 * 1024 * 1024) : "界😀é\n".repeat(256 * 1024)
const input = [head, body, tail].join("")
const expected = `${head}\n[middle elided: ${Token.estimate(body)} tokens]\n${tail}`
const run = () => {
  if (elideMiddle(input, budget) !== expected) throw new Error("Elision changed text or token estimate")
}
for (let index = 0; index < 3; index++) run()
Bun.gc(true)
const cpu = process.cpuUsage()
const start = performance.now()
for (let index = 0; index < repetitions; index++) run()
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
console.log(
  JSON.stringify({
    variant: baseline ? "baseline" : "candidate",
    mode,
    repetitions,
    inputBytes: Buffer.byteLength(input),
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss: process.resourceUsage().maxRSS * 1_024,
  }),
)
