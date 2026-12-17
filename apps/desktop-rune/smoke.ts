import { mkdir, mkdtemp, rm } from "node:fs/promises"
import path from "node:path"
import { isolatedEnv } from "../../packages/cli/test/fixture/environment"
import { root } from "./product"

// Exercise an actual CLI, authentication, the session index and the native renderer.
// All user and window data is confined to a disposable home. No model is required.
const target = path.join(root, "target")
const cold = process.argv.includes("--cold-start")
const gpuiOnly = process.argv.includes("--gpui-only")
const workbench = process.argv.includes("--workbench")
if (workbench && (cold || gpuiOnly)) throw new Error("Run --workbench separately from connection tests")
const sample = "redcode-navigation-sample.ts"
const archive = process.env.REDCODE_TEST_NATIVE_PACKAGE
const windows = process.platform === "win32"
const mac = process.platform === "darwin"
const suffix = windows ? ".exe" : ""
const cli = archive && path.resolve(archive, "redcode" + suffix)
const gpui =
  archive &&
  path.resolve(archive, "desktop-native", mac ? "Redcode GPUI.app/Contents/MacOS" : "", "redcode-desktop" + suffix)
const exe = archive
  ? path.resolve(archive, "desktop-rune", mac ? "Redcode.app/Contents/MacOS" : "", "redcode-rune" + suffix)
  : process.env.REDCODE_TEST_RUNE_EXE || path.join(target, "release", windows ? "redcode-rune.exe" : "redcode-rune")
await mkdir(target, { recursive: true })
const home = await mkdtemp(path.join(target, "rune-smoke-"))
const cwd = path.join(home, "workspace")
await mkdir(cwd)
if (workbench) await Bun.write(path.join(cwd, sample), "export const openHere = true\n")
const env = isolatedEnv(home, {
  RUNE_DIRS_ROOT: path.join(home, "rune"),
  REDCODE_DESKTOP_SERVER_CHANNEL: archive ? undefined : "local",
  REDCODE_DESKTOP_CLI: cli,
  REDCODE_DESKTOP_CLI_DEV: undefined,
  REDCODE_SERVER_URL: undefined,
  REDCODE_SERVER_PASSWORD: undefined,
  OPENCODE_SERVER_URL: undefined,
  OPENCODE_SERVER_PASSWORD: undefined,
})
const command = cli
  ? [cli]
  : [
      process.execPath,
      "run",
      "--cwd",
      path.join(root, "packages/cli"),
      '--define=OPENCODE_ARTIFACT="redcode"',
      "src/index.ts",
    ]
const service = Bun.spawn([...command, "serve", "--service", "--port", "0"], {
  cwd,
  env,
  stdout: "ignore",
  stderr: "inherit",
})

