import { confirm, log } from "@clack/prompts"
import { Global } from "@opencode/util/global"
import { Effect, FileSystem, Option } from "effect"
import { stat } from "node:fs/promises"
import { EOL } from "node:os"
import path from "node:path"
import { Commands } from "../commands"
import { Runtime } from "../../framework/runtime"
import { DesktopApp } from "../../services/desktop-app"
import { handlePromptErrors, prompt } from "../../ui/prompt"
import { OPENCODE_VERSION } from "../../version"

export default Runtime.handler(
  Commands.commands.desktop,
  Effect.fn("cli.desktop")(function* (input) {
    const fs = yield* FileSystem.FileSystem
    const global = yield* Global.Service
    const target = DesktopApp.target()
    const originalCli = DesktopApp.cli()
    const options: DesktopApp.Options = {
      env: process.env,
      target,
      executable: originalCli ?? process.execPath,
      source: DesktopApp.checkout(),
    }
    const file = DesktopApp.pointer(global.state)
    const current = yield* fs.readFileString(file).pipe(Effect.orElseSucceed(() => ""))
    const saved = DesktopApp.readPointer(current)
    const preference = Option.getOrUndefined(input.defaultEngine)
    if (preference && (input.rune || input.native || input.electron || input.path || input.refresh))
      return yield* Effect.fail(new Error("Use --default rune, --default native or --default electron on its own."))
    const rune = yield* Effect.try({ try: () => DesktopApp.native(options, "rune"), catch: (cause) => cause })
    const installer = DesktopApp.setup(options)
    const archive = DesktopApp.nativeArchive(options)
    const requested =
      preference ??
      (yield* Effect.try({
        try: () => DesktopApp.engine(input, process.env, saved.engine, !!rune),
        catch: (cause) => cause,
      }))
    // Keep a previous Electron choice intact for older installations.
    const unavailable = archive && requested === "electron" && !process.env.REDCODE_DESKTOP_APP?.trim()
    if (unavailable && (preference || input.electron || process.env.REDCODE_DESKTOP_ENGINE?.trim()))
      return yield* Effect.fail(new Error("This native archive includes Rune and GPUI. Use --rune or --native."))
    const engine = unavailable ? "rune" : requested
    const native =
      engine === "native"
        ? yield* Effect.try({ try: () => DesktopApp.native(options), catch: (cause) => cause })
        : engine === "rune"
          ? rune
          : undefined
    const name = engine === "rune" ? "Rune Desktop" : "Native Rust Desktop (Beta)"
    const missing =
      engine === "rune"
        ? "Rune Desktop is missing. Run bun run build:rune in a checkout or set REDCODE_DESKTOP_RUNE_APP."
        : "Native Rust Desktop (Beta) is missing. Install a full Windows x64 archive or set REDCODE_DESKTOP_NATIVE_APP."
    if (preference) {
      if (preference !== "electron" && !native) return yield* Effect.fail(new Error(missing))
      yield* fs.makeDirectory(path.dirname(file), { recursive: true })
      yield* fs.writeFileString(file, JSON.stringify({ ...saved.fields, engine: preference }, null, 2))
      process.stdout.write(`Default desktop: ${preference}` + EOL)
      return
    }
    if (native) {
      if (input.path) {
        process.stdout.write(native.app + EOL)
        return
      }
      const installed =
        installer && native.source === "archive" && engine !== "electron"
          ? yield* Effect.tryPromise(() => DesktopApp.installNative(options, installer, engine, input.refresh))
          : { located: native, cli: originalCli }
      if (input.refresh) {
        yield* Effect.tryPromise(() => DesktopApp.registerLinux(options, installed.located))
        process.stdout.write(`Redcode Desktop is ready: ${installed.located.app}` + EOL)
        return
      }
      const failure = yield* Effect.tryPromise({
        try: async () =>
          DesktopApp.launch(installed.located, {
            cli: installed.cli,
            env: {
              ...(await DesktopApp.environment(process.env, target)),
              ...(engine === "rune" && options.source && !originalCli && !process.env.REDCODE_DESKTOP_CLI
                ? {
                    REDCODE_DESKTOP_CLI_DEV: path.resolve(options.source, "../cli"),
                    REDCODE_DESKTOP_SERVER_CHANNEL: "local",
                  }
                : {}),
            },
            log: path.join(global.log, "desktop-" + engine + "-launch.log"),
          }),
        catch: (cause) => cause,
      }).pipe(Effect.match({ onSuccess: () => undefined, onFailure: (cause) => String(cause) }))
      if (failure === undefined) return
      if (archive || input.rune) return yield* Effect.fail(new Error(failure))
      log.warn(`${name} failed to start. Falling back to Electron. ${failure}`)
    } else if (engine !== "electron") {
      if (archive || input.rune || (input.native && (input.path || input.refresh)))
        return yield* Effect.fail(new Error(missing))
      process.stderr.write(`${missing} Falling back to Electron.` + EOL)
    }
    const original = yield* Effect.try({
      try: () => DesktopApp.locate(options),
      catch: (cause) => cause,
    })
    if (input.path) {
      process.stdout.write(original.app + EOL)
      return
    }
    const { located, cli } = yield* Effect.tryPromise(async () => {
      if (process.platform !== "win32" || !originalCli || original.source !== "archive")
        return { located: original, cli: originalCli }
      const { DesktopWindows } = await import("../../services/desktop-windows")
      log.info("Installing Redcode Desktop for this Windows user...")
      return DesktopWindows.install({
        located: original,
        cli: originalCli,
        version: OPENCODE_VERSION,
        target,
        env: process.env,
      })
    })
    const env = input.refresh
      ? process.env
      : yield* Effect.tryPromise({
          try: () => DesktopApp.environment(process.env, target),
          catch: (cause) => cause,
        })

    // The pointer records the installation the app was last prepared for; a new version or path prepares it again.
    const record = cli
      ? DesktopApp.record({ version: OPENCODE_VERSION, cli, app: located.app, engine: saved.engine })
      : undefined
    if (input.refresh || current !== record)
      yield* Effect.forEach(DesktopApp.preparation(located, target, process.env), (command) =>
        Effect.tryPromise(() => DesktopApp.run(command)).pipe(
          Effect.flatMap((code) =>
            code === 0
              ? Effect.void
              : Effect.fail(new Error(`Could not prepare Redcode Desktop (exit code ${code}): ${command.join(" ")}`)),
          ),
        ),
      )

    const helper = path.join(path.dirname(located.executable), "chrome-sandbox")
    const sandbox = DesktopApp.sandbox(
      located,
      target,
      yield* Effect.promise(() => stat(helper).catch(() => undefined)),
    )
    if (sandbox) yield* fixSandbox(sandbox)

    if (record && current !== record) {
      yield* fs.makeDirectory(path.dirname(file), { recursive: true })
      yield* fs.writeFileString(file, record)
    }
    if (input.refresh) {
      process.stdout.write(`Redcode Desktop is ready: ${located.app}` + EOL)
      return
    }
    yield* Effect.tryPromise({
      try: () => DesktopApp.launch(located, { cli, env, log: path.join(global.log, "desktop-launch.log") }),
      catch: (cause) => cause,
    })
  }, handlePromptErrors),
)

