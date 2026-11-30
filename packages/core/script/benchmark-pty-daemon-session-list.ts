import { readdir } from "node:fs/promises"
import net from "node:net"
import path from "node:path"
import { binaryPath } from "@opencode-ai/pty"
import { Event } from "@opencode/schema/event"
import { Session } from "@opencode/schema/session"
import { Global } from "@opencode/util/global"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Effect, Layer } from "effect"
import { tmpdir } from "../test/fixture/tmpdir"
import { tempGlobalLayer } from "../test/fixture/global"

const [mode, countArg, repetitionsArg, daemon = "packaged", baselineSource] = process.argv.slice(2)
const executable = daemon === "packaged" ? binaryPath : daemon
const count = Number(countArg)
const repetitions = Number(repetitionsArg)
if (
  process.platform !== "win32" ||
  !["scoped", "empty", "all"].includes(mode ?? "") ||
  ![count, repetitions].every((n) => Number.isSafeInteger(n) && n > 0) ||
  !executable
)
  throw new Error(
    "Pass mode (scoped, empty or all), terminal count, repetitions, and optionally daemon and baseline Core source paths",
  )

let loaded = false
if (baselineSource) {
  Bun.plugin({
    name: "benchmark-pty-daemon-session-list",
    setup(build) {
      build.onLoad({ filter: /[/\\]persistent-pty[/\\]index\.ts$/ }, async () => {
        loaded = true
        return { contents: await Bun.file(baselineSource).text(), loader: "ts" }
      })
    },
  })
}
const { PersistentPty } = await import("../src/persistent-pty/index.js")
if (baselineSource && !loaded) throw new Error("The baseline Core source was not loaded")
const { decodeFrames } = await import("../src/persistent-pty/daemon.js")
const { Bus } = await import("../src/bus.js")

const stats = (pid: number) => {
  const result = Bun.spawnSync([
    "powershell.exe",
    "-NoProfile",
    "-Command",
    `$p=Get-Process -Id ${pid} -ErrorAction Stop; @{cpuMs=$p.TotalProcessorTime.TotalMilliseconds;peakRss=$p.PeakWorkingSet64}|ConvertTo-Json -Compress`,
  ])
  if (result.exitCode !== 0) throw new Error("Unable to sample the daemon process")
  return JSON.parse(result.stdout.toString()) as { cpuMs: number; peakRss: number }
}

const measureFrame = async (registration: { socket: string; token: string }, request: object) => {
  const body = Buffer.from(JSON.stringify({ token: registration.token, request }))
  const frame = Buffer.allocUnsafe(4 + body.length)
  frame.writeUInt32BE(body.length)
  body.copy(frame, 4)
  const socket = net.createConnection(registration.socket)
  try {
    socket.write(frame)
    for await (const response of decodeFrames(socket)) {
      const result = JSON.parse(response.toString())
      if (result.type !== "terminals") throw new Error("Daemon did not accept the list request")
      return { bytes: 4 + response.length, count: result.terminals.length as number }
    }
    throw new Error("Daemon closed before replying")
  } finally {
    socket.destroy()
  }
}

await using tmp = await tmpdir("redcode-pty-session-list-")
process.env.OPENCODE_PTY_RUNTIME_DIR = tmp.path
process.env.OPENCODE_PTY_BIN = path.resolve(executable)
const layer = LayerNode.compile(PersistentPty.configured(), {
  replacements: [
    Bus.node.replace(
      Layer.mock(Bus.Service, {
        publish: (definition, data) =>
          Effect.succeed({ id: Event.ID.create(), type: definition.type, created: Date.now(), data } as Event.Payload<
            typeof definition
          >),
      }),
    ),
    Global.node.replace(tempGlobalLayer),
  ],
})

await Effect.runPromise(
  Effect.gen(function* () {
    const pty = yield* PersistentPty.Service
    yield* Effect.addFinalizer(() => pty.shutdown().pipe(Effect.ignore))
    const session = Session.ID.make("ses_filter_bench")
    const other = Session.ID.make("ses_other_bench")
    const sessionID = mode === "all" ? undefined : mode === "empty" ? Session.ID.make("ses_absent") : session
    const launch = {
      origin: "desktop" as const,
      policyFingerprint: "bench",
      scope: { server: "server", location: "location", project: "project", credential: "fixture" },
    }
    const terminals = []
    for (let index = 0; index < count; index++) {
      terminals.push(
        yield* pty.create(index < 2 ? session : other, {
          command: process.env.ComSpec ?? "C:\\Windows\\System32\\cmd.exe",
          args: ["/d", "/q", "/k", "rem"],
          cwd: tmp.path,
          title: `Windows terminal ${index + 1}`,
          env: {},
          launch,
        }),
      )
    }
    const expected = terminals
      .filter((terminal) => sessionID === undefined || terminal.sessionID === sessionID)
      .map((terminal) => terminal.id)
      .sort((a, b) => Number(a.slice("pty_persistent_".length)) - Number(b.slice("pty_persistent_".length)))

    const directories = yield* Effect.promise(() => readdir(tmp.path))
    if (directories.length !== 1) throw new Error("Expected one isolated daemon runtime directory")
    const registration = yield* Effect.promise(() =>
      Bun.file(path.join(tmp.path, directories[0]!, "service.json")).json(),
    )
    const full = yield* Effect.promise(() => measureFrame(registration, { op: "list" }))
    const scoped = yield* Effect.promise(() =>
      measureFrame(registration, { op: "list", group_id: sessionID ?? session }),
    )
    if (
      full.count !== count ||
      (scoped.count !== (mode === "empty" ? 0 : Math.min(2, count)) && scoped.count !== count)
    )
      throw new Error("Unexpected wire count from the daemon")

    const work = pty.list(sessionID).pipe(
      Effect.tap((rows) =>
        Effect.sync(() => {
          if (
            !Bun.deepEquals(
              rows.map((row) => row.id),
              expected,
            ) ||
            rows.some((row) => !Bun.deepEquals(row.launch, launch))
          )
            throw new Error("The service did not preserve list order or launch metadata")
        }),
      ),
    )
    for (let i = 0; i < 8; i++) yield* work
    Bun.gc(true)
    const before = stats(registration.pid)
    const cpu = process.cpuUsage()
    const start = performance.now()
    for (let i = 0; i < repetitions; i++) yield* work
    const wallMs = performance.now() - start
    const delta = process.cpuUsage(cpu)
    const serverPeakRss = process.resourceUsage().maxRSS * 1024
    const after = stats(registration.pid)
    console.log(
      JSON.stringify({
        mode,
        count,
        repetitions,
        scopedCore: !baselineSource,
        bun: Bun.version,
        responseBytes: !baselineSource && sessionID !== undefined ? scoped.bytes : full.bytes,
        fullBytes: full.bytes,
        fullCount: full.count,
        scopedBytes: scoped.bytes,
        scopedCount: scoped.count,
        serverPeakRss,
        daemonPeakRss: after.peakRss,
        wallMs,
        serverCpuMs: (delta.user + delta.system) / 1000,
        daemonCpuMs: after.cpuMs - before.cpuMs,
      }),
    )
  }).pipe(Effect.scoped, Effect.provide(layer)),
)
