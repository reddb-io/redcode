import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { relay, withDesktopFixture } from "./fixture"
import { root } from "./product"

// Derived from the navigation and child-session scenarios in Electron v0.94.3.
// All writes are confined to the fixture daemon or intercepted below.
const out = path.join(root, "target", "native-session-sidebar")
await mkdir(out, { recursive: true })
const wanted = new Set(process.argv.slice(2))
const filterCases = wanted.size > 0
await withDesktopFixture(async (f) => {
  const location = { directory: f.cwd }
  const insert = async (index: number, title: string, parentID?: string) => {
    const id = "ses_test" + String(index).padStart(21, "0")
    const created = Date.now() - (index === 0 ? 14 * 86400000 : (36 - index) * 360000)
    await f.api("/api/experimental/session/import", {
      location,
      info: {
        id,
        title,
        parentID,
        location,
        projectID: "global",
        cost: 0,
        tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
        time: { created, updated: created },
      },
      messages: [
        { id: "msg_" + String(index).padStart(24, "0"), type: "user", text: "Open " + title, time: { created } },
      ],
    })
    return id
  }
  const older = await insert(0, "Hidden by window")
  const a = await insert(1, "Release A")
  const b = await insert(2, "Release B")
  const child = await insert(3, "Inspect changelog", f.id)
  const nested = await insert(4, "Verify assets", child)
  for (let i = 5; i < 36; i++) await insert(i, "Task " + i)
  const calls: string[] = []
  const permission = { id: "per_fixture_read", action: "read", sessionID: child, metadata: { required: true } }
  let settle = false
  let reads = 0
  const proxy = relay(f, async (p) => {
    if (p === "/api/session/" + child + "/permission") {
      const data = settle && reads > 1 ? [] : [permission]
      return Response.json({ data })
    }
    if (p === "/api/attention") {
      if (settle && ++reads > 1) return Response.json({ data: [], unavailable: [] })
      return Response.json({
        data: [
          {
            session: { id: child, title: "Inspect changelog", parentID: f.id, location },
            forms: [],
            permissions: [permission],
          },
        ],
        unavailable: [],
      })
    }
    if (p.endsWith("/archive")) {
      calls.push(p)
      if (p === "/api/session/" + a + "/archive" && calls.filter((route) => route === p).length === 1)
        return new Response(null, { status: 503 })
      if (p !== "/api/session/" + a + "/archive" && p !== "/api/session/" + b + "/archive")
        return new Response(null, { status: 409 })
    }
  })
  const url = "http://127.0.0.1:" + proxy.port
  type Node = { path: string; text?: string; rect: number[] }
  const filter = "redcode-session-filter"
  const run = async (name: string, keys: string[], verify: (tree: Node[], has: (key: string) => boolean) => void) => {
    if (filterCases && !wanted.delete(name)) return
    const events = keys.map((key, i) => {
      const t = 6 + i * 2
      if (key.startsWith("type:")) return { t, type: "type", text: key.slice(5), every: 0.01 }
      if (key === "escape") return { t, type: "key", name: "Escape" }
      return { t, type: "tap", key, wait_s: 12 }
    })
    const file = path.join(out, name)
    const script = path.join(f.home, name + ".json")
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
        String(9 + keys.length * 2),
        "--fps",
        "4",
        "--scale",
        "1",
        "--size",
        "1120x800",
        "--tree",
        file + ".json",
        "--snap",
        file + ".png",
      ],
      { cwd: f.cwd, env: await f.client(name, url), stdout: "ignore", stderr: "inherit", timeout: 200000 },
    )
    assert.equal(await child.exited, 0, name)
    const nodes: Node[] = (await Bun.file(file + ".json").json()).elements
    const has = (key: string) => nodes.some((n) => n.path.endsWith("/" + key))
    verify(nodes, has)
    console.log(name, "passed")
  }
  try {
    await run("filter", [filter, "type:hidden window"], (_, has) => {
      assert.ok(has("t-" + older))
      assert.ok(!has("t-" + a) && !has("t-" + b))
      assert.ok(has("redcode-dashboard"))
      assert.ok(!has("home-tip"))
    })
    await run("family", ["redcode-subagents", filter, "type:desktop assets"], (nodes, has) => {
      for (const id of [f.id, child, nested]) assert.ok(has("redcode-member-" + id), id)
      assert.ok(!has("redcode-member-" + a))
      assert.ok(nodes.some((n) => n.text === "Needs input"))
      assert.ok(
        nodes.some((n) => n.text === "Needs me 1"),
        "Home should count a pending family once",
      )
    })
    settle = true
    await run(
      "settled",
      ["redcode-subagents", filter, "type:desktop assets", "redcode-subagents-refresh"],
      (nodes, has) => {
        assert.equal(reads, 2)
        assert.ok(has("redcode-member-" + child) && !nodes.some((n) => n.text === "Needs input"))
        assert.ok(nodes.some((n) => n.text === "Needs me 0"))
      },
    )
    settle = false
    await run("return", ["redcode-subagents", "redcode-by-project"], (_, has) => {
      assert.ok(has("redcode-select") && !has("redcode-subagents-refresh"))
      assert.ok(!has("t-" + older) && has("t-ses_test" + String(35).padStart(21, "0")))
    })
    await run("open", ["redcode-subagents", "redcode-member-" + nested], (nodes, has) => {
      assert.ok(!has("redcode-dashboard"))
      assert.ok(nodes.some((n) => n.text?.includes("Open Verify assets")))
    })
    await run("select", [filter, "type:release", "redcode-select", "redcode-select-all", "t-" + b], (nodes, has) => {
      assert.ok(has("sidebar-selection-bar") && has("redcode-dashboard"))
      assert.ok(nodes.some((n) => n.path.includes("sidebar-selection-bar") && n.text?.includes("1")))
      assert.ok(!has("t-" + f.id))
    })
    assert.deepEqual(calls, [])
    const archive = "sidebar-selection-archive"
    const confirm = "redcode-confirm-archive"
    const both = [filter, "type:release", "redcode-select", "redcode-select-all", archive]
    await run("cancel", [...both, "redcode-cancel-archive"], (nodes, has) => {
      assert.ok(has("sidebar-selection-bar") && !has(confirm))
      assert.ok(nodes.some((n) => n.path.includes("sidebar-selection-bar") && n.text?.includes("2")))
      assert.deepEqual(calls, [])
    })
    await run(
      "guard",
      [filter, "type:desktop performance", "redcode-select", "redcode-select-all", archive, confirm],
      (_, has) => {
        assert.ok(has("redcode-batch-result") && has("t-" + f.id))
        assert.deepEqual(calls, [], "Do not archive roots with a pending child")
      },
    )
    await run("retry", [...both, confirm, archive, confirm], (_, has) => {
      assert.deepEqual(calls.toSorted(), [a, a, b].map((id) => "/api/session/" + id + "/archive").toSorted())
      assert.ok(has("redcode-session-empty") && !has("sidebar-selection-bar"))
      assert.ok(has("redcode-dashboard"))
    })
    assert.equal(wanted.size, 0, "Unknown scenarios: " + [...wanted].join(", "))
  } finally {
    proxy.stop(true)
  }
}, 2)
