import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { pathToFileURL } from "node:url"
import { relay, withDesktopFixture } from "./fixture"
import { root } from "./product"
const out = path.join(root, "target", "native-turns")
await mkdir(out, { recursive: true })
const wanted = new Set(process.argv.slice(2))
const filterCases = wanted.size > 0
await withDesktopFixture(async (f) => {
  const base = "/api/session/" + f.id
  const rootPath = "/api/experimental/intelligence"
  const inbox = async () => (await f.api(base + "/inbox")).data
  for (const [i, text] of ["First follow-up", "Second follow-up"].entries()) {
    await f.api(base + "/prompt", { id: "msg_" + String(i).padStart(26, "0"), text, delivery: "queue", resume: false })
  }
  assert.equal((await inbox()).length, 2)
  // Use the daemon for local state and intercept paid requests and fault scenarios.
  const gpui = wanted.has("gpui")
  const settings = {
    enabled: false,
    onboarding: "pending",
    principal: { providerID: "sample", id: "fixture" },
    evaluator: { transport: "openrouter", model: "old", credentialID: "cred_a", baseURL: "https://example.invalid" },
  }
  const init = await fetch(new URL(rootPath, f.url), {
    method: "PUT",
    headers: { authorization: f.authorization, "Content-Type": "application/json" },
    body: JSON.stringify({ settings }),
  })
  assert.equal(init.status, 200)
  let scenario = gpui ? "gpui" : ""
  let probes = 0,
    writes = 0,
    admissions = 0,
    interrupts = 0,
    reversions = 0,
    sessions = 0
  let promotions = 0
  const deliveries: string[] = []
  const proxy = relay(f, async (p, req) => {
    if (gpui && p.startsWith(base + "/inbox/") && req.method === "PATCH") {
      assert.deepEqual(await req.json(), { delivery: "steer" })
      promotions++
      return new Response(null, { status: 409 })
    }
    // Simulate 3 possible races: already idle, a different last message, and an unanswered prompt.
    if (gpui && p === base + "/interrupt") return Response.json({ interrupted: ++interrupts > 1 })
    if (gpui && p === base + "/message" && interrupts > 0 && new URL(req.url).searchParams.get("limit") === "1") {
      return Response.json({
        data: [{ type: "user", id: interrupts === 2 ? "msg_newer" : "msg_interrupted", text: "Take back" }],
      })
    }
    if (gpui && p === base + "/revert/stage") {
      assert.deepEqual(await req.json(), { messageID: "msg_interrupted", files: false })
      reversions++
      return Response.json({})
    }
    if (gpui && p === "/api/session" && req.method === "POST") {
      sessions++
      return new Response(null, { status: 409 })
    }
    if (gpui && req.method === "POST" && p.includes("/worktree")) return new Response(null, { status: 503 })
    if (p === rootPath + "/models")
      return Response.json({
        models: Array.from({ length: 32 }, (_, i) => ({ id: "sample-" + i, name: "Evaluator " + i })),
        manual: false,
      })
    if (p === rootPath + "/probe") {
      const selected = (await req.json()).evaluator
      assert.equal(selected.credentialID, "cred_a")
      assert.equal(selected.model, "sample-24")
      probes++
      return Response.json({ ok: gpui ? probes > 1 : scenario === "verified", message: "Synthetic probe" })
    }
    if (p === rootPath && req.method === "PUT") writes++
    if (p.endsWith("/prompt")) {
      const body = await req.clone().json()
      if (gpui && ["Deferred request", "Interrupt request"].includes(body.text)) {
        if (body.text === "Deferred request")
          assert.deepEqual(body.files, [{ name: "note.txt", uri: "file:///C:/example%20folder/note.txt" }])
        deliveries.push(body.delivery)
        return Response.json({ accepted: true })
      }
      if (body.resume !== false) return new Response(null, { status: 409 })
      if ((scenario === "rollback" || gpui) && ++admissions === 2) return new Response(null, { status: 503 })
    }
  })
  const url = "http://127.0.0.1:" + proxy.port
  type Node = { path: string; text?: string; rect: number[] }
  if (wanted.delete("gpui")) {
    try {
      const exe = process.env.REDCODE_TEST_GPUI
      assert.ok(exe, "Set REDCODE_TEST_GPUI to the GPUI test executable built with cargo test --no-run.")
      const proc = Bun.spawn([exe, "--ignored", "tests_turns::native_turn_round_trip", "--nocapture"], {
        cwd: f.cwd,
        env: { ...(await f.client("gpui-turns", url)), REDCODE_TEST_TURNS_URL: url, REDCODE_TEST_TURNS_ID: f.id },
        stdout: "inherit",
        stderr: "inherit",
        timeout: 90000,
      })
      assert.equal(await proc.exited, 0)
      assert.equal((await inbox()).length, 0)
      assert.equal(writes, 1)
      assert.equal(probes, 2)
      assert.equal(reversions, 1)
      assert.equal(interrupts, 3)
      assert.equal(sessions, 0)
      assert.equal(promotions, 1)
      assert.deepEqual(deliveries, ["queue", "steer"])
      assert.equal(wanted.size, 0)
    } finally {
      proxy.stop(true)
    }
    return
  }
  const menu = "redcode-composer-settings"
  const choose = (n: number) => "redcode-choice-" + n
  const run = async (
    name: string,
    keys: string[],
    verify: (
      has: (text: string) => boolean,
      rows: string[],
      status: { effective: { source: string }; settings: typeof settings },
    ) => void,
  ) => {
    if (filterCases && !wanted.delete(name)) return
    scenario = name
    admissions = 0
    const before = (await inbox()).map((item: { payload: { text: string } }) => item.payload.text)
    const events = keys.map((key, i) => {
      const t = 3 + i * 1.3
      if (key === "reorder") return { t, type: "drag", key: "reorder", dx: 0, dy: 34, dur: 0.8 }
      if (key.startsWith("type:")) return { t, type: "type", text: key.slice(5), every: 0.01 }
      if (key === "enter") return { t, type: "key", name: "Enter" }
      if (key === "end") return { t, type: "key", name: "End" }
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
        "--session",
        f.id,
        "--harness-writes",
        "--realtime",
        "--script",
        script,
        "--at",
        String(5 + keys.length * 1.3),
        "--fps",
        "4",
        "--scale",
        "1",
        "--size",
        "1280x850",
        "--tree",
        file + ".json",
        "--snap",
        file + ".png",
      ],
      {
        cwd: f.cwd,
        env: await f.client(
          ["restart", "preference"].includes(name) ? "delivery" : ["draft", "reopen"].includes(name) ? "writing" : name,
          url,
        ),
        stdout: "ignore",
        stderr: "inherit",
        timeout: 200000,
      },
    )
    assert.equal(await child.exited, 0, name)
    const nodes: Node[] = (await Bun.file(file + ".json").json()).elements
    const has = (key: string) => nodes.some((n) => n.path.endsWith("/" + key))

    const rows = (await inbox()).map((item: { payload: { text: string } }) => item.payload.text)
    const status = await f.api(rootPath + "?sessionID=" + f.id)
    verify((text) => has(text) || nodes.some((n) => n.text === text), rows, status)
    if (name === "remove" || name === "undo") assert.deepEqual(rows, before.slice(1))
    console.log(name, "passed")
  }
  try {
    const original = ["First follow-up", "Second follow-up"]
    await run("mode", [menu, choose(4)], (has, _, s) => {
      assert.ok(has("Single · selected"))
      assert.deepEqual(s.effective, { reasoning: "single", source: "session" })
    })
    await run("reset", [menu, choose(3)], (has, _, s) => {
      assert.ok(has("Use default · selected"))
      assert.equal(s.effective.source, "default")
    })
    await run("preference", [menu, choose(0)], (has) => assert.ok(has("Queue · default")))
    await run("restart", [menu], (has) => assert.ok(has("Queue · default")))
    await run("permissions", [menu, choose(2), choose(0)], (has) => assert.ok(has("Ask first · review permissions")))
    const pick = [menu, choose(7), "type:sample-24", choose(24), choose(1)]
    await run("rejected", pick, (has, _, s) => {
      assert.ok(has("Verification failed. Settings unchanged."))
      assert.equal(writes, 0)
      assert.equal(s.settings.evaluator.model, "old")
    })
    await run("verified", pick, (has, _, s) => {
      assert.ok(has("System One verified and saved."))
      assert.equal(writes, 1)
      assert.deepEqual(s.settings, { ...settings, evaluator: { ...settings.evaluator, model: "sample-24" } })
    })
    await run("draft", ["prompt", "type:Saved draft"], (has) => assert.ok(has("Saved draft")))
    await run("reopen", [], (has) => assert.ok(has("Saved draft")))
    await run(
      "draft-tabs",
      ["prompt", "type:Draft A", "redcode-new-session", "prompt", "type:Draft B", "t-" + f.id],
      (has) => {
        assert.ok(has("Draft A"))
        assert.ok(!has("Draft B"))
      },
    )
    await run("reorder", ["reorder"], (_, rows) => assert.deepEqual(rows, original.toReversed()))
    await run("restore-order", ["reorder"], (_, rows) => assert.deepEqual(rows, original))
    await run("cancel", ["prompt", "type:Keep draft", "edit-0", "escape"], (has, rows) => {
      assert.ok(has("Keep draft"))
      assert.deepEqual(rows, original)
    })
    const edit = ["prompt", "type:Keep draft", "edit-0", "end", "type: revised", "enter"]
    await run("rollback", edit, (_, rows) => {
      assert.ok(admissions >= 2)
      assert.deepEqual(rows, original)
    })
    await run("edit", edit, (has, rows) => {
      assert.ok(has("Keep draft"))
      assert.deepEqual(rows, ["First follow-up revised", "Second follow-up"])
    })
    await run("undo", ["undo-0"], (has, rows) => {
      assert.ok(has("First follow-up revised") || has("First follow-up"))
      assert.deepEqual(rows, ["Second follow-up"])
    })
    await run("remove", ["remove-0"], (_, rows) => assert.ok(rows.length <= 1))
    if (!filterCases || wanted.has("rich-edit")) {
      const index = (await inbox()).length
      const note = path.join(f.cwd, "selected note.txt")
      await Bun.write(note, "first\nselected\nthird\n")
      const uri = pathToFileURL(note).href + "?start=2&end=2"
      const data = Buffer.from("second note").toString("base64")
      const png = Buffer.from(
        await Bun.file(path.join(root, "packages/design-system/platform/icon-192.png")).arrayBuffer(),
      ).toString("base64")
      await f.api(base + "/prompt", {
        delivery: "queue",
        resume: false,
        text: "Review\nThe user made the following comment regarding line 2 of " + note + ": Only once",
        metadata: {
          displayText: "Review",
          comments: [
            {
              path: note,
              comment: "Only once",
              origin: "review",
              selection: { startLine: 2, endLine: 2, startChar: 0, endChar: 0 },
            },
          ],
          attachments: [],
        },
        files: [
          { name: "selected note.txt", uri },
          { name: "inline.txt", uri: "data:text/plain;base64," + data },
          { name: "shot.png", uri: "data:image/png;base64," + png },
        ],
      })
      await run("rich-edit", ["edit-" + index, "end", "type: updated", "enter"], (_, rows) => {
        assert.equal(rows.length, index + 1)
        assert.ok(rows[index].startsWith("Review updated"))
        assert.equal(rows[index].split("Only once").length, 2)
      })
      const { payload } = (await inbox())[index]
      assert.equal(payload.metadata.displayText, "Review updated")
      assert.equal(payload.metadata.comments.length, 1)
      assert.equal(payload.metadata.comments[0].selection.startLine, 2)
      assert.equal(payload.files.length, 3)
      assert.ok(payload.files.some((v: { source: { uri?: string } }) => v.source.uri === uri))
      assert.ok(payload.files.some((v: { data: string }) => v.data === data))
      assert.ok(payload.files.some((v: { data: string }) => v.data === png))
    }
    assert.equal(wanted.size, 0, "Unknown scenarios: " + [...wanted].join(", "))
  } finally {
    proxy.stop(true)
  }
}, 2)
