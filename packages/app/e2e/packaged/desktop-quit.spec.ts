import { _electron, expect, test, type ElectronApplication, type Page } from "@playwright/test"
import { execFile } from "node:child_process"
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises"
import { createServer } from "node:net"
import { tmpdir } from "node:os"
import path from "node:path"
import { promisify } from "node:util"
import { fileURLToPath } from "node:url"

const execute = promisify(execFile)
const windows = process.platform === "win32"
const quit = "Quit"
const stop = "Quit and stop server"
const cancel = "Cancel"

type Registration = { id: string; pid: number; url: string; password: string }

function windowsDialog(pid: string, args: string[]) {
  return execute(
    "powershell.exe",
    [
      "-NoLogo",
      "-NoProfile",
      "-NonInteractive",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      fileURLToPath(new URL("../utils/desktop-quit-dialog.ps1", import.meta.url)),
      "-Owner",
      pid,
      ...args,
    ],
    { timeout: 12_000 },
  )
}

async function dialog(app: ElectronApplication, button?: string): Promise<string[]> {
  const pid = String(app.process().pid)
  const result = windows
    ? await windowsDialog(pid, button ? ["-Button", button] : [])
    : await execute(
        "/usr/bin/python3",
        [fileURLToPath(new URL("../utils/desktop-quit-dialog.py", import.meta.url)), pid, ...(button ? [button] : [])],
        { timeout: 12_000 },
      )
  return button ? [] : JSON.parse(result.stdout)
}

async function options(page: Page) {
  if (!new URL(page.url()).pathname.includes("settings"))
    await page.getByRole("button", { name: "Settings", exact: true }).click()
  await page.getByRole("button", { name: "Review quit options", exact: true }).click()
}

async function ready(info: Registration | undefined) {
  if (!info) return false
  try {
    const response = await fetch(new URL("/api/info", info.url), {
      headers: { authorization: `Basic ${btoa(`opencode:${info.password}`)}` },
      signal: AbortSignal.timeout(2_000),
    })
    return response.ok && (await response.json()).pid === info.pid
  } catch {
    return false
  }
}

async function reservePort() {
  const socket = createServer()
  await new Promise<void>((resolve, reject) => {
    socket.once("error", reject)
    socket.listen(0, "127.0.0.1", resolve)
  })
  const address = socket.address()
  await new Promise<void>((resolve, reject) => socket.close((error) => (error ? reject(error) : resolve())))
  if (!address || typeof address === "string") throw new Error("Could not select an isolated service port")
  return address.port
}

