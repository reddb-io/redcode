export * as DesktopApp from "./desktop-app"

import { execFile, spawn } from "node:child_process"
import { existsSync, realpathSync, statSync } from "node:fs"
import { mkdir, open, writeFile } from "node:fs/promises"
import path from "node:path"
import { promisify } from "node:util"
import { Option, Schema } from "effect"

/**
 * Full archives include desktop-rune/ and desktop-native/ on supported desktop targets.
 * npm, server and musl distributions omit desktop clients.
 */

declare const REDCODE_TARGET: string | undefined

export interface Options {
  readonly env: Readonly<Record<string, string | undefined>>
  /** Release platform, as redcode's build names it: linux-x64, linux-x64-baseline-musl, windows-arm64… */
  readonly target: string
  /** The real path of the running redcode binary, whose installation carries the app. */
  readonly executable: string
  /** packages/desktop of the checkout redcode runs from with Bun; false in a compiled redcode. */
  readonly source: string | false
}

export interface Located {
  readonly source: "environment" | "archive" | "checkout"
  /** The app the desktop knows itself as: the bundle on macOS, the executable elsewhere. */
  readonly app: string
  /** What starts it. */
  readonly executable: string
  /** The folder this installation unpacked the app into, which preparing it never reaches outside of. */
  readonly root?: string
}

/** Only look beside the installed CLI or in the checkout running this command, never in the user's project. */
export function native(options: Options, engine: "native" | "rune" = "native"): Located | undefined {
  const base = engine === "rune" ? "redcode-rune" : "redcode-desktop"
  const name = options.target.startsWith("windows-") ? base + ".exe" : base
  const override = options.env[engine === "rune" ? "REDCODE_DESKTOP_RUNE_APP" : "REDCODE_DESKTOP_NATIVE_APP"]?.trim()
  const bundle = engine === "rune" ? "Redcode.app" : "Redcode GPUI.app"
  const mac = !override && !options.source && options.target.startsWith("darwin-")
  const app = override
    ? path.resolve(override)
    : options.source
      ? path.resolve(options.source, "../../target/release", name)
      : path.join(path.dirname(options.executable), "desktop-" + engine, mac ? bundle : name)
  const executable = mac ? path.join(app, "Contents", "MacOS", name) : app
  if (!statSync(executable, { throwIfNoEntry: false })?.isFile()) return
  return { source: override ? "environment" : options.source ? "checkout" : "archive", app, executable }
}

/** Installed archives own a native setup executable. Never look in the caller's working directory. */
export function nativeArchive(options: Options) {
  return !options.source && existsSync(path.join(path.dirname(options.executable), "redcode-native.json"))
}

