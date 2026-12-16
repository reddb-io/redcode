// Run from an idle Windows desktop. All reports exclude the common service and the test driver.
import path from "node:path"
import os from "node:os"
import { root } from "./product"
import { withDesktopFixture, relay, type Fixture } from "./fixture"

type Engine = "Rune" | "GPUI"
class IncompleteSample extends Error {}
const pilot = process.argv.includes("--pilot")
// Both clients fetch the full transcript without scrolling at this length.
const messageCount = 20
const engines: Engine[] = pilot ? ["Rune", "GPUI"] : ["Rune", "GPUI", "GPUI", "Rune", "GPUI", "Rune", "Rune", "GPUI"]
const settle = pilot ? 2 : 8
const seconds = pilot ? 3 : 20
const output = path.join(root, "target", pilot ? "desktop-pilot.json" : "desktop-comparison.json")
const median = (list: number[]) => {
  const a = list.toSorted((x, y) => x - y)
  return (a[Math.floor(a.length / 2)] + a[Math.floor((a.length - 1) / 2)]) / 2
}
type Sample = {
  at: number
  cpu: number
  resident: number
  privateBytes: number
  machineBusy: number
  machineTotal: number
}
async function measure(f: Fixture, engine: Engine, round: number, attempt: number) {
  const messages = new Set<string>()
  const routes = new Set<string>()
  const gateway = relay(
    f,
    async () => undefined,
    async (name, response) => {
      routes.add(name)
      if (name === "/api/session/" + f.id + "/message" && response.ok) {
        const { data } = await response.clone().json()
        for (const m of data) if (m.id) messages.add(m.id)
        if (pilot) console.log(engine, "received", messages.size, "distinct messages")
      }
    },
  )
  const url = "http://127.0.0.1:" + gateway.port
  const env = await f.client("client-" + round + "-" + attempt, url)
  const args =
    engine === "Rune"
      ? [f.rune, "--live", "--server", url, "--session", f.id]
      : [f.gpui, "--url", url, "redcode://session/" + f.id]
  const proc = Bun.spawn(args, { cwd: f.cwd, env, stdout: "ignore", stderr: "ignore" })
  try {
    const deadline = Date.now() + 90_000
    while (messages.size !== messageCount) {
      if (proc.exitCode !== null || Date.now() > deadline)
        throw new Error(engine + " received " + messages.size + " messages. Routes: " + [...routes].join(", "))
      await Bun.sleep(100)
    }
    const sampler = Bun.spawn(
      [
        "pwsh.exe",
        "-NoProfile",
        "-NonInteractive",
        "-File",
        path.join(import.meta.dir, "measure.ps1"),
        String(proc.pid),
        String(seconds),
        String(settle),
      ],
      { stdout: "pipe", stderr: "inherit", timeout: 120000 },
    )
    const text = await new Response(sampler.stdout).text()
    if (await sampler.exited) throw new Error("Could not sample " + engine)
    const result = JSON.parse(text)
    const stable: Sample[] = result.samples.filter((r: Sample) => r.at >= settle)
    if (stable.length < seconds) throw new IncompleteSample("Insufficient samples")
    const first = stable[0],
      last = stable[stable.length - 1]
    const duration = last.at - first.at
    if (duration < seconds - 1.5) throw new IncompleteSample("Insufficient time")
    const summary = {
      engine,
      round,
      duration,
      messages: messages.size,
      cpuPercent: (100 * (last.cpu - first.cpu)) / duration / result.cores,
      cpuSeconds: last.cpu - first.cpu,
      residentMiB: median(stable.map((r) => r.resident)) / 1048576,
      privateMiB: median(stable.map((r) => r.privateBytes)) / 1048576,
      peakMiB: Math.max(...stable.map((r) => r.resident)) / 1048576,
      hostCpuPercent: (100 * (last.machineBusy - first.machineBusy)) / (last.machineTotal - first.machineTotal),
    }
    console.log(JSON.stringify(summary))
    return { summary, ...result }
  } finally {
    if (proc.exitCode === null) proc.kill()
    await proc.exited
    await gateway.stop(true)
    await Bun.sleep(1000)
  }
}

await withDesktopFixture(async (f) => {
  const results: Awaited<ReturnType<typeof measure>>[] = []
  const discarded: { engine: Engine; round: number; reason: string }[] = []
  const system = {
    processor: os.cpus()[0].model,
    os: os.release(),
    ram: os.totalmem(),
    messages: messageCount,
    settle,
    seconds,
    started: new Date().toISOString(),
  }
  for (const engine of engines) {
    const round = results.length + 1
    for (let attempt = 1; ; attempt++) {
      try {
        results.push(await measure(f, engine, round, attempt))
        break
      } catch (err) {
        if (!(err instanceof IncompleteSample) || attempt >= 3) throw err
        discarded.push({ engine, round, reason: err.message })
        console.warn("Repeating incomplete sample", discarded.at(-1))
      }
    }
    await Bun.write(output, JSON.stringify({ system, results, discarded }, null, 2))
  }
  if (new Set(results.map((r) => r.dpi)).size !== 1) throw new Error("DPI mismatch")
  for (const engine of ["Rune", "GPUI"]) {
    const runs = results.filter((r) => r.summary.engine === engine)
    console.log(
      engine,
      Object.fromEntries(
        ["residentMiB", "privateMiB", "peakMiB", "cpuPercent", "hostCpuPercent"].map((k) => [
          k,
          median(runs.map((r) => r.summary[k])),
        ]),
      ),
    )
  }
}, messageCount)
