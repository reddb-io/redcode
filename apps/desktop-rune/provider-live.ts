// Explicit opt-in. Sends one short, billable request using an existing connection.
// The client only sees one sanitized provider, its models and a disposable conversation.
import assert from "node:assert/strict"
import path from "node:path"
import { relay, withDesktopFixture, type Fixture } from "./fixture"

const cases = process.argv.slice(2)
assert.ok(cases.length > 0 && cases.length % 3 === 0, "Choose a client, provider and model per case")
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
    signal: AbortSignal.timeout(route.endsWith("/prompt") ? 75000 : 420000),
  })
  return res
}
async function api(route: string, body?: unknown) {
  const r = await local(route, body ? "POST" : "GET", body)
  assert.ok(r.ok, route.split("?")[0] + " HTTP " + r.status)
  return r.json().catch(() => null)
}
assert.equal(origin.protocol, "http:")
async function check(f: Fixture, client: string, providerID: string, id: string) {
  assert.ok(["rune", "gpui"].includes(client) && id)
  assert.match(providerID, /^[a-zA-Z0-9_-]+$/)
  console.log("Starting", client, providerID, id)
  const location = { directory: f.cwd }
  const folder = "?location%5Bdirectory%5D=" + encodeURIComponent(f.cwd)
  const info = async () => {
    const r = await api("/api/integration/" + providerID + folder)
    const entry = r.data ?? r
    const active = entry.connections.find((c: { type: string }) => c.type === "credential")
    assert.ok(active?.id, "No saved connection")
    return { id: active.id, method: active.method, name: entry.name }
  }
  const account = await info()
  const verify = async () => assert.ok((await info()).id === account.id, "Account changed")
  const integration = {
    id: providerID,
    name: account.name,
    connections: [{ id: "active", type: "credential", method: account.method, label: "Active account" }],
    methods: [],
  }
  async function catalog() {
    const items = await api("/api/provider" + folder)
    const { id, name, catalog, integrationID } = (items.data ?? items).find((v: { id: string }) => v.id === providerID)
    const list = await api("/api/model" + folder)
    const models = (list.data ?? list).filter(
      (m: { enabled: boolean; providerID: string }) => m.enabled && m.providerID === providerID,
    )
    return { provider: { id, name, catalog, integrationID }, models }
  }
  let data = await catalog()
  const seed = data.models.find((m: { id: string }) => m.id !== id)
  assert.ok(
    seed && data.models.some((m: { id: string }) => m.id === id),
    "Need two enabled models, including the requested ID",
  )
  const model = { providerID, id: seed.id }
  console.log(client, providerID, id, data.models.length, "enabled models", data.provider.catalog?.status ?? "static")
  const permissions = [{ action: "*", resource: "*", effect: "deny" }]
  const title = "Native provider picker validation"
  const sid = (await api("/api/session", { title, permissions, location })).data.id
  const base = "/api/session/" + sid
  const marker = "RC" + crypto.randomUUID().slice(0, 7).toUpperCase()
  const prompt = "Reply with exactly " + marker + " and nothing else. Do not use tools."
  let proxy: ReturnType<typeof relay> | undefined
  let sent = 0,
    accepted = false,
    refresh = 0
  try {
    assert.deepEqual((await api(base)).data.permissions, permissions)
    await api(base + "/model", { model })
    await f.api("/api/experimental/session/import", {
      location,
      info: {
        id: sid,
        title,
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
      if (p === "/api/model") return Response.json({ data: data.models })
      if (p === "/api/model/default") return Response.json({ data: seed })
      if (p === "/api/integration") return Response.json({ data: [integration] })
      if (p === "/api/integration/" + providerID && req.method === "GET") {
        await verify()
        return Response.json({ data: integration })
      }
      if (p === "/api/provider") return Response.json({ data: [data.provider] })
      if (p === "/api/provider/" + providerID + "/refresh" && req.method === "POST") {
        assert.equal(++refresh, 1)
        await verify()
        const result = await local(p + folder, "POST", {})
        data = await catalog()
        await verify()
        console.log("Discovery", result.status, data.provider.catalog?.status)
        return Response.json({ ok: result.ok }, { status: result.ok ? 200 : result.status })
      }
      if (p !== base && !p.startsWith(base + "/")) return
      const route = p.slice(base.length)
      if (req.method === "GET" && ["", "/inbox", "/message", "/status"].includes(route))
        return local(p + new URL(req.url).search)
      if (req.method !== "POST") return
      if (route === "/model") {
        const b = await req.json()
        console.log("Selection", b.model?.providerID, b.model?.id)
        assert.ok(b.model?.providerID === providerID && b.model?.id === id)
        return local(p, "POST", b)
      }
      if (route !== "/prompt") return
      const b = await req.json()
      assert.equal(++sent, 1)
      assert.equal(b.text, prompt)
      assert.ok(!b.files?.length)
      await verify()
      const selected = b.model ?? (await api(base)).data.model
      assert.ok(selected?.providerID === providerID && selected?.id === id, "Incorrect model in the composer")
      const response = await local(p, "POST", b)
      accepted = response.ok
      console.log("Admission", response.status)
      return response
    })
    const url = "http://127.0.0.1:" + proxy.port
    const env = await f.client("provider-" + client + "-" + crypto.randomUUID(), url)
    if (client === "gpui") {
      const exe = process.env.REDCODE_TEST_GPUI
      assert.ok(exe)
      const child = Bun.spawn([exe, "--ignored", "model_catalog_ui::tests::real_provider_picker", "--nocapture"], {
        cwd: f.cwd,
        env: {
          ...env,
          REDCODE_TEST_TURNS_URL: url,
          REDCODE_TEST_TURNS_ID: sid,
          REDCODE_TEST_MODEL: id,
          REDCODE_TEST_PROVIDER: providerID,
          REDCODE_TEST_PROMPT: prompt,
        },
        stdout: "inherit",
        stderr: "inherit",
        timeout: 180000,
      })
      assert.equal(await child.exited, 0)
    } else {
      const file = path.join(f.home, "picker")
      const tap = (t: number, key: string) => ({ t, type: "tap", key, wait_s: 20 })
      const input = (t: number, text: string) => ({ t, type: "type", text, every: 0.01 })
      const enter = (t: number) => ({ t, type: "key", name: "Enter" })
      await Bun.write(
        file + ".script",
        JSON.stringify({
          events: [
            tap(6, "model"),
            tap(7, "picker-search"),
            input(8, id),
            ...(data.provider.catalog ? [tap(9, "refresh-models-" + providerID), tap(16, "picker-search")] : []),
            enter(18),
            tap(21, "prompt"),
            input(22, prompt),
            enter(23),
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
          file + ".script",
          "--at",
          "32",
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
        { cwd: f.cwd, env, stdout: "ignore", stderr: "inherit", timeout: 190000 },
      )
      assert.equal(await child.exited, 0)
    }
    if (data.provider.catalog) assert.equal(refresh, 1)
    assert.equal(sent, 1)
    assert.ok(accepted)
    const until = Date.now() + 90000
    while (Date.now() < until) {
      const data = (await api(base + "/message?limit=8")).data
      if (data.some((v: { content?: { type: string }[] }) => v.content?.some((c) => c.type === "tool")))
        throw Error("Unexpected tool invocation")
      const answer = data.find((v: { type: string }) => v.type === "assistant")
      if (answer?.error) throw Error("Generation failed " + String(answer.error.name ?? ""))
      if (answer?.time?.completed) {
        const content = answer.content
          .filter((v: { type: string }) => v.type === "text")
          .map((v: { text: string }) => v.text)
          .join(" ")
          .trim()
        assert.equal(content, marker)
        assert.equal(answer.model?.id, id)
        assert.equal(answer.model?.providerID, providerID)
        await verify()
        console.log("PASS", client, providerID, id, { sent, refresh, activeUnchanged: true, tools: false })
        return
      }
      await Bun.sleep(900)
    }
    throw Error("Generation timed out")
  } finally {
    proxy?.stop(true)
    for (let i = 0; ; i++) {
      const res = await local(base + "/archive", "POST", { archived: true })
      if (res.ok) break
      if (res.status === 409 && i === 0 && accepted) await local(base + "/interrupt", "POST", {})
      if (res.status !== 409 || i >= 25)
        throw Error("Could not archive synthetic session " + sid + " HTTP " + res.status)
      await Bun.sleep(1000)
    }
  }
}
await withDesktopFixture(async (f) => {
  for (let i = 0; i < cases.length; i += 3) {
    try {
      await check(f, cases[i], cases[i + 1], cases[i + 2])
    } catch (error) {
      process.exitCode = 1
      console.error(error)
    }
  }
}, 0)
