import { createHash } from "node:crypto"
import { closeSync, mkdirSync, openSync, writeSync } from "node:fs"
import path from "node:path"
import { Effect } from "effect"
import { ClaudeCodeStore } from "../test/fixture/claude-code-store"

const [mode, scenario, directory, repetitionsArg, baseline] = process.argv.slice(2)
if ((mode !== "prepare" && mode !== "measure") || (scenario !== "large" && scenario !== "small") || !directory)
  throw new Error("Pass prepare or measure, large or small, fixture directory, repetitions, and optional baseline")

const ref = "e66105b7-150a-44f5-a670-e7ddc644a841"
const root = path.join(directory, scenario)
const project = path.join(root, "projects", "workspace")
const file = path.join(project, `${ref}.jsonl`)

if (mode === "prepare") {
  mkdirSync(project, { recursive: true })
  const fixture = ClaudeCodeStore.transcript(ref, directory)
  const output = openSync(file, "w")
  const count = scenario === "large" ? 48 : 4
  const raw = "Build output: compilação concluída ✅\n".repeat(scenario === "large" ? 16_384 : 6)
  try {
    writeSync(output, "\ufeff" + JSON.stringify(fixture.user("prompt", null, 0, "Review build output")) + "\r\n")
    for (let index = 0; index < count; index++) {
      const id = `build_${index}`
      const parent = index === 0 ? "prompt" : `result_${index - 1}`
      writeSync(
        output,
        JSON.stringify(
          fixture.assistant(id, parent, index * 2 + 1, {
            id,
            block: { type: "tool_use", id, name: "Bash", input: { command: "build" } },
          }),
        ) + "\r\n",
      )
      writeSync(
        output,
        JSON.stringify(
          fixture.result(`result_${index}`, id, index * 2 + 2, id, "Build complete ✅", {
            toolUseResult: { stdout: raw, stderr: "", interrupted: false },
          }),
        ) + "\r\n",
      )
    }
    writeSync(output, "\r\n{invalid record}\r\n")
    writeSync(
      output,
      JSON.stringify(
        fixture.assistant("final", `result_${count - 1}`, count * 2 + 1, {
          id: "final",
          block: { type: "text", text: "Build complete. Revisão final 🧪" },
        }),
      ),
    )
  } finally {
    closeSync(output)
  }
} else {
  const repetitions = Number(repetitionsArg)
  if (!Number.isSafeInteger(repetitions) || repetitions < 1) throw new Error("Pass a positive number of repetitions")
  let loaded = false
  Bun.plugin({
    name: "claude-import-jsonl-benchmark",
    setup(build) {
      build.onLoad({ filter: /[/\\]session[/\\]import[/\\]claude-code\.ts$/ }, async ({ path }) => {
        loaded = true
        return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
      })
    },
  })
  const { adapter } = await import("../src/session/import/claude-code")
  if (!loaded) throw new Error("The comparison source was not loaded")
  const load = adapter({ directories: [root] }).load(ref)
  const inputBytes = Bun.file(file).size
  let result = await Effect.runPromise(load)
  Bun.gc(true)
  const cpu = process.cpuUsage()
  const start = performance.now()
  for (let index = 0; index < repetitions; index++) result = await Effect.runPromise(load)
  const elapsedMs = performance.now() - start
  const used = process.cpuUsage(cpu)
  const peakRss = process.resourceUsage().maxRSS * 1_024
  console.log(
    JSON.stringify({
      scenario,
      variant: baseline ? "baseline" : "candidate",
      inputBytes,
      repetitions,
      elapsedMs,
      cpuMs: (used.user + used.system) / 1_000,
      peakRss,
      digest: createHash("sha256").update(JSON.stringify(result)).digest("hex"),
    }),
  )
}
