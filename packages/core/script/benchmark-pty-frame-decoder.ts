const [sizeArg, chunkArg, framesArg, repetitionsArg, baseline] = process.argv.slice(2)
const size = Number(sizeArg)
const chunkSize = Number(chunkArg)
const frames = Number(framesArg)
const repetitions = Number(repetitionsArg)
if ([size, chunkSize, frames, repetitions].some((value) => !Number.isSafeInteger(value) || value < 1))
  throw new Error("Pass frame size, chunk size, frames, repetitions and optionally the baseline source path")

let loaded = false
Bun.plugin({
  name: "benchmark-pty-frame-decoder",
  setup(build) {
    build.onLoad({ filter: /[/\\]persistent-pty[/\\]daemon\.ts$/ }, async ({ path }) => {
      const contents = await Bun.file(baseline ?? path).text()
      loaded = true
      return { contents, loader: "ts" }
    })
  },
})
const { decodeFrames } = await import("../src/persistent-pty/daemon.js")
if (!loaded) throw new Error("The selected decoder was not loaded")

const wire = Buffer.alloc((size + 4) * frames)
for (let offset = 0, sequence = 0; offset < wire.length; offset += size + 4, sequence++) {
  wire.writeUInt32BE(size, offset)
  wire.fill(sequence & 255, offset + 4, offset + size + 4)
}
const fragments = Array.from({ length: Math.ceil(wire.length / chunkSize) }, (_, index) =>
  wire.subarray(index * chunkSize, (index + 1) * chunkSize),
)
async function* read(chunks: readonly Buffer[]) {
  yield* chunks
}

for await (const frame of decodeFrames(read([Buffer.from([0, 0, 0, 1, 42])]))) {
  if (frame[0] !== 42) throw new Error("Warmup frame differs")
}
Bun.gc(true)
const rssBefore = process.memoryUsage.rss()
const cpuBefore = process.cpuUsage()
const start = performance.now()
for (let run = 0; run < repetitions; run++) {
  let sequence = 0
  for await (const frame of decodeFrames(read(fragments))) {
    const start = sequence * (size + 4) + 4
    if (!frame.equals(wire.subarray(start, start + size))) throw new Error("Decoded frame differs")
    sequence++
  }
  if (sequence !== frames) throw new Error("Frame count differs")
}
const wallMs = performance.now() - start
const cpu = process.cpuUsage(cpuBefore)
console.log(
  JSON.stringify({
    size,
    chunkSize,
    frames,
    repetitions,
    variant: baseline ? "baseline" : "candidate",
    bun: Bun.version,
    platform: process.platform,
    rssBefore,
    peakRss: process.resourceUsage().maxRSS * 1024,
    cpuMs: (cpu.user + cpu.system) / 1000,
    wallMs,
  }),
)
