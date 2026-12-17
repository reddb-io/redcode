import path from "node:path"
import { mkdir, mkdtemp, rm } from "node:fs/promises"
import { isolatedEnv } from "../../packages/cli/test/fixture/environment"
import { tmpdir } from "node:os"

export async function withDesktopFixture(
  run: (fixture: Fixture) => Promise<void>,
  messageCount: number,
  options?: { activityDays: number[] },
) {
  const pack = process.env.REDCODE_TEST_NATIVE_PACKAGE
  if (!pack || process.platform !== "win32")
    throw new Error("Set REDCODE_TEST_NATIVE_PACKAGE to a Windows desktop archive folder")
  const cli = path.resolve(pack, "redcode.exe")
  const rune = path.resolve(pack, "desktop-rune", "redcode-rune.exe")
  const gpui = path.resolve(pack, "desktop-native", "redcode-desktop.exe")
  // A workspace within the checkout would inherit the host project's Git root.
  const home = await mkdtemp(path.join(tmpdir(), "redcode-client-run-"))
  const cwd = path.join(home, "project")
  await mkdir(cwd)
  const config = path.join(home, "config")
  await mkdir(config)
  await Bun.write(path.join(cwd, "entry.rctest"), "\uFEFFentry()\r\n")
  await Bun.write(path.join(cwd, "second.rctest"), "entry()\r\n")
  await Bun.write(
    path.join(config, "opencode.json"),
    JSON.stringify({
      lsp: {
        sample: {
          command: [process.execPath, path.resolve(import.meta.dir, "../../packages/core/test/fixture/rename-lsp.ts")],
          extensions: [".rctest"],
        },
      },
    }),
  )
  const profile = (folder: string) =>
    isolatedEnv(folder, {
      LOCALAPPDATA: path.join(folder, "local"),
      APPDATA: path.join(folder, "roaming"),
      REDCODE_DESKTOP_CLI: cli,
      REDCODE_DESKTOP_CLI_DEV: undefined,
      REDCODE_DESKTOP_PREFS: path.join(folder, "desktop.json"),
      RUNE_DIRS_ROOT: path.join(folder, "rune"),
      REDCODE_URL: undefined,
      REDCODE_PASSWORD: undefined,
      REDCODE_SERVER_URL: undefined,
      REDCODE_SERVER_PASSWORD: undefined,
      REDCODE_DESKTOP_SERVER_CHANNEL: undefined,
      REDCODE_SERVICE_FILE: undefined,
      OPENCODE_SERVER_URL: undefined,
      OPENCODE_SERVER_PASSWORD: undefined,
      OPENCODE_CONFIG_CONTENT: undefined,
    })
  const service = Bun.spawn([cli, "serve", "--service", "--port", "0"], {
    cwd,
    env: profile(home),
    stdout: "ignore",
    stderr: "inherit",
  })
  try {
    const file = path.join(home, ".red/code/state/service.json")
    const startMs = Number(process.env.REDCODE_TEST_STARTUP_TIMEOUT_MS || 90000)
    if (!Number.isSafeInteger(startMs) || startMs <= 0) throw new Error("Invalid service startup timeout")
    const until = Date.now() + startMs
    while (service.exitCode === null && Date.now() < until) {
      const info = await Bun.file(file)
        .json()
        .catch(() => undefined)
      if (info?.pid !== service.pid || !info.url) {
        await Bun.sleep(100)
        continue
      }
      if (!/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(info.url) || !info.password)
        throw new Error("Unexpected local endpoint")
      const authorization = "Basic " + Buffer.from("opencode:" + info.password).toString("base64")
      const api = async (route: string, body?: unknown) => {
        const r = await fetch(new URL(route, info.url), {
          method: body ? "POST" : "GET",
          headers: { authorization, "content-type": "application/json" },
          body: body ? JSON.stringify(body) : undefined,
          redirect: "error",
        })
        if (!r.ok) throw new Error(route + " failed " + r.status + " " + (await r.text()).slice(0, 500))
        return r.json()
      }
      const status = await api("/api/info").catch(() => undefined)
      if (status?.pid !== service.pid) {
        await Bun.sleep(120)
        continue
      }
      const location = { directory: cwd }
      const title = "Desktop performance sample"
      const end = Date.now() - 3600000
      const timestamp = (i: number) => end - (options?.activityDays[Math.floor(i / 2)] ?? 0) * 86400000 + i * 1000
      const start = timestamp(0)
      const messages = Array.from({ length: messageCount }, (_, i) => {
        const id = "msg_sample" + String(i).padStart(4, "0")
        const created = timestamp(i)
        return i % 2 === 0
          ? { id, type: "user", text: "Review the next workspace change (" + i + ").", time: { created } }
          : {
              id,
              type: "assistant",
              agent: "build",
              model: { id: "fixture", providerID: "sample" },
              content: [
                {
                  type: "text",
                  text:
                    "I reviewed the saved file and its references. **Check " +
                    i +
                    "**\n\n~~~ts\nconst example = " +
                    i +
                    "\n~~~",
                },
              ],
              finish: "stop",
              time: { created, completed: created + 100 },
            }
      })
      const session = messageCount
        ? (
            await api("/api/experimental/session/import", {
              location,
              info: {
                id: "ses_0123456789abcdefghijklmnop",
                projectID: "global",
                location,
                title,
                ...(options && { model: { id: "fixture", providerID: "sample" } }),
                cost: 0,
                tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
                time: { created: start, updated: end + messageCount * 1000 },
              },
              messages,
            })
          ).data
        : (await api("/api/session", { title, location })).data
      const id = session.id
      const actual = await api("/api/session/" + id + "/message?limit=100")
      if (!id || actual.data?.length !== messageCount)
        throw new Error("Invalid fixture transcript: " + actual.data?.length)
      const client = async (folder: string, url: string) => {
        const dir = path.join(home, folder)
        await mkdir(dir, { recursive: true })
        await Bun.write(path.join(dir, ".red/code/state/service.json"), JSON.stringify({ ...info, url }))
        await Bun.write(
          path.join(dir, "desktop.json"),
          JSON.stringify({
            window_width: 1280,
            window_height: 800,
            auto_spawn_daemon: false,
            quit_daemon_on_exit: false,
            notifications_enabled: false,
          }),
        )
        return {
          ...profile(dir),
          REDCODE_URL: url,
          REDCODE_PASSWORD: info.password,
          REDCODE_SERVER_URL: url,
          REDCODE_SERVER_PASSWORD: info.password,
        }
      }
      await run({ cli, rune, gpui, id, cwd, home, client, api, authorization, url: info.url })
      return
    }
    throw new Error(
      service.exitCode === null
        ? "Service did not start within " + startMs + " ms"
        : "Service exited with code " + service.exitCode,
    )
  } finally {
    if (service.exitCode === null) service.kill()
    await service.exited
    for (let i = 1; ; i++) {
      try {
        await rm(home, { recursive: true, force: true })
        break
      } catch (err) {
        if (i >= 28 || !["EBUSY", "ENOTEMPTY", "EPERM"].includes((err as NodeJS.ErrnoException).code ?? "")) throw err
        await Bun.sleep(Math.min(i * 150, 1200))
      }
    }
  }
}

export interface Fixture {
  cwd: string
  home: string
  id: string
  cli: string
  rune: string
  gpui: string
  url: string
  authorization: string
  client: (folder: string, url: string) => Promise<Record<string, string | undefined>>
  api: (route: string, body?: unknown) => Promise<any>
}

export function relay(
  f: Fixture,
  intercept: (path: string, request: Request) => Promise<Response | undefined>,
  read?: (path: string, response: Response) => void | Promise<void>,
) {
  return Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    idleTimeout: 0,
    async fetch(request) {
      if (request.headers.get("authorization") !== f.authorization) return new Response(null, { status: 401 })
      const url = new URL(request.url)
      const response = await intercept(url.pathname, request)
      if (response) return response
      const dest = new URL(f.url)
      dest.pathname = url.pathname
      dest.search = url.search
      const headers = new Headers(request.headers)
      headers.delete("host")
      headers.set("accept-encoding", "identity")
      const out = await fetch(dest, {
        headers,
        method: request.method,
        body: ["GET", "HEAD"].includes(request.method) ? undefined : await request.arrayBuffer(),
        redirect: "error",
        signal: request.signal,
        timeout: false,
      })
      await read?.(dest.pathname, out)
      return out
    },
  })
}
