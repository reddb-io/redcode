import { relay, withDesktopFixture } from "./fixture"
import path from "node:path"
import { existsSync } from "node:fs"
import { root } from "./product"
import { strict as assert } from "node:assert"

const cmd = (t: number, text: string) => [
  { t, type: "key", cmd: true, shift: true, name: "p" },
  { t: t + 0.2, type: "type", text, every: 0.003 },
  { t: t + 0.6, type: "key", name: "Enter" },
]
const enter = (t: number) => ({ t, type: "key", name: "Enter" })
const type = (t: number, text: string) => ({ t, type: "type", text, every: 0.004 })
const tap = (t: number, label: string) => ({ t, type: "tap", key: "redcode-" + label, wait_s: 12 })
const destination = path.join(root, "target", "native-parity")
const queue = cmd(3, "Queue for multiple agents")
const rename = [
  ...cmd(3, "Find workspace files"),
  type(4.4, "entry.rctest"),
  enter(5),
  tap(6, "choice-0"),
  ...cmd(7.5, "Rename symbol across files"),
  type(9.4, "entry"),
  tap(10, "choice-0"),
  type(10.6, "runNext"),
  enter(11.2),
]
const stage = process.argv[2] || "probe"
assert.ok(["probe", "queue", "rename", "brand"].includes(stage), "Expected probe, queue, rename or brand")
await withDesktopFixture(async (f) => {
  let requests = 0
  let conflict = false
  const file = path.join(f.cwd, "entry.rctest")
  const sent: { run: string; id: string; text: string; delivery: string }[] = []
  const routes = new Set<string>()
  const service = relay(f, async (route, req) => {
    routes.add(route)
    if (route === "/api/harness")
      return Response.json({
        providers: [],
        runs: ["first", "second", "offline"].map((id, i) => ({
          id,
          driver: ["codex", "antigravity", "claude"][i],
          directory: f.cwd,
          state: ["running", "waiting", "failed"][i],
          queued: 0,
        })),
        activity: [],
      })
    if (route.startsWith("/api/harness/")) {
      const hit = route.match(/^\/api\/harness\/runs\/([^/]+)\/prompt$/)
      if (hit && req.method === "POST") {
        const body = await req.json()
        sent.push({ run: hit[1], id: body.id, text: body.text, delivery: body.delivery })
        if (hit[1] === "second" && requests++ === 0) return new Response(null, { status: 503 })
        return new Response(null, { status: 204 })
      }
      return new Response(null, { status: 403 })
    }
    if (route.endsWith("/editor-navigate")) console.log("Preview request", await req.clone().json())
    if (conflict && route.endsWith("/review-save")) {
      await Bun.write(file, "externalChange()\r\n")
    }
    return undefined
  })
  const url = "http://127.0.0.1:" + service.port
  async function play(name: string, events: object[], until: number) {
    const script = path.join(f.home, name + ".json")
    await Bun.write(script, JSON.stringify({ events }))
    const screen = path.join(destination, name)
    const env = await f.client(name, url)
    const child = Bun.spawn(
      [
        f.rune,
        "--live",
        "--server",
        url,
        ...(name === "home" || name === "new-session" ? [] : ["--session", f.id]),
        "--harness-writes",
        "--realtime",
        "--script",
        script,
        "--at",
        String(until),
        "--fps",
        "8",
        "--scale",
        "1",
        "--size",
        "1280x800",
        "--tree",
        screen + ".json",
        "--snap",
        screen + ".png",
      ],
      { env, cwd: f.cwd, stdout: "ignore", stderr: "inherit", timeout: 150000 },
    )
    assert.equal(await child.exited, 0)
    const elements = (await Bun.file(screen + ".json").json()).elements
    console.log(
      name,
      elements
        .filter((v: any) => v.path.includes("redcode-tools") && v.text)
        .map((v: any) => v.text)
        .join(" / ")
        .slice(0, 520),
    )
    return elements
  }
  try {
    await Bun.write(path.join(destination, ".fixture"), "temporary desktop test renders")
    if (stage === "brand") {
      const home = await play("home", [], 14)
      assert.ok(home.some((v: any) => v.text === "Projects"))
      assert.ok(!home.some((v: any) => v.path.includes("redcode-brand")))
      assert.ok(!existsSync(path.join(f.home, "home", "rune", "Documents", "Default Project")))
      const screen = await play("new-session", cmd(7, "New session"), 12)
      assert.ok(!existsSync(path.join(f.home, "new-session", "rune", "Documents", "Default Project")))
      assert.ok(screen.some((v: any) => v.path.includes("redcode-brand") && v.text === "Redcode"))
    }
    if (stage === "probe" || stage === "queue") {
      const first = await play("runs", queue, 6)
      assert.ok(first.some((v: any) => v.text?.includes("codex")))
      assert.ok(!first.some((v: any) => v.text?.includes("claude · failed")))
      if (stage === "queue") {
        const send = [
          ...queue,
          tap(5, "Select visible"),
          tap(5.6, "Review (2)"),
          type(6.2, "Check the updated file"),
          enter(7),
          enter(7.1),
        ]
        const report = await play("retry", [...send, tap(9, "Review (1)"), tap(9.6, "Queue for 1")], 12)
        assert.ok(JSON.stringify(report).includes("Accepted by 1 of 1"))
        assert.deepEqual(sent.map((x) => x.run).sort(), ["first", "second", "second"])
        const retry = sent.filter((x) => x.run === "second")
        assert.ok(retry[0].id && retry[0].id === retry[1].id)
        assert.ok(sent.every((x) => x.delivery === "queue" && x.text === "Check the updated file"))
        console.log("Only the unconfirmed run was retried with its original ID.")
      }
    }
    if (stage === "probe" || stage === "rename") {
      const preview = await play("preview", rename, 15)
      assert.ok(JSON.stringify(preview).includes("2 changes in 2 files"))
      if (stage === "rename") {
        const apply = [...rename, tap(14, "Apply to drafts")]
        const drafts = await play("drafts", apply, 16)
        assert.ok(JSON.stringify(drafts).includes("2 unsaved files"))
        assert.equal(Buffer.from(await Bun.file(file).arrayBuffer()).toString(), "\uFEFFentry()\r\n")
        const save = [...apply, tap(15, "choice-0"), tap(15.6, "Save draft")]
        const saved = await play("saved", save, 19)
        assert.ok(JSON.stringify(saved).includes("Saved."))
        assert.equal(Buffer.from(await Bun.file(file).arrayBuffer()).toString(), "\uFEFFrunNext()\r\n")
        assert.equal(await Bun.file(path.join(f.cwd, "second.rctest")).text(), "entry()\r\n")
        await Bun.write(file, "\uFEFFentry()\r\n")
        conflict = true
        const kept = await play("conflict", save, 19)
        assert.ok(JSON.stringify(kept).includes("File changed on disk. Your draft was kept."))
        assert.equal(await Bun.file(file).text(), "externalChange()\r\n")
        assert.equal(await Bun.file(path.join(f.cwd, "second.rctest")).text(), "entry()\r\n")
      }
    }
  } finally {
    console.log(
      "Editor routes:",
      [...routes].filter((v) => v.includes("/fs/")),
      sent.map((x) => x.run),
    )
    await service.stop(true)
  }
}, 0)
