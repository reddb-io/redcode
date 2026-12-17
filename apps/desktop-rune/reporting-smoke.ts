// Native reporting acceptance. Never deliver telemetry outside the fixture.
import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { withDesktopFixture, relay } from "./fixture"
import { root } from "./product"

const mode = process.argv[2] ?? "rune"
assert.ok(["rune", "gpui", "cli"].includes(mode))
const out = path.join(root, "target/native-settings")
await mkdir(out, { recursive: true })
await withDesktopFixture(async (f) => {
  const base = "/api/usage-reporter"
  const urlValue = "https://metrics.example.test/events"
  const fake = "fixture-signature"
  if (mode === "cli") {
    // Verify persistence against a real, disposable daemon. Keep delivery disabled throughout.
    for (const first of [true, false]) {
      const response = await fetch(new URL(base, f.url), {
        method: "PUT",
        headers: { authorization: f.authorization, "content-type": "application/json" },
        redirect: "error",
        body: JSON.stringify({
          enabled: false,
          transport: "webhook",
          url: urlValue,
          queue: "usage_events",
          ...(first ? { secret: fake } : {}),
        }),
      })
      assert.equal(response.status, 200)
      assert.ok(!(await response.text()).includes(fake))
      const saved = await f.api(base)
      const state = saved.config ?? saved.data?.config
      assert.equal(state?.enabled, false)
      assert.equal(state?.url, urlValue)
      assert.equal(state?.secretConfigured, true)
      assert.ok(!JSON.stringify(saved).includes(fake))
    }
    console.log("Isolated daemon preserved a masked credential across updates")
    const settings = { enabled: false, timeout: 23456, copyAll: true }
    await f.api("/api/agent-tools/config", { id: "rift", settings })
    const inventory = await f.api("/api/agent-tools")
    const tools = inventory.tools ?? inventory.data?.tools
    assert.deepEqual(tools.find((v: { id: string }) => v.id === "rift")?.settings, settings)
    console.log("Isolated daemon reloaded tool settings")
  }
  let config = { enabled: false, transport: "webhook", url: "", queue: "usage_events", secretConfigured: false }
  const snapshot = () =>
    Response.json({
      config: { ...config, instanceID: "test", since: 0 },
      counts: { pending: 4, delivered: 128, dead: 1 },
      deliveries: [
        { id: "completed", status: "delivered", attempts: 1 },
        { id: "failed-entry", status: "dead", attempts: 3, error: "http", httpStatus: 503 },
        { id: "busy", status: "sending", attempts: 1 },
      ],
    })
  let reads = 0,
    saves = 0,
    flush = 0
  const retry: string[] = []
  const rift = {
    id: "rift",
    supported: true,
    installed: true,
    settings: { enabled: false, timeout: 23456, copyAll: true, command: ["fixture", "--stdio"] },
  }
  const toolWrites: string[] = []
  const relayServer = relay(f, async (p, req) => {
    if (p === "/api/agent-tools" && req.method === "GET") {
      return Response.json({
        host: { name: "Fixture host", platform: "win32", arch: "x64" },
        tools: [rift, { id: "terminal-control", supported: false, installed: false, settings: { enabled: false } }],
      })
    }
    if (p.startsWith("/api/agent-tools/")) {
      if (req.method === "POST" && p.endsWith("/config")) {
        const body = await req.json()
        assert.deepEqual(body, { id: rift.id, settings: { ...rift.settings, enabled: !rift.settings.enabled } })
        rift.settings.enabled = body.settings.enabled
        toolWrites.push(rift.settings.enabled ? "enable" : "disable")
      } else if (req.method === "POST" && p.endsWith("/rift/probe")) toolWrites.push("probe")
      else return new Response(null, { status: 400 })
      return Response.json(rift)
    }
    if (!p.startsWith(base)) return
    if (p === base && req.method === "GET") {
      reads++
      return snapshot()
    }
    if (p === base && req.method === "PUT") {
      const body = await req.json()
      saves++
      assert.equal(body.enabled, true)
      assert.equal(body.url, urlValue)
      assert.equal(body.transport, "webhook")
      assert.equal(body.queue, "usage_events")
      if (saves <= 2) assert.ok(body.secret === fake, "Expected the masked value to survive a rejected save")
      else assert.ok(!("secret" in body), "A blank credential should preserve the stored value")
      if (saves === 1) return Response.json({ message: "Synthetic rejection" }, { status: 409 })
      config = { ...config, enabled: body.enabled, url: body.url, secretConfigured: true }
      return snapshot()
    }
    if (req.method === "POST" && p === base + "/flush") {
      flush++
      return snapshot()
    }
    if (req.method === "POST" && p === base + "/deliveries/failed-entry/retry") {
      retry.push(new URL(req.url).searchParams.get("destination") ?? "")
      return snapshot()
    }
    return new Response(null, { status: 400 })
  })
  const url = "http://127.0.0.1:" + relayServer.port
  try {
    const env = await f.client("settings-" + mode, url)
    if (mode === "gpui") {
      const exe = process.env.REDCODE_TEST_GPUI
      assert.ok(exe)
      const child = Bun.spawn([exe, "--ignored", "reporting::tests::settings_server_round_trip", "--nocapture"], {
        cwd: f.cwd,
        env: { ...env, REDCODE_TEST_REPORTING_URL: url },
        stdout: "inherit",
        stderr: "inherit",
        timeout: 140000,
      })
      assert.equal(await child.exited, 0)
    } else {
      const run = async (name: string, keys: string[]) => {
        const file = path.join(out, name)
        const script = path.join(f.home, name + ".script")
        const events = ["redcode-settings", "settings-mobile-menu", ...keys].map((key, i) => {
          const t = 5 + i * 2
          if (key === "scroll") return { t, type: "scroll", x: 780, y: 497, dy: -900, dur: 0.4 }
          if (key.startsWith("type:")) return { t, type: "type", text: key.slice(5), every: 0.01 }
          return { t, type: "tap", key, wait_s: 18 }
        })
        await Bun.write(script, JSON.stringify({ events }))
        const child = Bun.spawn(
          [
            f.rune,
            "--live",
            "--server",
            url,
            "--harness-writes",
            "--realtime",
            "--script",
            script,
            "--at",
            String(8 + events.length * 2),
            "--fps",
            "4",
            "--scale",
            "1",
            "--size",
            "1067x735",
            "--tree",
            file + ".json",
            "--snap",
            file + ".png",
          ],
          { env, cwd: f.cwd, stdout: "ignore", stderr: "inherit", timeout: 175000 },
        )
        assert.equal(await child.exited, 0)
        const text = await Bun.file(file + ".json").text()
        assert.ok(!text.includes(fake), "The synthetic secret appeared in the UI tree")
        const nodes = JSON.parse(text).elements as { text?: string; path: string }[]
        return (value: string) => nodes.some((node) => node.text === value || node.path.endsWith("/" + value))
      }
      if (mode === "cli") {
        const has = await run("cli", ["popup-item-providers", "settings-provider-cli", "agents-item-0-action-1"])
        assert.ok(has("agents-confirm") && has("agents-field-one"), "Providers must reach CLI configuration")
        console.log("Providers opened the CLI configuration form")
        return
      }
      const tools = await run("tools", [
        "popup-item-extensions",
        "settings-extensions-tab-tools",
        "host-rift-toggle",
        "host-rift-probe",
        "host-rift-toggle",
        "host-tools-refresh",
      ])
      assert.ok(tools("Installed · Disabled for agents") && !tools("host-terminal-control-install"))
      const report = "popup-item-reporting"
      const saved = await run("reporting", [
        report,
        "report-url",
        "type:" + urlValue,
        "report-secret",
        "type:" + fake,
        "report-enabled",
        "report-save",
        "report-save",
      ])
      assert.ok(saved("A credential is saved. Leave blank to keep it."))
      assert.ok(saved("4 pending · 128 delivered · 1 failed"))
      assert.ok(!saved("report-retry-true-0") && !saved("report-retry-false-2"))
      assert.equal(saves, 2)
      const again = await run("reopen", [
        report,
        "report-save",
        "report-flush",
        "scroll",
        "report-retry-false-1",
        "scroll",
        "report-retry-true-1",
      ])
      assert.ok(again(urlValue))
    }
    assert.ok(reads >= 2)
    assert.deepEqual(toolWrites, ["enable", "probe", "disable"])
    assert.equal(saves, 3)
    assert.equal(flush, 1)
    assert.deepEqual(retry, ["original", "current"])
    console.log(mode, { reads, saves, flush, retry })
  } finally {
    relayServer.stop(true)
  }
}, 0)
