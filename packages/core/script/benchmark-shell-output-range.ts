import { Effect } from "effect"
import path from "node:path"
import { tmpdir } from "../test/fixture/tmpdir"

const [sizeArg, batchArg, parallelArg, baseline] = process.argv.slice(2)
const pageBytes = Number(sizeArg)
const batches = Number(batchArg)
const parallel = Number(parallelArg)
if (
  ![pageBytes, batches, parallel].every((value) => Number.isSafeInteger(value) && value > 0) ||
  pageBytes > 1024 * 1024
)
  throw new Error("Pass page bytes (up to 1 MiB), batches, concurrency, and optionally the previous reader")

let loaded = false
Bun.plugin({
  name: "shell-output-range-benchmark",
  setup(build) {
    build.onLoad({ filter: /[/\\]shell[/\\]output\.ts$/ }, async ({ path }) => {
      loaded = true
      return { contents: await Bun.file(baseline ?? path).text(), loader: "ts" }
    })
  },
})
const { readOutputRange } = await import("../src/shell/output")
if (!loaded) throw new Error("The comparison source was not loaded")

await using dir = await tmpdir("rc-shell-range-")
const file = path.join(dir.path, "output.log")
const data = Buffer.alloc(16 * 1024 * 1024 + 137, "build concluded 🧪\n")
for (let index = 0; index < data.length - 16; index += 64 * 1024) data.writeUInt32LE(index, index)
await Bun.write(file, data)
const offsets = Array.from({ length: 17 }, (_, index) =>
  index === 16 ? data.length - 137 : (index * 711_121) % (data.length - pageBytes),
)
const read = (offset: number) => Effect.runPromise(readOutputRange(file, offset, pageBytes))
for (const offset of offsets) {
  const result = await read(offset)
  if (!result.equals(data.subarray(offset, offset + pageBytes))) throw new Error("Saved output range changed")
}
Bun.gc(true)
const cpu = process.cpuUsage()
const start = performance.now()
let readBytes = 0
for (let batch = 0; batch < batches; batch++) {
  const pages = await Promise.all(
    Array.from({ length: parallel }, (_, index) => read(offsets[(batch + index) % offsets.length]!)),
  )
  for (const bytes of pages) readBytes += bytes.length
}
const elapsedMs = performance.now() - start
const used = process.cpuUsage(cpu)
console.log(
  JSON.stringify({
    variant: baseline ? "baseline" : "candidate",
    pageBytes,
    batches,
    parallel,
    readBytes,
    elapsedMs,
    cpuMs: (used.user + used.system) / 1_000,
    peakRss: process.resourceUsage().maxRSS * 1_024,
  }),
)
