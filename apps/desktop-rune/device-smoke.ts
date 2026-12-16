// The isolated relay handles every device mutation. No tool or provider runs here.
import assert from "node:assert/strict"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { relay, withDesktopFixture } from "./fixture"
import { root } from "./product"
const dir = path.join(root, "target/native-devices")
await mkdir(dir, { recursive: true })
const click = (t: number, key: string) => ({ t, type: "tap", key, wait_s: 10 })
const row = (t: number, index: number) => click(t, "redcode-choice-" + index)
const start = [
  { t: 3, type: "key", name: "p", cmd: true, shift: true },
  { t: 3.3, type: "type", text: "Agent Command Center", every: 0.004 },
  { t: 4, type: "key", name: "Enter" },
]
const device = { t: 6, type: "tap", x: 676, y: 142 }
const more = { t: 6, type: "tap", x: 0, y: 0 }
const activity = { t: 8, type: "tap", x: 0, y: 0 }
const cases = [
  { name: "center", actions: [], end: 7 },
  { name: "expanded", actions: [more], end: 7 },
  { name: "live", actions: [more, activity], end: 13 },
  { name: "running", actions: [more, activity, click(10, "activity-filter-1")], end: 13 },
  { name: "recover", actions: [more, activity], end: 16 },
  { name: "offline", actions: [more, activity], end: 14 },
  { name: "retry", actions: [more, activity, click(10, "activity-retry")], end: 13 },
  { name: "problems", actions: [more, activity, click(10, "activity-filter-2")], end: 14 },
  { name: "devices", actions: [device], end: 9 },
  { name: "diagnose", actions: [device, row(8, 1)], end: 11 },
  { name: "consent", actions: [device, row(8, 3)], end: 10 },
  { name: "deny", actions: [device, row(8, 3), row(10, 0)], end: 13 },
  { name: "default", actions: [device, row(8, 3), { t: 10, type: "key", name: "Enter" }], end: 13 },
  { name: "launch", actions: [device, row(8, 3), row(10, 1)], end: 13 },
  { name: "events", actions: [row(6, 0), row(8, 2)], end: 14 },
  { name: "revoke", actions: [row(6, 0), row(8, 1), row(10, 1)], end: 13 },
]
await withDesktopFixture(async (f) => {
  const initial = await f.api("/api/harness/tool-activity")
  assert.match(initial.cursor, /^[0-9a-f]{64}$/)
  assert.deepEqual(initial.events, [])
  const started = Date.now()
  const heartbeat = await f.api("/api/harness/tool-activity?cursor=" + initial.cursor)
  assert.deepEqual(heartbeat, initial)
  assert.ok(Date.now() - started >= 5000)
  let scenario = ""
  let watches = 0
  let changes = 0
  let all = false
  let grant = true
  let probed = false
  const writes: string[] = []
  const run = () => ({
    id: "run1",
    state: "ready",
    driver: "codex",
    directory: f.cwd,
    ...(grant && { computerUse: { hostID: "test-host", capabilityID: "agent-tool:computer-use" } }),
  })
  const tool = () => ({
    id: "computer-use",
    supported: true,
    installed: true,
    command: ["sample"],
    settings: { enabled: true },
    package: "test@1",
    diagnosis: probed ? "Fixture ready" : undefined,
  })
  const server = relay(f, async (route, req) => {
    if (!route.startsWith("/api/harness") && !route.startsWith("/api/agent-tools")) return
    if (req.method !== "GET") writes.push(req.method + " " + route)
    if (route === "/api/harness") return Response.json({ providers: [], runs: [run()], activity: [] })
    if (route === "/api/harness/tool-activity") {
      const params = new URL(req.url).searchParams
      const previous = params.get("cursor")
      all = !params.has("runID")
      if (!all) assert.equal(params.get("runID"), "run1")
      watches++
      if (scenario === "offline" || ((scenario === "recover" || scenario === "retry") && watches === 1))
        return new Response(null, { status: 503 })
      if (previous === "a".repeat(64)) {
        changes++
        await Bun.sleep(250)
      }
      if (previous === "b".repeat(64)) await Bun.sleep(1800)
      return Response.json({
        cursor: (previous ? "b" : "a").repeat(64),
        events: [
          {
            cursor: 1,
            driver: "codex",
            runID: "run1",
            tool: {
              id: "same-id",
              name: "computer_use_observe",
              status: previous && scenario !== "running" ? "succeeded" : "running",
            },
          },
          {
            cursor: 2,
            driver: all ? "claude" : "codex",
            runID: all ? "run2" : "run1",
            tool: { id: all ? "same-id" : "other", name: "browser_open", status: "failed" },
          },
        ],
      })
    }
    if (route === "/api/agent-tools")
      return Response.json({ host: { name: "test-host", platform: "win32" }, tools: [tool()] })
    if (route === "/api/agent-tools/computer-use/probe") {
      probed = true
      return Response.json(tool())
    }
    if (route === "/api/harness/runs" && req.method === "POST") {
      const payload = await req.json()
      assert.equal(payload.directory, f.cwd)
      assert.equal(payload.driver, "codex")
      assert.deepEqual(payload.computerUse, run().computerUse)
      return Response.json(run())
    }
    if (route === "/api/harness/runs/run1/computer-use" && req.method === "DELETE") {
      grant = false
      return Response.json(run())
    }
    if (route === "/api/harness/runs/run1")
      return Response.json({
        run: run(),
        requests: [],
        events: [
          { kind: "tool", text: "", cursor: 1, tool: { id: "call", name: "computer_use_observe", status: "running" } },
          {
            kind: "tool",
            text: "",
            cursor: 2,
            tool: { id: "call", name: "computer_use_observe", status: "succeeded", output: "private-raw-output" },
          },
          { kind: "tool", text: "", cursor: 3, tool: { id: "tab", name: "browser_open", status: "failed" } },
        ],
      })
    return new Response(null, { status: 404 })
  })
  try {
    for (const { name, actions, end } of cases) {
      if (!["center", "expanded"].includes(name) && process.argv.length > 2 && !process.argv.slice(2).includes(name))
        continue
      scenario = name
      watches = changes = 0
      writes.length = 0
      grant = true
      probed = false
      const url = "http://127.0.0.1:" + server.port
      const file = path.join(dir, name)
      const script = path.join(f.home, name + ".json")
      await Bun.write(script, JSON.stringify({ events: [...start, ...actions] }))
      const child = Bun.spawn(
        [
          f.rune,
          "--live",
          "--server",
          url,
          "--session",
          f.id,
          "--harness-writes",
          "--realtime",
          "--script",
          script,
          "--at",
          String(end),
          "--fps",
          "5",
          "--scale",
          "1",
          "--size",
          "1220x840",
          "--tree",
          file + ".json",
          "--snap",
          file + ".png",
        ],
        { env: await f.client(name, url), cwd: f.cwd, timeout: 90000, stdout: "ignore", stderr: "inherit" },
      )
      assert.equal(await child.exited, 0)
      const elements: { path: string; text?: string; rect: number[] }[] = (await Bun.file(file + ".json").json())
        .elements
      if (name === "center") {
        const [x, y, w, h] = elements.find((e) => e.path.includes("redcode-dialog") && e.text === "Computer Use")!.rect
        device.x = x + w / 2
        device.y = y + h / 2
        const rect = elements.find((e) => e.path.includes("redcode-dialog") && e.text === "More")!.rect
        more.x = rect[0] + rect[2] / 2
        more.y = rect[1] + rect[3] / 2
      }
      if (name === "expanded") {
        const rect = elements.find((e) => e.path.includes("redcode-dialog") && e.text === "Live activity")!.rect
        activity.x = rect[0] + rect[2] / 2
        activity.y = rect[1] + rect[3] / 2
      }
      const labels = elements
        .filter((e) => e.path.includes("redcode-dialog"))
        .map((e) => e.text)
        .filter(Boolean)
        .join(" / ")
      console.log(name, writes, labels.slice(0, 490))
      assert.ok(labels.includes("Agent Command Center"))
      assert.ok(!labels.includes("private-raw-output"))
      if (name === "devices") assert.match(labels, /test-host.*Enabled/)
      if (name === "diagnose") assert.match(labels, /Fixture ready/)
      if (name === "consent") {
        assert.match(labels, /Allow screen and input access/)
        assert.match(labels, /Allow a new codex run/)
        assert.match(labels, /Cancel.*Approve/)
      }
      if (name === "deny" || name === "default") {
        assert.match(labels, /test-host.*Enabled/)
        assert.doesNotMatch(labels, /Allow a new codex run/)
      }
      if (name === "launch") assert.match(labels, /Revoke Computer Use/)
      if (name === "problems") {
        assert.match(labels, /Failed/)
        assert.ok(!labels.includes("Observe screen"))
      }
      if (name === "running") {
        assert.match(labels, /1 running/)
        assert.match(labels, /Observe screen/)
        assert.ok(!labels.includes("browser_open"))
      }
      if (name === "offline") {
        assert.match(labels, /Activity offline/)
        assert.match(labels, /Retry now/)
        assert.doesNotMatch(labels, /No match|Live · Tool activity/)
      }
      if (name === "recover" || name === "retry") {
        assert.match(labels, /Live .*Tool activity/)
        assert.doesNotMatch(labels, /Activity offline|Retry now/)
        assert.ok(watches >= 3)
      }
      if (name === "live") {
        assert.match(labels, /claude.*run2/)
        assert.match(labels, /codex.*run1/)
      }
      if (name === "events" || name === "live") {
        assert.equal(all, name === "live")
        assert.ok(watches >= 2 && changes === 1)
        assert.match(labels, /Live/)
        assert.match(labels, /Observe screen/)
        assert.match(labels, /Completed/)
        assert.match(labels, /Failed/)
      }
      if (name === "revoke") assert.ok(!labels.includes("Revoke Computer Use"))
      assert.deepEqual(
        writes,
        name === "diagnose"
          ? ["POST /api/agent-tools/computer-use/probe"]
          : name === "launch"
            ? ["POST /api/harness/runs"]
            : name === "revoke"
              ? ["DELETE /api/harness/runs/run1/computer-use"]
              : [],
      )
    }
  } finally {
    await server.stop(true)
  }
}, 0)
