import { createHash } from "node:crypto"
import { Effect } from "effect"
import type { Tool } from "../src/tool"
import { tmpdir } from "../test/fixture/tmpdir"

const [scenario, repetitionsArg, baseline] = process.argv.slice(2)
const repetitions = Number(repetitionsArg)
if (
  (scenario !== "ascii" && scenario !== "unicode" && scenario !== "short") ||
  !Number.isSafeInteger(repetitions) ||
  repetitions < 1
)
  throw new Error("Pass ascii, unicode or short, repetitions, and optionally the baseline source")

let loaded = false
Bun.plugin({
  name: "tool-output-preview-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]src[/\\]tool-output\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { ToolOutput } = await import("../src/tool-output")
if (!loaded) throw new Error("The comparison source was not loaded")
const { AppNodeBuilder } = await import("../src/effect/app-node-builder")
const { Global } = await import("@opencode/util/global")

const body =
  scenario === "ascii"
    ? "ok\n".repeat(2_500_000)
    : scenario === "unicode"
      ? "✓ concluído 🧪 — validação\n".repeat(300_000)
      : "ok\n".repeat(16)
const fixture: Tool.NormalizedResult = {
  content: [
    { type: "text", text: "pipeline" },
    { type: "file", uri: "file:///report.png", mime: "image/png" },
    { type: "text", text: body },
  ],
}
const expected = "pipeline\n" + body
const hash = (text: string | Uint8Array) => createHash("sha256").update(text).digest("hex")
await using dir = await tmpdir("rc-output-bench-")
const layer = AppNodeBuilder.build(ToolOutput.node, [Global.node.replace(Global.layerWith({ data: dir.path }))])
const { result, elapsedMs, cpuMs, peakRss } = await Effect.runPromise(
  Effect.gen(function* () {
    const output = yield* ToolOutput.Service
    const warmup: Tool.NormalizedResult = { content: [{ type: "text", text: "warmup\nfinished\n" }] }
    for (let index = 0; index < 30; index++) yield* output.truncate(warmup)
    Bun.gc(true)
    let result = fixture
    const cpu = process.cpuUsage()
    const start = performance.now()
    for (let index = 0; index < repetitions; index++) result = yield* output.truncate(fixture)
    const elapsedMs = performance.now() - start
    const used = process.cpuUsage(cpu)
    return {
      result,
      elapsedMs,
      cpuMs: (used.user + used.system) / 1_000,
      peakRss: process.resourceUsage().maxRSS * 1_024,
    }
  }).pipe(Effect.provide(layer)),
)
const outputPath = result.metadata?.outputPath
let archiveDigest: string | undefined
if (scenario !== "short") {
  if (typeof outputPath !== "string" || result.metadata?.truncated !== true) throw new Error("Missing archived output")
  archiveDigest = hash(await Bun.file(outputPath).bytes())
  if (archiveDigest !== hash(expected)) throw new Error("Archived output bytes changed")
} else if (result.metadata?.truncated !== false) throw new Error("Control output was truncated")
const preview = result.content.map((item) =>
  item.type === "text" && typeof outputPath === "string"
    ? { ...item, text: item.text.replace(outputPath, "<archive>") }
    : item,
)
console.log(
  JSON.stringify({
    scenario,
    variant: baseline ? "baseline" : "candidate",
    repetitions,
    inputBytes: Buffer.byteLength(expected),
    elapsedMs,
    cpuMs,
    peakRss,
    archiveDigest,
    digest: hash(JSON.stringify(preview)),
  }),
)