// Fault injection is confined to the disposable profile. The real server
// keeps its own registration, and only its authenticated reads are forwarded.
let relay: ReturnType<typeof Bun.serve> | undefined
let busy = 0
let unavailable = 0
try {
  const file = path.join(home, ".red/code/state", archive ? "service.json" : "service-local.json")
  const until = Date.now() + 120_000
  async function registration() {
    while (service.exitCode === null && Date.now() < until) {
      // The service creates its lock file before it writes the registration.
      const info = await Bun.file(file)
        .json()
        .catch(() => undefined)
      if (info?.url && info.pid === service.pid) return info
      await Bun.sleep(150)
    }
    throw new Error("Redcode service did not register")
  }
  const info = await registration()
  if (!/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(info.url) || !info.password)
    throw new Error("Expected an authenticated local service")
  const headers = {
    authorization: "Basic " + Buffer.from("opencode:" + info.password).toString("base64"),
    "content-type": "application/json",
  }
  const url = (route: string) => new URL(route, info.url)
  while (true) {
    const health = await fetch(url("/api/info"), { headers, redirect: "error" }).catch(() => undefined)
    if (health?.ok && (await health.json()).pid === info.pid) break
    if (service.exitCode !== null || Date.now() > until) throw new Error("Redcode service did not become ready")
    await Bun.sleep(150)
  }
  const title = "Redcode Rune smoke"
  const create = await fetch(url("/api/session"), {
    method: "POST",
    headers,
    redirect: "error",
    body: JSON.stringify({ title, location: { directory: cwd } }),
  })
  if (!create.ok) throw new Error("Could not create isolated session: " + create.status)
  const session = (await create.json()).data
  if (typeof session?.id !== "string" || !session.id) throw new Error("Invalid Redcode session")
  console.log("Redcode service registered and created a session.")
  let clientEnv = env
  if (cold) {
    const profile = path.join(home, "cold")
    const upstream = new URL(info.url)
    relay = Bun.serve({
      hostname: "127.0.0.1",
      port: 0,
      async fetch(request) {
        if (request.headers.get("authorization") !== headers.authorization) return new Response(null, { status: 401 })
        if (request.method !== "GET") return new Response(null, { status: 405 })
        const route = new URL(request.url)
        if (route.pathname === "/api/info" && !busy) {
          busy++
          await Bun.sleep(800)
          return new Response(null, { status: 503 })
        }
        if (route.pathname === "/api/project" && !unavailable) {
          unavailable++
          return new Response(null, { status: 503 })
        }
        const local = new URL(upstream)
        local.pathname = route.pathname
        local.search = route.search
        return fetch(local, { headers: request.headers, redirect: "error" })
      },
    })
    clientEnv = { ...env, HOME: profile, USERPROFILE: profile, REDCODE_TEST_HOME: profile, OPENCODE_TEST_HOME: profile }
    await Bun.write(
      path.join(profile, ".red/code/state", path.basename(file)),
      JSON.stringify({
        ...info,
        url: "http://127.0.0.1:" + relay.port,
      }),
    )
  }
  if (gpui) {
    // Keep the real CLI's registration intact. Delay discovery in a separate,
    // empty client profile to exercise the startup race without a global daemon.
    const profile = path.join(home, "gpui")
    await mkdir(profile)
    const check = Bun.spawn([gpui, "--check-session", "redcode://session/" + session.id], {
      cwd,
      env: isolatedEnv(profile, {
        REDCODE_DESKTOP_CLI: cli,
        REDCODE_DESKTOP_SERVER_CHANNEL: undefined,
        REDCODE_SERVICE_FILE: undefined,
        REDCODE_PASSWORD: undefined,
        REDCODE_URL: undefined,
      }),
      stdout: "pipe",
      stderr: "inherit",
      timeout: 90_000,
    })
    await Bun.sleep(1000)
    await Bun.write(path.join(profile, ".red/code/state/service.json"), Bun.file(file))
    const id = await new Response(check.stdout).text()
    if ((await check.exited) !== 0 || id.trim() !== session.id) throw new Error("GPUI did not load the linked session")
    console.log("GPUI discovered the service and loaded the linked session.")
  }
  if (gpuiOnly) {
    if (!gpui) throw new Error("Set REDCODE_TEST_NATIVE_PACKAGE for the GPUI session check")
  } else {
    const tree = path.join(home, "tree.json")
    const snap = path.join(home, "window.png")
    const app = Bun.spawn([exe, "--live", "--session", session.id, "--tree", tree, "--snap", snap], {
      cwd,
      env: clientEnv,
      stdout: "ignore",
      stderr: "inherit",
      timeout: 180_000,
    })
    if ((await app.exited) !== 0) throw new Error("Rune failed to render")
    const content = await Bun.file(tree).text()
    if (Bun.file(snap).size < 1024) throw new Error("Missing Rune snapshot")
    await Bun.write(path.join(target, "rune-smoke.png"), Bun.file(snap))
    if (!content.includes(title)) throw new Error("Session title missing from the Rune view")
    if (cold && (!busy || !unavailable)) throw new Error("Startup faults were not exercised")
    if (windows && cold) {
      const { elements }: { elements: { path: string; rect: number[] }[] } = JSON.parse(content)
      for (const key of ["redcode-session-filter", "redcode-select", "redcode-subagents"]) {
        const found = elements.some((e) => e.path.endsWith("/" + key) && e.rect[2] > 0 && e.rect[3] > 0)
        if (!found) throw new Error("Missing session control on a fresh Windows profile: " + key)
      }
    }
    if (cold) console.log("Rune recovered from a delayed health check and an unavailable project index.")
    console.log("Rune rendered the Redcode session in target/rune-smoke.png")
    if (workbench) {
      for (const [command, match, name] of [
        ["Agent Command Center", "runs · Select a run", "agents"],
        ["Find workspace files", sample, "initial"],
        ["Find workspace files", sample, "files"],
        ["Find workspace files", "openHere", "source"],
      ] as const) {
        const script = path.join(home, name + ".json")
        const events = [
          { t: 0.1, type: "key", name: "p", cmd: true, shift: true },
          { t: 0.3, type: "type", text: command, every: 0.005 },
          { t: 0.7, type: "key", name: "Enter" },
          ...(name === "files" || name === "source"
            ? [
                { t: 0.9, type: "type", text: "navigation", every: 0.005 },
                { t: 1.1, type: "key", name: "Enter" },
              ]
            : []),
          ...(name === "source" ? [{ t: 1.5, type: "key", name: "Enter" }] : []),
        ]
        await Bun.write(script, JSON.stringify({ events }))
        const screen = path.join(target, "rune-" + name)
        const render = Bun.spawn(
          [
            exe,
            "--live",
            "--session",
            session.id,
            "--script",
            script,
            "--at",
            "2.1",
            "--fps",
            "12",
            "--tree",
            screen + ".json",
            "--snap",
            screen + ".png",
          ],
          { cwd, env: clientEnv, stdout: "ignore", stderr: "inherit", timeout: 180_000 },
        )
        if ((await render.exited) !== 0) throw new Error("Rune failed to render " + command)
        const snapshot = await Bun.file(screen + ".json").text()
        if (snapshot.includes("redcode-dialog") === (name === "source") || !snapshot.includes(match))
          throw new Error("Missing " + command + " results")
        console.log(
          name === "source"
            ? "Rune navigated to the saved source."
            : "Rune opened " + command + " and read the service response.",
        )
      }
    }
  }
} finally {
  relay?.stop(true)
  if (service.exitCode === null) service.kill()
  await service.exited
  // The child may exit just before Windows releases the database and snapshot handles.
  for (let attempt = 0; ; attempt++) {
    try {
      await rm(home, { recursive: true, force: true })
      break
    } catch (error) {
      if (
        attempt >= 8 ||
        !windows ||
        !["EBUSY", "ENOTEMPTY", "EPERM"].includes((error as NodeJS.ErrnoException).code ?? "")
      )
        throw error
      await Bun.sleep(150 * (attempt + 1))
    }
  }
}
