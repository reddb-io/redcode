// Explicit, billable native acceptance. Use only the active connection on the registered local service.
// An isolated sidebar and profile keep unrelated conversation titles and settings out of artifacts.
import assert from "node:assert/strict"
import { tmpdir } from "node:os"
import { mkdtemp, mkdir, unlink, rmdir } from "node:fs/promises"
import path from "node:path"
import { pathToFileURL } from "node:url"
import { relay, withDesktopFixture } from "./fixture"
import { root } from "./product"

const [client, providerID, id] = process.argv.slice(2)
assert.ok(["rune", "gpui"].includes(client) && providerID && id, "Choose a client, provider and model")
const reg = await Bun.file(
  process.env.REDCODE_SERVICE_FILE || path.join(process.env.USERPROFILE!, ".red/code/state/service.json"),
).json()
const origin = new URL(reg.url)
if (origin.hostname === "0.0.0.0") origin.hostname = "127.0.0.1"
assert.ok(["127.0.0.1", "localhost", "[::1]"].includes(origin.hostname))
const authorization = "Basic " + Buffer.from("opencode:" + reg.password).toString("base64")
async function local(route: string, method = "GET", body?: unknown) {
  assert.ok(route.startsWith("/api/"))
  const res = await fetch(new URL(route, origin), {
    method,
    redirect: "error",
    headers: { authorization, "content-type": "application/json" },
    body: body ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(route.endsWith("/prompt") ? 75000 : 180000),
  })
  return res
}
async function api(route: string, body?: unknown) {
  const r = await local(route, body ? "POST" : "GET", body)
  if (!r.ok && route.endsWith("/prompt")) console.log("Admission rejected", (await r.json()).message?.slice(0, 300))
  assert.ok(r.ok, route.split("?")[0] + " HTTP " + r.status)
  return r.json().catch(() => null)
}
const out = path.join(root, "target/native-context")
await mkdir(out, { recursive: true })
const file = path.join(out, client + "-" + id.replaceAll(/[^a-zA-Z0-9]/g, "-"))
await withDesktopFixture(async (f) => {
  const directory = await mkdtemp(path.join(tmpdir(), "rc-attachment-"))
  const location = { directory }
  console.log("Checking the model catalog")
  const models = (await api("/api/model?directory=" + encodeURIComponent(directory))).data.filter(
    (m: { id: string; providerID: string; enabled: boolean }) =>
      m.id === id && m.providerID === providerID && m.enabled,
  )
  assert.equal(models.length, 1, "Choose an enabled model")
  const model = { providerID, id }
  const permissions = [{ action: "*", resource: "*", effect: "deny" }]
  console.log("Creating the isolated session")
  const sid = (await api("/api/session", { location, title: "Attachment context validation", permissions })).data.id
  const base = "/api/session/" + sid
  const prompt =
    "Read both notes and the review comment. Inspect the image. Return exactly five space-separated words in one line (three marker codes copied exactly in UPPERCASE, the color of the large letter in English, the large capital letter). Do not use tools."
  const markers = ["INK", "LINE", "NOTE"].map((s) => s + crypto.randomUUID().slice(0, 6).toUpperCase())
  const note = path.join(directory, "proof note.txt")
  await Bun.write(note, "First line\nLine marker " + markers[1] + "\nLast line\n")
  const comment = "Review marker " + markers[2]
  const source = pathToFileURL(note).href + "?start=2&end=2"
  const png = Buffer.from(
    await Bun.file(path.join(root, "packages/design-system/platform/icon-192.png")).arrayBuffer(),
  ).toString("base64")
  const files = [
    { uri: "data:text/plain;base64," + Buffer.from("Ink marker " + markers[0]).toString("base64"), name: "note.txt" },
    { uri: source, name: "proof note.txt" },
    { uri: "data:image/png;base64," + png, name: "shot.png" },
  ]
  let withdrawn = 0,
    sent = 0,
    accepted = false
  let proxy: ReturnType<typeof relay> | undefined
  try {
    assert.deepEqual((await api(base)).data.permissions, permissions, "Session tools must be disabled")
    console.log("Selecting the session model")
    await api(base + "/model", { model })
    await api(base + "/prompt", {
      text: prompt + "\nThe user made the following comment regarding line 2 of " + note + ": " + comment,
      files,
      metadata: {
        displayText: prompt,
        comments: [
          { path: note, comment, origin: "review", selection: { startLine: 2, startChar: 0, endLine: 2, endChar: 0 } },
        ],
        attachments: [],
      },
      delivery: "queue",
      resume: false,
    })
    console.log("Seeded")
    const queued = (await api(base + "/inbox")).data
    assert.equal(queued.length, 1)
    assert.equal(queued[0].payload.files.length, 3)
    // Only expose the synthetic workspace and selected catalog entry to the test process.
    await f.api("/api/experimental/session/import", {
      location,
      info: {
        id: sid,
        title: "Attachment context validation",
        location,
        projectID: "global",
        model,
        cost: 0,
        tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
        time: { created: Date.now(), updated: Date.now() },
      },
      messages: [],
    })
    proxy = relay(f, async (p, req) => {
      if (p === "/api/model") return Response.json({ data: models })
      if (p === "/api/model/default") return Response.json({ data: models[0] })
      if (p !== base && !p.startsWith(base + "/")) return
      const route = p.slice(base.length)
      if (req.method === "GET" && ["", "/inbox", "/message", "/status"].includes(route))
        return local(p + new URL(req.url).search)
      if (req.method === "DELETE" && route === "/inbox/" + queued[0].id) {
        withdrawn++
        return local(p, "DELETE")
      }
      if (req.method === "POST" && route === "/prompt") {
        const b = await req.json()
        sent++
        console.log("Request", client, {
          files: b.files?.map((f: { name: string }) => f.name),
          comments: b.metadata?.comments?.length,
          display: b.metadata?.displayText === prompt,
          marker: b.text.includes(markers[2]),
        })
        assert.equal(sent, 1)
        assert.equal(withdrawn, 1)
        assert.equal(b.files?.length, 3)
        assert.equal(b.files[0].uri, source)
        assert.ok(b.files.some((v: { uri: string }) => v.uri === files[0].uri))
        assert.ok(b.files.some((v: { uri: string }) => v.uri === files[2].uri))
        assert.equal(b.metadata?.comments?.length, 1)
        assert.equal(b.metadata.comments[0].selection.startLine, 2)
        assert.equal(b.metadata.displayText, prompt)
        assert.equal(b.text.split(markers[2]).length, 2)
        const res = await local(p, "POST", b)
        accepted = res.ok
        return res
      }
    })
    const url = "http://127.0.0.1:" + proxy.port
    const env = await f.client("context-" + client, url)
    if (client === "rune") {
      const script = path.join(f.home, "context.json")
      await Bun.write(script, JSON.stringify({ events: [{ t: 4, type: "tap", key: "undo-0", wait_s: 10 }] }))
      const render = async (send: boolean) => {
        if (send)
          await Bun.write(
            script,
            JSON.stringify({
              events: [
                { t: 4, type: "tap", key: "prompt", wait_s: 10 },
                { t: 5, type: "key", name: "Enter" },
              ],
            }),
          )
        const child = Bun.spawn(
          [
            f.rune,
            "--live",
            "--server",
            url,
            "--session",
            sid,
            "--harness-writes",
            "--realtime",
            "--script",
            script,
            "--at",
            send ? "22" : "12",
            "--fps",
            "4",
            "--scale",
            "1",
            "--size",
            "1280x850",
            "--tree",
            file + (send ? "-sent" : "") + ".json",
            "--snap",
            file + (send ? "-sent" : "") + ".png",
          ],
          { env, cwd: f.cwd, stdout: "ignore", stderr: "inherit", timeout: 160000 },
        )
        assert.equal(await child.exited, 0)
      }
      await render(false)
      assert.equal(withdrawn, 1)
      const nodes = (await Bun.file(file + ".json").json()).elements
      assert.ok(
        nodes.some((n: { text: string }) => n.text === prompt),
        "The visible prompt must exclude generated notes",
      )
      await render(true)
    } else {
      const exe = process.env.REDCODE_TEST_GPUI
      assert.ok(exe)
      const child = Bun.spawn([exe, "--ignored", "tests_turns::real_attachment_round_trip", "--nocapture"], {
        cwd: f.cwd,
        env: {
          ...env,
          REDCODE_TEST_CONTEXT_PREFS: path.join(f.home, "round-trip.json"),
          REDCODE_TEST_TURNS_URL: url,
          REDCODE_TEST_TURNS_ID: sid,
        },
        stdout: "inherit",
        stderr: "inherit",
        timeout: 120000,
      })
      assert.equal(await child.exited, 0)
    }
    assert.equal(sent, 1)
    assert.ok(accepted, "Prompt was rejected")
    let result
    const until = Date.now() + 60000
    while (Date.now() < until) {
      const data = (await api(base + "/message?limit=8")).data
      if (data.some((v: { content?: { type: string }[] }) => v.content?.some((c) => c.type === "tool")))
        throw Error("Tool use invalidates the attachment proof")
      const answer = data.find((v: { type: string }) => v.type === "assistant")
      if (answer?.error) throw Error("Model generation failed " + String(answer.error.name ?? ""))
      const text =
        answer?.content
          ?.filter((v: { type: string }) => v.type === "text")
          .map((v: { text: string }) => v.text)
          .join(" ") ?? ""
      if (text && answer.time?.completed) {
        const user = data.find((v: { type: string }) => v.type === "user")
        const stored = user?.files ?? []
        const inline = (name: string) => stored.find((f: { name: string }) => f.name === name)
        assert.equal(stored.length, 3)
        assert.ok(Buffer.from(inline("note.txt").data, "base64").toString().includes(markers[0]))
        assert.ok(Buffer.from(inline("proof note.txt").data, "base64").toString().includes(markers[1]))
        assert.equal(inline("proof note.txt").source.uri, source)
        assert.ok(inline("shot.png").data === png, "Image changed in storage")
        assert.equal(user.metadata.displayText, prompt)
        assert.equal(user.metadata.comments[0].comment, comment)
        assert.equal(user.text.split(markers[2]).length, 2)
        result = {
          stored: true,
          tools: false,
          model: answer.model?.id,
          provider: answer.model?.providerID,
          read: markers.map((m) => text.includes(m)),
          image: /\bR\b/i.test(text) && /black/i.test(text),
        }
        break
      }
      await Bun.sleep(1000)
    }
    console.log(client, result)
    assert.equal(result?.provider, providerID)
    assert.equal(result?.model, id)
    assert.deepEqual(result?.read, [true, true, true])
    assert.equal(result?.image, true)
    await Bun.write(file + "-proof.json", JSON.stringify({ client, withdrawn, sent, ...result }, null, 2))
  } finally {
    proxy?.stop(true)
    try {
      for (let i = 0; ; i++) {
        const res = await local(base + "/archive", "POST", { archived: true })
        if (res.ok) break
        if (res.status === 409 && i === 0 && accepted) await local(base + "/interrupt", "POST", {})
        if (res.status !== 409 || i >= 25)
          throw Error("Could not archive synthetic session " + sid + " HTTP " + res.status)
        await Bun.sleep(1000)
      }
    } finally {
      await unlink(note).catch(() => {})
      await rmdir(directory).catch(() => {})
    }
  }
}, 0)