// Electron refuses to start on Linux when its setuid sandbox helper lost root ownership, which unpacking it as a user
// always does. The fix needs root, so it is offered, never run silently.
const fixSandbox = Effect.fnUntraced(function* (sandbox: NonNullable<ReturnType<typeof DesktopApp.sandbox>>) {
  const command = sandbox.commands.map((item) => item.map(quote).join(" ")).join(" && ")
  const explanation = `Redcode Desktop needs its Chromium sandbox helper to be owned by root with the setuid bit: ${sandbox.helper}`
  if (!process.stdin.isTTY || !process.stdout.isTTY)
    return yield* Effect.fail(new Error(`${explanation}. Run:${EOL}  ${command}`))
  log.warn(explanation)
  log.message(`  ${command}`)
  const accepted = yield* prompt(() => confirm({ message: "Run this with sudo now?", initialValue: true }))
  if (!accepted) return yield* Effect.fail(new Error(`Redcode Desktop cannot start until you run:${EOL}  ${command}`))
  yield* Effect.forEach(sandbox.commands, (item) =>
    Effect.tryPromise({ try: () => DesktopApp.run(item), catch: (cause) => cause }).pipe(
      Effect.flatMap((code) =>
        code === 0 ? Effect.void : Effect.fail(new Error(`${item.join(" ")} exited with ${code}`)),
      ),
    ),
  )
})

function quote(value: string) {
  return /^[\w@%+=:,./-]+$/.test(value) ? value : `'${value.replaceAll("'", "'\\''")}'`
}
