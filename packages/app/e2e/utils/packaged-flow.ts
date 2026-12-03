import { _electron, expect, type ElectronApplication } from "@playwright/test"
import { execFile } from "node:child_process"
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises"
import { createServer } from "node:net"
import { tmpdir } from "node:os"
import path from "node:path"
import { promisify } from "node:util"

const execute = promisify(execFile)

type Registration = { url: string; password: string; pid: number }

export async function packagedFlow() {
  const root = await mkdtemp(path.join(tmpdir(), "redcode-packaged-flow-"))
  const home = path.join(root, "home")
  const profile = path.join(root, "desktop")
  const config = path.join(home, ".red", "code")
  const state = path.join(config, "state")
  const directory = path.join(root, "workspace")
  const registration = () =>
    readFile(path.join(state, "service.json"), "utf8").then(
      (data): Registration => JSON.parse(data),
      () => undefined,
    )
  // Opening a Design review starts a detached app under this fixture's private state directory.
  // Stop it by its authenticated loopback endpoint before removing that directory.
  const stopDesign = async () => {
    const [info, secret] = await Promise.all([
      readFile(path.join(state, "design.json"), "utf8"),
      readFile(path.join(state, "design.token"), "utf8"),
    ])
    const url = URL.parse(JSON.parse(info).url)
    if (url?.protocol !== "http:" || (url.hostname !== "127.0.0.1" && url.hostname !== "[::1]")) return
    const response = await fetch(new URL("/app/shutdown", url), {
      method: "POST",
      headers: { authorization: `Bearer ${secret.trim()}`, connection: "close" },
      signal: AbortSignal.timeout(3_000),
    })
    await response.arrayBuffer()
  }
  const env = {
    ...Object.fromEntries(
      Object.entries(process.env).filter(([name]) => !/^(?:REDCODE_|OPENCODE_|ELECTRON_|OTEL_)/i.test(name)),
    ),
    HOME: home,
    USERPROFILE: home,
    XDG_CONFIG_HOME: path.join(root, "config"),
    XDG_DATA_HOME: path.join(root, "data"),
    REDCODE_TEST_HOME: home,
    REDCODE_DESKTOP_USER_DATA: profile,
    OPENCODE_DISABLE_MODELS_FETCH: "1",
    OPENCODE_DISABLE_FILEWATCHER: "1",
    LANG: "en_US.UTF-8",
    LANGUAGE: "en_US:en",
  }
  const socket = createServer()
  await new Promise<void>((resolve, reject) => {
    socket.once("error", reject)
    socket.listen(0, "127.0.0.1", resolve)
  })
  const address = socket.address()
  await new Promise<void>((resolve) => socket.close(() => resolve()))
  if (!address || typeof address === "string") throw new Error("Expected a loopback service port")
  await Promise.all([config, profile, directory].map((folder) => mkdir(folder, { recursive: true })))
  await Promise.all([
    writeFile(path.join(config, "service.json"), JSON.stringify({ hostname: "127.0.0.1", port: address.port })),
    writeFile(path.join(profile, "opencode.settings"), "{}"),
  ])

  let app: ElectronApplication | undefined
  return {
    directory,
    sessionDatabase: path.join(config, "data", "opencode.db"),
    harnessDatabase: path.join(state, "harnesses", "harness.sqlite"),
    registration,
    async launch() {
      app = await _electron.launch({
        executablePath: process.env.REDCODE_QUIT_DESKTOP!,
        env,
        args: ["--lang=en-US"],
        timeout: 60_000,
      })
      expect(await app.evaluate(({ app }) => app.isPackaged)).toBe(true)
      const page = await app.firstWindow({ timeout: 45_000 })
      await expect(page.getByRole("button", { name: "Settings", exact: true })).toBeVisible({ timeout: 45_000 })
      await expect
        .poll(async () => {
          const entry = await registration()
          if (!entry) return false
          try {
            const response = await fetch(new URL("/api/info", entry.url), {
              headers: { authorization: `Basic ${btoa(`opencode:${entry.password}`)}` },
              signal: AbortSignal.timeout(2_000),
            })
            return response.ok && (await response.json()).pid === entry.pid
          } catch {
            return false
          }
        })
        .toBe(true)
      return { app, page }
    },
    async request<T = unknown>(route: string, body?: object): Promise<T | undefined> {
      const entry = await registration()
      if (!entry) throw new Error("The isolated desktop server has not registered")
      const response = await fetch(new URL(route, entry.url), {
        method: body === undefined ? "GET" : "POST",
        headers: {
          authorization: `Basic ${btoa(`opencode:${entry.password}`)}`,
          "content-type": "application/json",
        },
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: AbortSignal.timeout(20_000),
      })
      if (!response.ok) throw new Error(`${route} returned ${response.status}: ${await response.text()}`)
      const text = await response.text()
      return text ? JSON.parse(text) : undefined
    },
    async requestJson<T>(route: string, body?: object): Promise<T> {
      const value = await this.request<T>(route, body)
      if (value === undefined) throw new Error(`Expected a JSON response from ${route}`)
      return value
    },
    async quit() {
      if (!app) return
      const child = app.process()
      // Native app.quit follows the same before-quit cleanup without the preliminary UI confirmation.
      await app
        .evaluate(({ app }) => app.quit())
        .catch((error: Error) => {
          if (!/closed|destroyed/.test(error.message)) throw error
        })
      await expect.poll(() => child.exitCode).toBe(0)
      app = undefined
    },
    async close() {
      const child = app?.process()
      if (child?.exitCode === null && child.signalCode === null) {
        if (process.platform === "win32" && child.pid)
          await execute("taskkill.exe", ["/pid", String(child.pid), "/t", "/f"], { timeout: 15_000 }).catch(
            () => undefined,
          )
        else child.kill("SIGKILL")
      }
      await stopDesign().catch(() => undefined)
      if (await registration())
        await execute(process.env.REDCODE_QUIT_CLI!, ["service", "stop"], { env, timeout: 30_000 }).catch(
          () => undefined,
        )
      await rm(root, { recursive: true, force: true, maxRetries: 3 }).catch(() => undefined)
    },
  }
}