/** Escape the executable as one argument in a freedesktop Exec field. */
export function linuxLauncher(executable: string) {
  if (!path.isAbsolute(executable) || /[\r\n\0]/.test(executable)) throw new Error("Invalid desktop executable")
  const argument = executable
    .replace(/["`$\\]/g, (c) => "\\" + c)
    .replaceAll("\\", "\\\\")
    .replaceAll("%", "%%")
  return [
    "[Desktop Entry]",
    "Type=Application",
    "Name=Redcode",
    'Exec="' + argument + '" %u',
    "Terminal=false",
    "Categories=Development;IDE;",
    "MimeType=x-scheme-handler/redcode;",
    "",
  ].join("\n")
}

/** Only an explicit refresh installs a URL handler for a portable Linux archive. */
export async function registerLinux(options: Options, located: Located) {
  if (!options.target.startsWith("linux-") || located.source !== "archive" || !nativeArchive(options)) return
  const data = options.env.XDG_DATA_HOME || (options.env.HOME && path.join(options.env.HOME, ".local/share"))
  if (!data || !path.isAbsolute(data)) throw new Error("Redcode Desktop requires a user data directory.")
  const dir = path.join(data, "applications")
  const name = "io.reddb.redcode.native.desktop"
  await mkdir(dir, { recursive: true })
  await writeFile(path.join(dir, name), linuxLauncher(located.executable))
  await promisify(execFile)("xdg-mime", ["default", name, "x-scheme-handler/redcode"], { env: options.env })
}

export function setup(options: Options) {
  if (!nativeArchive(options) || !/^windows-(x64(-baseline)?|arm64)$/.test(options.target)) return
  return path.join(path.dirname(options.executable), "redcode-setup.exe")
}

export async function installNative(options: Options, installer: string, engine: "native" | "rune", refresh: boolean) {
  const local = options.env.LOCALAPPDATA
  if (!local) throw new Error("Redcode Setup requires LOCALAPPDATA.")
  const { stdout } = await promisify(execFile)(installer, [refresh ? "--install" : "--prepare"], {
    windowsHide: true,
    env: options.env,
  })
  const folder = path.resolve(stdout.trim())
  const expected = path.resolve(local, "Programs", "Redcode Native")
  if (path.dirname(folder).toLowerCase() !== expected.toLowerCase())
    throw new Error("Redcode Setup returned an unexpected installation directory.")
  const cli = path.join(folder, "redcode.exe")
  const located = native({ ...options, env: {}, executable: cli }, engine)
  if (!located || !existsSync(cli)) throw new Error("Redcode Setup did not install the requested client.")
  return { located, cli }
}

/** The desktop app of this redcode, first match wins: `REDCODE_DESKTOP_APP`, or the `desktop/` folder beside redcode. */
export function locate(options: Options): Located {
  const platform = parse(options.target)
  const override = options.env.REDCODE_DESKTOP_APP?.trim()
  if (override) return { source: "environment", app: override, executable: executable(platform.os, override) }
  if (!platform.desktop) throw new Error(`Redcode Desktop is not available for ${options.target}`)
  const name = appName(platform.os)
  const folder = path.join(path.dirname(options.executable), "desktop")
  const archived = path.join(folder, name)
  if (existsSync(archived))
    return { source: "archive", app: archived, executable: executable(platform.os, archived), root: folder }
  if (options.source)
    throw new Error(
      `Redcode Desktop is not built in this checkout. Run it from source: cd ${options.source} && bun run dev`,
    )
  if (npm(options.executable))
    throw new Error(
      "Redcode Desktop is not included in the npm package. Install Redcode with mise (mise use -g github:reddb-io/redcode@latest) or from the release archive at https://github.com/reddb-io/redcode/releases, or set REDCODE_DESKTOP_APP to the app.",
    )
  throw new Error(
    `Redcode Desktop is missing from this redcode installation; looked for ${archived}. Reinstall redcode from the release archive, or set REDCODE_DESKTOP_APP to the app.`,
  )
}

/**
 * The commands that let an app this installation unpacked run as the OS would run an installed one: the Chromium
 * sandbox's AppContainer needs read and execute access on Windows (an installer used to grant it), and files from a
 * browser download carry Mark-of-the-Web on Windows and quarantine on macOS. None reaches outside the app's folder.
 */
export function preparation(located: Located, target: string, env: Readonly<Record<string, string | undefined>>) {
  if (!located.root) return []
  const os = parse(target).os
  const system = path.win32.join(env.SystemRoot ?? "C:\\Windows", "System32")
  if (os === "windows")
    return [
      [path.win32.join(system, "icacls.exe"), located.root, "/grant", "*S-1-15-2-2:(OI)(CI)(RX)", "/Q"],
      [
        path.win32.join(system, "WindowsPowerShell", "v1.0", "powershell.exe"),
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        `Get-ChildItem -LiteralPath '${located.root.replaceAll("'", "''")}' -Recurse -File | Unblock-File`,
      ],
    ]
  if (os === "darwin") return [["xattr", "-dr", "com.apple.quarantine", located.app]]
  return []
}

/**
 * Electron's setuid sandbox helper on Linux, and the commands that make it usable when it is not root-owned with
 * mode 4755. Unpacking the app as a user loses both, so every upgrade asks again.
 */
export function sandbox(located: Located, target: string, stat?: { readonly uid: number; readonly mode: number }) {
  if (!located.root || parse(target).os !== "linux" || !stat) return undefined
  if (stat.uid === 0 && (stat.mode & 0o7777) === 0o4755) return undefined
  const helper = path.join(path.dirname(located.executable), "chrome-sandbox")
  return {
    helper,
    commands: [
      ["sudo", "chown", "root:root", helper],
      ["sudo", "chmod", "4755", helper],
    ],
  }
}

/** Where `redcode desktop` tells the app which installation it belongs to (the desktop reads the same file). */
export function pointer(state: string) {
  return path.join(state, "desktop.json")
}

export type Engine = "rune" | "electron" | "native"

function isEngine(value: unknown): value is Engine {
  return value === "native" || value === "electron" || value === "rune"
}

const decodePointer = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Record(Schema.String, Schema.Unknown)))

export function readPointer(text: string) {
  const fields = Option.getOrUndefined(decodePointer(text))
  const engine = isEngine(fields?.engine) ? fields.engine : undefined
  return { fields, engine }
}

export function engine(
  flags: { native: boolean; electron: boolean; rune?: boolean },
  env: Options["env"],
  saved?: Engine,
  runeAvailable = false,
): Engine {
  if ([flags.native, flags.electron, flags.rune].filter(Boolean).length > 1)
    throw new Error("Choose only one of --rune, --native or --electron.")
  if (flags.rune) return "rune"
  if (flags.native) return "native"
  if (flags.electron) return "electron"
  const value = env.REDCODE_DESKTOP_ENGINE?.trim()
  if (!value) return saved ?? (runeAvailable && !env.REDCODE_DESKTOP_APP?.trim() ? "rune" : "electron")
  if (isEngine(value)) return value
  throw new Error("REDCODE_DESKTOP_ENGINE must be rune, native or electron.")
}

/** Keep Electron's last prepared installation separate from the user's preferred engine. */
export function record(input: {
  readonly version: string
  readonly cli: string
  readonly app: string
  readonly engine?: Engine
}) {
  return JSON.stringify({ version: input.version, cli: input.cli, app: input.app, engine: input.engine }, null, 2)
}