test("packaged desktop cancels, keeps or stops its local service through the native dialog", async ({}, info) => {
  const root = await mkdtemp(path.join(tmpdir(), "redcode-packaged-quit-"))
  const profile = path.join(root, "desktop")
  const config = path.join(root, "home", ".red", "code")
  const file = path.join(config, "state", "service.json")
  const cli = process.env.REDCODE_QUIT_CLI!
  const executable = process.env.REDCODE_QUIT_DESKTOP!
  const port = await reservePort()
  const env = {
    ...Object.fromEntries(
      Object.entries(process.env).filter(([key]) => !/^(?:REDCODE_|OPENCODE_|ELECTRON_|OTEL_)/i.test(key)),
    ),
    HOME: path.join(root, "home"),
    USERPROFILE: path.join(root, "home"),
    XDG_CONFIG_HOME: path.join(root, "config"),
    XDG_DATA_HOME: path.join(root, "data"),
    REDCODE_TEST_HOME: path.join(root, "home"),
    REDCODE_DESKTOP_USER_DATA: profile,
    OPENCODE_DISABLE_MODELS_FETCH: "1",
    OPENCODE_DISABLE_FILEWATCHER: "1",
    LANG: "en_US.UTF-8",
    LANGUAGE: "en_US:en",
  }
  const registration = (): Promise<Registration | undefined> => readFile(file, "utf8").then(JSON.parse, () => undefined)
  await mkdir(config, { recursive: true })
  await mkdir(profile, { recursive: true })
  await writeFile(path.join(config, "service.json"), JSON.stringify({ hostname: "127.0.0.1", port }))
  await writeFile(path.join(profile, "opencode.settings"), "{}")
  let app: ElectronApplication | undefined
  const launch = async () => {
    app = await _electron.launch({ executablePath: executable, env, args: ["--lang=en-US"], timeout: 60_000 })
    const current = app
    const page = await current.firstWindow({ timeout: 30_000 })
    await expect(page.getByRole("button", { name: "Settings", exact: true })).toBeVisible({ timeout: 45_000 })
    await expect.poll(async () => ready(await registration()), { timeout: 30_000 }).toBe(true)
    return { current, page, service: (await registration())! }
  }
  const choose = async (current: ElectronApplication, button: string, label: string, expected: string[]) => {
    let observed: string[] = []
    try {
      await expect.poll(async () => (observed = (await dialog(current)).sort())).toEqual([...expected].sort())
    } catch (error) {
      if (windows) {
        const native = await windowsDialog(String(current.process().pid), ["-Diagnostic"]).catch(() => undefined)
        if (native) await info.attach(`${label}-windows`, { body: native.stdout, contentType: "application/json" })
      } else {
        const tree = await execute("xwininfo", ["-root", "-tree"], { timeout: 5_000 }).catch(() => undefined)
        if (tree) await info.attach(`${label}-x11-windows`, { body: tree.stdout, contentType: "text/plain" })
      }
      throw error
    }
    await info.attach(`${label}-native-buttons`, { body: JSON.stringify(observed), contentType: "application/json" })
    await dialog(current, button)
  }

  const exited = (current: ElectronApplication) =>
    expect.poll(() => current.process().exitCode, { timeout: 25_000 }).toBe(0)

  try {
    const owned = await launch()
    const restoredPage = await test.step("cancel the first last-window quit and restore the window", async () => {
      await (await owned.current.browserWindow(owned.page)).evaluate((window) => window.close())
      await choose(owned.current, cancel, "owned-first-quit", [quit, stop, cancel])
      const restored = () => owned.current.windows().find((page) => page !== owned.page && !page.isClosed())
      await expect.poll(() => !!restored()).toBe(true)
      const page = restored()!
      await expect(page.getByRole("button", { name: "Settings", exact: true })).toBeVisible()
      expect(await ready(owned.service)).toBe(true)
      return page
    })

    await test.step("quit normally and leave the original server running", async () => {
      await options(restoredPage)
      await choose(owned.current, quit, "owned-keep-server", [quit, stop, cancel])
      await exited(owned.current)
      app = undefined
      expect(await ready(owned.service)).toBe(true)
    })

    await test.step("adopt the running server and do not offer to stop it", async () => {
      const adopted = await launch()
      expect(adopted.service.id).toBe(owned.service.id)
      expect(adopted.service.pid).toBe(owned.service.pid)
      await options(adopted.page)
      await choose(adopted.current, quit, "adopted-server", [quit, cancel])
      await exited(adopted.current)
      app = undefined
      expect(await ready(owned.service)).toBe(true)
      await execute(cli, ["service", "stop"], { env, timeout: 30_000 })
      await expect.poll(registration).toBeUndefined()
    })

    await test.step("explicitly stop a newly owned server and exit", async () => {
      const fresh = await launch()
      expect(fresh.service.id).not.toBe(owned.service.id)
      await options(fresh.page)
      await choose(fresh.current, stop, "owned-stop-server", [quit, stop, cancel])
      await exited(fresh.current)
      app = undefined
      await expect.poll(registration).toBeUndefined()
      expect(await ready(fresh.service)).toBe(false)
    })
  } finally {
    // Only a failed case gets here with an app still open. A native dialog can block graceful cleanup.
    if (app?.process().exitCode === null) app.process().kill("SIGKILL")
    if (await registration()) await execute(cli, ["service", "stop"], { env, timeout: 30_000 }).catch(() => undefined)
    await rm(root, { recursive: true, force: true, maxRetries: 3 }).catch(() => undefined)
  }
})
