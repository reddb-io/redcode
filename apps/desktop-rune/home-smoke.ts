// Exercise native widgets with an isolated loopback server. No desktop tools are invoked.
import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { withDesktopFixture, relay } from "./fixture"
import { root } from "./product"

type Element = { path: string; text?: string; rect: [number, number, number, number] }
const output = path.join(root, "target", "native-home")
await mkdir(output, { recursive: true })
const tap = (t: number, key: string) => ({ t, type: "tap", key: "home-" + key, wait_s: 10 })
const tests = [
  { name: "home", size: "1280x800", events: [], until: 22 },
  {
    name: "return-home",
    size: "1280x800",
    events: [
      { t: 6, type: "tap", key: "home", wait_s: 5 },
      { t: 9, type: "tap", key: "home", wait_s: 5 },
    ],
    until: 17,
  },
  { name: "details", size: "1280x1040", events: [tap(7, "runtime-details")], until: 23 },
  { name: "squares", size: "1280x1040", events: [tap(7, "runtime-details"), tap(10, "squares")], until: 22 },
  { name: "model", size: "1280x990", events: [tap(7, "toggle-charts"), tap(10, "model-0")], until: 15 },
  { name: "narrow", size: "420x880", events: [tap(6, "period-4"), tap(8, "toggle-charts")], until: 12 },
  { name: "filter", size: "960x850", events: [tap(6, "filter-1"), tap(8, "refresh-telemetry")], until: 12 },
  { name: "offline", size: "920x850", events: [], until: 10 },
  {
    name: "draft",
    size: "1280x800",
    events: [
      { t: 6, type: "key", name: "p", cmd: true, shift: true },
      { t: 6.3, type: "type", text: "New session", every: 0.004 },
      { t: 7, type: "key", name: "Enter" },
    ],
    until: 16,
  },
]
for (const test of tests) {
  if (process.argv[2] && test.name !== process.argv[2]) continue
  await withDesktopFixture(
    async (f) => {
      const periods: number[] = []
      const resources: number[] = []
      const writes: string[] = []
      const archived: string[] = []
      const gateway = relay(f, async (route, request) => {
        if (route === "/api/session" && request.method === "GET")
          archived.push(new URL(request.url).searchParams.get("archived") ?? "")
        if (route === "/api/resources") resources.push(Date.now())
        if (route === "/api/experimental/session/stats") {
          const q = new URL(request.url).searchParams
          periods.push((Number(q.get("to")) - Number(q.get("from"))) / 86400000)
        }
        if (route.includes("computer-use") || (route === "/api/session" && request.method === "POST"))
          writes.push(route)
        if (route === "/api/harness") {
          return Response.json({
            runs: [
              {
                id: "fake-1",
                driver: "codex",
                state: "waiting",
                computerUse: { hostID: "test-workstation", capabilityID: "agent-tool:computer-use" },
              },
              {
                id: "fake-2",
                driver: "acp",
                state: "closed",
                computerUse: { hostID: "old-host", capabilityID: "agent-tool:computer-use" },
              },
            ],
            providers: [],
            activity: [],
          })
        }
        if (
          test.name === "offline" &&
          ["/api/resources", "/api/system", "/api/experimental/session/stats"].includes(route)
        )
          return new Response(null, { status: 503 })
        return undefined
      })
      try {
        const url = "http://127.0.0.1:" + gateway.port
        const env = await f.client("run", url)
        const file = path.join(output, test.name)
        const script = path.join(f.home, "script.json")
        await Bun.write(script, JSON.stringify({ events: test.events }))
        const child = Bun.spawn(
          [
            f.rune,
            "--live",
            "--server",
            url,
            ...(test.name === "return-home" ? ["--session", f.id] : []),
            "--harness-writes",
            "--realtime",
            "--script",
            script,
            "--at",
            String(test.until),
            "--fps",
            "6",
            "--scale",
            "1",
            "--size",
            test.size,
            "--tree",
            file + ".json",
            "--snap",
            file + ".png",
          ],
          { cwd: f.cwd, env, stdout: "ignore", stderr: "inherit", timeout: 120000 },
        )
        assert.equal(await child.exited, 0)
        const tree: Element[] = (await Bun.file(file + ".json").json()).elements
        const panel = tree.filter((v) => v.path.includes("redcode-dashboard"))
        const texts = panel
          .map((v) => v.text)
          .filter(Boolean)
          .join(" / ")
        console.log(test.name, periods, resources.length, texts.slice(0, 740))
        assert.deepEqual(writes, [])
        if (test.name === "draft") {
          assert.equal(panel.length, 0)
          assert.ok(tree.some((v) => v.path.includes("redcode-brand")))
          assert.ok(resources.length <= 2)
          return
        }
        assert.match(texts, /Memory & Hosts/)
        if (test.name === "return-home")
          assert.ok(tree.some((v) => v.text === "Desktop performance sample" && v.path.includes("home-list-wrap")))
        if (test.name === "offline") {
          assert.match(texts, /Activity unavailable/)
          assert.match(texts, /Some runtime measurements are unavailable/)
          return
        }
        assert.equal(periods[0], 7)
        assert.match(texts, /Prompts \/ 10/)
        assert.match(texts, /Desktop \/ [\d.]+ [MG]iB/)
        assert.match(texts, /Server \/ [\d.]+ [MG]iB/)
        if (test.name === "home") {
          assert.ok(resources.length >= 2 && resources.length <= 5)
          assert.ok(resources.slice(1).every((time, i) => time - resources[i] >= 4800))
          assert.ok(archived.includes("exclude"))
          assert.match(texts, /All 1/)
          assert.ok(tree.some((v) => v.text === "Desktop performance sample"))
        }
        if (test.name === "details" || test.name === "squares") {
          assert.match(texts, /Lines/)
          assert.match(texts, /Squares/)
          assert.match(texts, /Computer Use \/ 1 bound/)
          assert.match(texts, /test-workstation/)
          assert.ok(!texts.includes("old-host"))
        }
        if (test.name === "model") {
          assert.match(texts, /Model\s+sample \/ fixture.*Select All to clear/)
          assert.ok(tree.some((v) => v.text === "Desktop performance sample"))
        }
        if (test.name === "narrow") {
          assert.ok(periods.includes(30))
          assert.match(texts, /Daily steps/)
          const outside = panel.filter((v) => v.text && (v.rect[0] < 0 || v.rect[0] + v.rect[2] > 421))
          assert.deepEqual(
            outside.map((v) => v.text),
            [],
          )
        }
        if (test.name === "filter") {
          assert.ok(periods.length >= 2)
          assert.ok(tree.some((v) => v.text === "No sessions match these filters."))
        }
      } finally {
        await gateway.stop(true)
      }
    },
    20,
    { activityDays: [6, 5, 5, 4, 3, 3, 3, 2, 1, 0] },
  )
}
