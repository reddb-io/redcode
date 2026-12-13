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
    if (preference && (input.native || input.electron || input.path || input.refresh))
      return yield* Effect.fail(new Error("Use --default native or --default electron on its own."))
    const engine =
      preference ??
      (yield* Effect.try({
        try: () => DesktopApp.engine(input, process.env, saved.engine),
        catch: (cause) => cause,
      }))
    const native =
      engine === "native"
        ? yield* Effect.try({ try: () => DesktopApp.native(options), catch: (cause) => cause })
        : undefined
    const missing =
      "Native Rust Desktop (Beta) is missing. Install a full Windows x64 archive or set REDCODE_DESKTOP_NATIVE_APP."
    if (preference) {
      if (preference === "native" && !native) return yield* Effect.fail(new Error(missing))
      yield* fs.makeDirectory(path.dirname(file), { recursive: true })
      yield* fs.writeFileString(file, JSON.stringify({ ...saved.fields, engine: preference }, null, 2))
      process.stdout.write(`Default desktop: ${preference}` + EOL)
      return
    }
    // A beta launch must not run Electron's installer or change its CLI pointer.
    if (native) {
      if (input.path || input.refresh) {
        process.stdout.write((input.path ? native.app : `Redcode Desktop is ready: ${native.app}`) + EOL)
        return
      }
      const failure = yield* Effect.tryPromise({
        try: async () =>
          DesktopApp.launch(native, {
            cli: originalCli,
            env: await DesktopApp.environment(process.env, target),
            log: path.join(global.log, "desktop-native-launch.log"),
          }),
        catch: (cause) => cause,
      }).pipe(Effect.match({ onSuccess: () => undefined, onFailure: (cause) => String(cause) }))
      if (failure === undefined) return
      log.warn(`Native Rust Desktop (Beta) failed to start. Falling back to Electron. ${failure}`)
    } else if (engine === "native") {
      if (input.native && (input.path || input.refresh)) return yield* Effect.fail(new Error(missing))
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
