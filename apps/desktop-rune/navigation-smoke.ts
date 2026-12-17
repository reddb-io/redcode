// Drive the actual native shell against an isolated service. Capture only fixture data.
import assert from "node:assert/strict"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { withDesktopFixture } from "./fixture"
import { root } from "./product"

type Element = {
  path: string
  text?: string
  label?: string
  expanded?: boolean
  rect: [number, number, number, number]
}
const output = path.join(root, "target", "native-navigation")
await mkdir(output, { recursive: true })

const tests = [
  { name: "home", keys: [] },
  { name: "session", keys: ["sidebar-toggle"], session: true },
  { name: "restart", keys: [], profile: "session" },
  { name: "resize", keys: ["redcode-by-attention"], drag: 48, width: 320 },
  { name: "restore-width", keys: ["sidebar-toggle", "sidebar-toggle"], profile: "resize", width: 320 },
  { name: "minimum", keys: [], drag: -110, width: 208, size: "960x850" },
  { name: "maximum", keys: [], drag: 180, width: 400 },
  { name: "select", keys: ["sample"] },
  { name: "keyboard", keys: ["shortcut"] },
  { name: "search", keys: ["redcode-search"], session: true },
  { name: "options", keys: ["redcode-session-options"] },
  { name: "reopen", keys: ["sidebar-toggle", "sidebar-toggle", "redcode-by-attention", "home"], session: true },
  { name: "server", keys: ["redcode-server"] },
  { name: "settings", keys: ["redcode-server", "redcode-settings"] },
  { name: "draft", keys: ["redcode-new-session"] },
  { name: "agents", keys: ["redcode-agents"] },
  { name: "narrow", keys: [], size: "420x880" },
]
const group = process.argv.slice(2)
if (group.length) assert.ok(group.every((name) => tests.some((test) => test.name === name)))
await withDesktopFixture(
  async (f) => {
    for (const test of tests) {
      if (
        group.length &&
        !group.includes(test.name) &&
        !tests.some((t) => group.includes(t.name) && t.profile === test.name)
      )
        continue
      const env = await f.client(test.profile ?? test.name, f.url)
      const file = path.join(output, test.name)
      const script = path.join(f.home, "script.json")
      const events: object[] = test.keys.map((key, i) => {
        const t = 5 + i * 2
        if (key === "shortcut") return { t, type: "key", name: "b", cmd: true, shift: true }
        return { t, type: "tap", key: key === "sample" ? "t-" + f.id : key, wait_s: 6 }
      })
      if (test.drag)
        events.push({ t: 5 + events.length * 2, type: "drag", key: "sidebar-resize", dx: test.drag, dy: 0, dur: 0.8 })
      await Bun.write(script, JSON.stringify({ events }))
      const child = Bun.spawn(
        [
          f.rune,
          "--live",
          "--server",
          f.url,
          ...(test.session ? ["--session", f.id] : []),
          "--harness-writes",
          "--realtime",
          "--script",
          script,
          "--at",
          String(9 + events.length * 2),
          "--fps",
          "5",
          "--scale",
          "1",
          "--size",
          test.size ?? "1280x800",
          "--tree",
          file + ".json",
          "--snap",
          file + ".png",
        ],
        { cwd: f.cwd, env, stdout: "ignore", stderr: "inherit", timeout: 300000 },
      )
      assert.equal(await child.exited, 0, test.name)
      const tree: Element[] = (await Bun.file(file + ".json").json()).elements
      const at = (key: string) => tree.find((e) => e.path.endsWith("/" + key))
      const rail = at("redcode-rail-slot")
      const panel = at("main-content")
      const toggle = at("sidebar-toggle")
      console.log(test.name, rail?.rect, panel?.rect, toggle?.rect)
      if (test.name === "narrow") {
        assert.ok(!rail && !at("redcode-session-header"))
        assert.ok(at("redcode-dashboard"))
        continue
      }
      assert.ok(rail && panel && toggle)
      const [x, , width] = rail.rect
      assert.equal(x, 0)
      assert.equal(width, 76)
      const collapsed = ["session", "restart", "keyboard"].includes(test.name)
      assert.equal(toggle.expanded, !collapsed)
      assert.equal(toggle.label, collapsed ? "Show sessions" : "Hide sessions")
      assert.equal(panel.rect[0], width + (collapsed ? 0 : (test.width ?? 272)))
      assert.ok(Math.abs(toggle.rect[0] + toggle.rect[2] / 2 - panel.rect[0]) <= 1)
      for (const name of ["Home", "Server", "Agents", "Settings", "Help"]) {
        const items = tree.filter((e) => e.path.includes("/redcode-rail-items/") && e.text === name)
        assert.equal(items.length, 1, name)
        assert.ok(items[0].rect[0] >= x && items[0].rect[0] + items[0].rect[2] <= width)
      }
      if (!collapsed) {
        assert.ok(at("redcode-session-header") && at("redcode-by-attention") && at("redcode-by-project"))
        assert.ok(at("redcode-session-filter") && at("redcode-subagents") && at("redcode-select"))
        assert.ok(tree.some((e) => e.path.includes("/sidebar/") && e.text === "Desktop performance sample"))
      }
      if (test.name === "home" || test.name === "reopen") assert.ok(at("redcode-dashboard"))
      if (test.name === "search")
        assert.ok(tree.some((e) => e.path.includes("/switcher-results/") && e.text === "Desktop performance sample"))
      if (test.name === "options") {
        assert.ok(tree.some((e) => e.text?.startsWith("Group by") && e.text.endsWith("Project")))
        assert.ok(tree.some((e) => e.text?.startsWith("Sort by")))
      }
      if (["reopen", "resize", "restore-width"].includes(test.name))
        assert.ok(tree.some((e) => e.path.includes("/sidebar/") && e.text === "Read"))
      if (test.name === "select") {
        assert.ok(!at("redcode-dashboard"))
        assert.ok(tree.some((e) => e.text?.includes("Review the next workspace change (18).")))
      }
      if (test.name === "session" || test.name === "draft") assert.ok(!at("redcode-dashboard"))
      if (test.name === "draft") assert.ok(tree.some((e) => e.path.includes("redcode-brand")))
      if (test.name === "server" || test.name === "settings") {
        assert.ok(!at("redcode-dashboard"))
        assert.equal(
          tree.some((e) => e.text === "Manage server connections"),
          test.name === "server",
        )
        assert.ok(tree.some((e) => e.text === "Preferences"))
      }
      if (test.name === "agents") {
        assert.ok(at("agents-workspace") && !at("redcode-dashboard"))
        assert.ok(tree.some((e) => e.text === "Sessions Fleet"))
      }
    }
  },
  20,
  { activityDays: [6, 5, 5, 4, 3, 3, 3, 2, 1, 0] },
)
