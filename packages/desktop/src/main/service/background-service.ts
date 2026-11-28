import { execFile } from "node:child_process"
import { randomUUID } from "node:crypto"
import { promisify } from "node:util"
import { app } from "electron"
import { Context, Effect, FileSystem, Layer, Path, Semaphore } from "effect"
import { ApplicationLifecycle } from "../lifecycle"
import { BackgroundServiceState } from "./background-service-state"
import { DesktopCli } from "./desktop-cli"
import { SidecarCredentials } from "./sidecar-credentials"
import { serviceRegistrationFile } from "./registration"
import { sidecarProbe } from "./sidecar-probe"

const execFileAsync = promisify(execFile)

export * as BackgroundService from "./background-service"

export interface Interface {
  readonly connection: Effect.Effect<SidecarCredentials.Data>
  readonly reconnect: Effect.Effect<SidecarCredentials.Data>
}

export class Service extends Context.Service<Service, Interface>()("opencode/desktop/BackgroundService") {}

export const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const lifecycle = yield* ApplicationLifecycle.Service
    const context = yield* Effect.context<FileSystem.FileSystem | Path.Path | DesktopCli.Service>()
    const lock = yield* Semaphore.make(1)
    const startID = randomUUID()
    const state = { exiting: false }
    const file = serviceRegistrationFile()
    const owns = Effect.gen(function* () {
      if (process.env.REDCODE_DESKTOP_SERVER_URL) return false
      const { Service } = yield* Effect.promise(() => import("@opencode/client/effect/service"))
      return yield* Service.owns(file, startID)
    })
    lifecycle.watchBackground({
      owns: owns.pipe(Effect.provide(context)),
      stop: Effect.suspend(() => {
        state.exiting = true
        return Effect.gen(function* () {
          if (!(yield* owns)) return false
          const { Service } = yield* Effect.promise(() => import("@opencode/client/effect/service"))
          yield* Service.stop({ file, instanceID: startID })
          return !(yield* owns)
        }).pipe(
          lock.withPermit,
          Effect.provide(context),
          Effect.timeout("12 seconds"),
          Effect.catch((error) =>
            Effect.logWarning("Could not stop the desktop-owned background service", { error }).pipe(Effect.as(false)),
          ),
          Effect.tap((stopped) =>
            Effect.sync(() => {
              state.exiting = stopped
            }),
          ),
        )
      }),
    })
    const connectUnlessExiting = (mode: "initial" | "reconnect") =>
      Effect.suspend(() =>
        state.exiting ? Effect.die(new Error("Desktop is quitting")) : connect(mode, startID),
      ).pipe(lock.withPermit, Effect.provide(context))

    return Service.of(
      yield* BackgroundServiceState.make({
        initial: connectUnlessExiting("initial"),
        reconnect: connectUnlessExiting("reconnect").pipe(Effect.orDie),
      }),
    )
  }),
)

const connect = Effect.fn("BackgroundService.connect")(function* (mode: "initial" | "reconnect", startID: string) {
  const override = process.env.REDCODE_DESKTOP_SERVER_URL

  if (override) {
    const url = new URL(override)
    yield* Effect.logInfo("background service override in use", endpoint(url.origin))
    const ready = {
      url: url.origin,
      password: process.env.REDCODE_DESKTOP_SERVER_PASSWORD ?? null,
    } satisfies SidecarCredentials.Data
    SidecarCredentials.set(ready)

    return ready
  }

  yield* Effect.logInfo("starting background service", { mode })
  const desktopCli = yield* DesktopCli.Service
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const runFork = Effect.runForkWith(yield* Effect.context<FileSystem.FileSystem | Path.Path>())
  const cli = yield* desktopCli.resolve
  const file = serviceRegistrationFile()
  const client = yield* Effect.promise(() => import("@opencode/client/service"))

  // A service the entry module already found is adopted at once. Otherwise `redcode service start` starts
  // (or joins) the service, so the CLI's own channel, configuration and environment rules apply exactly as
  // they do for the terminal client; the registration then supplies the private credential.
  const early = mode === "initial" ? yield* Effect.promise(sidecarProbe) : undefined
  const service =
    early ??
    (yield* Effect.gen(function* () {
      yield* startService(cli.command, startID)

      return yield* Effect.promise(() => client.Service.discover({ file }))
    }))

  if (!service) throw new Error(`Redcode background service did not register in ${file}`)
  if (service.auth?.type !== "basic") throw new Error("Redcode background service did not provide authentication")
  const url = new URL(service.url)

  if (url.hostname === "0.0.0.0") url.hostname = "127.0.0.1"
  yield* Effect.logInfo("background service ready", { version: cli.version, probed: !!early, ...endpoint(url.origin) })

  // Desktop releases before the unified Redcode release staged a copy of their bundled CLI in userData/cli. The
  // app now runs its installation's CLI, so the stages are left over; Windows keeps an executable that has not
  // exited yet, and a failed removal is retried on the next launch.
  if (mode === "initial" && app.isPackaged)
    runFork(
      fs
        .remove(path.join(app.getPath("userData"), "cli"), { recursive: true, force: true })
        .pipe(Effect.catch((error) => Effect.logError("failed to clean staged CLIs", { error }))),
    )
  const ready = { url: url.origin, password: service.auth.password } satisfies SidecarCredentials.Data
  SidecarCredentials.set(ready)

  return ready
})

const startService = Effect.fn("BackgroundService.start")(function* (command: readonly string[], startID: string) {
  const [binary, ...args] = command

  if (!binary) return yield* Effect.die(new Error("Missing CLI command"))
  yield* Effect.logInfo("CLI command started", { binary, args: [...args, "service", "start"] })
  const result = yield* Effect.tryPromise(() =>
    execFileAsync(binary, [...args, "service", "start"], {
      windowsHide: true,
      timeout: 60_000,
      env: { ...process.env, REDCODE_MANAGED_SERVICE_START_ID: startID },
    }),
  ).pipe(
    Effect.tapError((error) =>
      Effect.logError("CLI command failed", { args: ["service", "start"], error: error.cause }),
    ),
    Effect.orDie,
  )
  yield* Effect.logInfo("CLI command completed", { stdout: result.stdout.trim() })
})

function endpoint(url: string | undefined) {
  if (!url || !URL.canParse(url)) return {}
  const parsed = new URL(url)

  return { url, hostname: parsed.hostname, port: parsed.port }
}