/** Recover a local Linux desktop session for terminals started outside the graphical session. */
export async function environment(env: NodeJS.ProcessEnv, target: string) {
  if (parse(target).os !== "linux" || env.DISPLAY || env.WAYLAND_DISPLAY) return env
  const session = await promisify(execFile)("systemctl", ["--user", "show-environment", "--output=json"], {
    env,
    timeout: 2000,
    maxBuffer: 64 * 1024,
  })
    .then((result) =>
      Schema.decodeUnknownPromise(Schema.fromJsonString(Schema.Record(Schema.String, Schema.String)))(result.stdout),
    )
    .catch(() => ({}))
  const recovered = {
    ...env,
    ...Object.fromEntries(
      Object.entries(session).filter(
        ([key]) =>
          ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"].includes(key) &&
          !env[key],
      ),
    ),
  }
  if (recovered.DISPLAY || recovered.WAYLAND_DISPLAY) return recovered
  throw new Error(
    "Redcode Desktop needs an active graphical session. DISPLAY and WAYLAND_DISPLAY are missing, and no graphical session could be recovered from systemd. Run redcode desktop from a terminal in your desktop session.",
  )
}

/** Observe early exits on every OS; a clean exit can hand off to an existing desktop instance. */
export async function launch(located: Located, options: { cli?: string; env: NodeJS.ProcessEnv; log: string }) {
  await mkdir(path.dirname(options.log), { recursive: true })
  // An inherited file stays writable after the CLI exits, unlike a pipe closed on detachment.
  await using log = await open(options.log, "w", 0o600)
  const child = spawn(located.executable, [], {
    detached: true,
    stdio: ["ignore", log.fd, log.fd],
    env: { ...options.env, ...(options.cli ? { REDCODE_DESKTOP_CLI: options.cli } : {}) },
  })
  const result = await new Promise<{ code: number | null; signal: NodeJS.Signals | null } | undefined>(
    (resolve, reject) => {
      const timer = setTimeout(() => resolve(undefined), 3000)
      child.once("error", (cause) => {
        clearTimeout(timer)
        reject(new Error(`Could not start Redcode Desktop at ${located.executable}: ${cause.message}`, { cause }))
      })
      child.once("exit", (code, signal) => {
        clearTimeout(timer)
        resolve({ code, signal })
      })
    },
  ).finally(() => child.unref())
  if (!result || result.code === 0) return
  const details = (
    await Bun.file(options.log)
      .slice(Math.max(0, (await log.stat()).size - 8192))
      .text()
  ).trim()
  throw new Error(
    `Redcode Desktop exited during startup (${result.signal ?? `exit code ${result.code}`}).${details ? `\n${details}` : ""}\nStartup log: ${options.log}`,
  )
}

/** Runs a command with the terminal attached and returns its exit code. */
export function run(command: string[], stdio: "inherit" | "ignore" = "inherit") {
  return Bun.spawn(command, { stdin: stdio, stdout: stdio, stderr: stdio }).exited
}

/** The platform of this redcode's own build. */
export function target() {
  if (typeof REDCODE_TARGET === "string") return REDCODE_TARGET
  return `${process.platform === "win32" ? "windows" : process.platform}-${process.arch}`
}

/** packages/desktop when redcode itself runs from a checkout with Bun; never in a compiled redcode. */
export function checkout() {
  const source = path.resolve(import.meta.dir, "../../../desktop")
  if (!existsSync(path.join(source, "package.json"))) return false
  if (path.basename(process.execPath).replace(/\.exe$/, "") !== "bun") return false
  return source
}

/** The running redcode binary, when it is one: a checkout runs Bun instead, which the app cannot use as its CLI. */
export function cli() {
  if (path.basename(process.execPath).replace(/\.exe$/, "") === "bun") return undefined
  return realpathSync(process.execPath)
}

// Whether a CLI target has a desktop app: baseline builds share their os/arch app, and musl has none.
function parse(target: string) {
  const [os = "", arch = ""] = target.split("-")
  const supported = ["linux", "darwin", "windows"].includes(os) && ["x64", "arm64"].includes(arch)
  return { os, desktop: supported && !target.endsWith("-musl") }
}

// The production app's names, as electron-builder lays it out: linux.executableName is the app id.
function appName(os: string) {
  if (os === "windows") return "Redcode.exe"
  if (os === "darwin") return "Redcode.app"
  return "io.reddb.redcode"
}

// A macOS bundle starts through its own binary, so the app receives this process's environment.
function executable(os: string, app: string) {
  if (os !== "darwin" || !app.endsWith(".app")) return app
  return path.join(app, "Contents", "MacOS", path.basename(app, ".app"))
}

// npm, pnpm and bun install the CLI as its platform package: `node_modules/@reddb-io/redcode-<target>/bin/redcode`.
function npm(executable: string) {
  const [modules, scope, name, bin] = path.dirname(executable).split(/[\\/]/).slice(-4)
  return modules === "node_modules" && scope === "@reddb-io" && name?.startsWith("redcode-") && bin === "bin"
}
