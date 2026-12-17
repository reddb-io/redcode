import assert from "node:assert/strict"
import path from "node:path"
import { relay, withDesktopFixture } from "./fixture"

// Cold launch with the same number of catalog entries as the Windows provider check.
// Keep the real plugin runtime and event loop enabled. No user profile or inference calls.
const empty = process.argv.includes("--empty-catalog")
await withDesktopFixture(
  async (f) => {
    const data = Array.from({ length: 348 }, (_, i) => ({
      providerID: "sample",
      enabled: true,
      id: i === 0 ? "fixture" : "test-" + String(i).padStart(3, "0"),
      name: "Model " + String(i).padStart(3, "0"),
    }))
    const provider = { id: "sample", name: "Sample" }
    const connections = ["one", "two"].map((id) => ({ id, label: "Account " + id, type: "credential", method: "key" }))
    const proxy = relay(f, async (route) => {
      if (empty && ["/api/model", "/api/integration", "/api/provider"].includes(route))
        return Response.json({ data: [] })
      if (empty && route === "/api/model/default") return Response.json({ data: null })
      if (route === "/api/model") return Response.json({ data })
      if (route === "/api/model/default") return Response.json({ data: data[0] })
      if (route === "/api/integration")
        return Response.json({ data: [{ ...provider, methods: [{ type: "key", label: "API key" }], connections }] })
      if (route === "/api/provider") return Response.json({ data: [{ ...provider, catalog: { status: "ready" } }] })
    })
    try {
      const url = "http://127.0.0.1:" + proxy.port
      const tap = (t: number, key: string) => ({ t, type: "tap", key, wait_s: 30 })
      const events = [
        tap(5, "model"),
        tap(6, "picker-search"),
        { t: 7, type: "type", text: "test-347", every: 0.12 },
        { t: 10, type: "key", name: "Escape" },
        tap(12, "redcode-settings"),
        tap(14, "settings-nav-providers"),
        tap(17, "settings-provider-accounts-sample"),
      ]
      const file = path.join(f.home, "responsiveness")
      await Bun.write(file + ".script", JSON.stringify({ events: empty ? events.slice(0, 3) : events }))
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
          file + ".script",
          "--at",
          "20",
          "--fps",
          "5",
          "--scale",
          "1",
          "--size",
          "1280x850",
          "--tree",
          file + ".json",
          "--snap",
          file + ".png",
        ],
        { cwd: f.cwd, env: await f.client("rune", url), stdout: "ignore", stderr: "pipe", timeout: 230000 },
      )
      const [code, log] = await Promise.all([child.exited, new Response(child.stderr).text()])
      process.stderr.write(log)
      assert.equal(code, 0)
      const { elements }: { elements: { path: string; text?: string }[] } = await Bun.file(file + ".json").json()
      if (empty) {
        assert.ok(
          elements.some((e) => e.path.endsWith("/picker-search")),
          "Search missing on an empty catalog",
        )
        assert.ok(!elements.some((e) => e.path.includes("unpaid-models-dialog")))
      } else {
        for (const { label } of connections)
          assert.ok(
            elements.some((e) => e.text === label),
            label + " missing",
          )
      }
      // The harness includes startup and forced idle frames. Budget checks use its separate
      // post-first-frame counter, and are opt-in on shared or heavily loaded build machines.
      const budget = process.env.REDCODE_TEST_MAX_SLOW_FRAMES
      if (budget !== undefined) {
        const slow = log.match(/over budget (\d+) of 100 frames after the first/)
        assert.ok(slow, "Missing 5 fps frame timing report")
        assert.ok(Number(slow[1]) <= Number(budget), "Exceeded post-startup frame budget")
      }
    } finally {
      proxy.stop(true)
    }
  },
  12,
  { activityDays: [] },
)
