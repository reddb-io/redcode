import assert from "node:assert/strict"
import path from "node:path"
import { withDesktopFixture, relay } from "./fixture"

// Only the disposable daemon started and PID-checked by withDesktopFixture receives writes.
await withDesktopFixture(async (f) => {
  const folder = "?location%5Bdirectory%5D=" + encodeURIComponent(f.cwd)
  const base = "/api/integration/openai"
  async function mutate(route: string, method: string, data?: unknown) {
    const r = await fetch(new URL(route, f.url), {
      method,
      headers: { authorization: f.authorization, "content-type": "application/json" },
      body: data ? JSON.stringify(data) : undefined,
      redirect: "error",
    })
    assert.ok(r.ok, method + " " + route.split("?")[0] + " failed " + r.status)
  }
  type Account = { id: string; label: string; type: string }
  async function accounts(): Promise<Account[]> {
    const res = await f.api(base + folder)
    return (res.data ?? res).connections.filter((a: Account) => a.type === "credential")
  }
  await f.api("/api/model/default" + folder)
  assert.equal((await accounts()).length, 0)
  for (const label of ["Fixture A", "Fixture B"]) {
    await mutate(base + "/connect/key" + folder, "POST", { key: "synthetic-" + crypto.randomUUID(), label })
  }
  const list = await accounts()
  assert.equal(list.length, 2)
  const [first, second] = list
  const route = "/api/credential/" + second.id
  await mutate(route + "/activate", "POST", {})
  assert.equal((await accounts())[0].id, second.id)
  await mutate(route, "PATCH", { label: "Test workspace" })
  assert.equal((await accounts())[0].label, "Test workspace")
  console.log("Two isolated accounts created, switched and renamed")
  // A cold start can take longer than the harness's navigation timeout.
  await f.api("/api/integration" + folder)
  if (process.argv.includes("--gpui") || process.argv.includes("--both")) {
    const exe = process.env.REDCODE_TEST_GPUI
    assert.ok(exe, "Set REDCODE_TEST_GPUI to the Windows test executable")
    const activations: string[] = []
    const proxy = relay(f, async (p, req) => {
      if (req.method !== "POST" || !p.endsWith("/activate")) return
      const expected = [first.id, second.id][activations.length]
      if (!expected || p !== "/api/credential/" + expected + "/activate") return new Response(null, { status: 409 })
      activations.push(expected)
    })
    try {
      const url = "http://127.0.0.1:" + proxy.port
      const child = Bun.spawn(
        [exe, "--ignored", "provider_setup::interaction_tests::switch_fixture_accounts", "--nocapture"],
        {
          cwd: f.cwd,
          env: {
            ...(await f.client("gpui-accounts", url)),
            REDCODE_TEST_PROVIDER_URL: url,
            REDCODE_TEST_FIRST_ID: first.id,
            REDCODE_TEST_SECOND_ID: second.id,
          },
          stdout: "inherit",
          stderr: "inherit",
          timeout: 300000,
        },
      )
      assert.equal(await child.exited, 0)
      assert.deepEqual(activations, [first.id, second.id])
      assert.equal((await accounts())[0].id, second.id)
      console.log("GPUI switched both ways and confirmed each selection in the view and on the server")
    } finally {
      proxy.stop(true)
    }
  }
  if (!process.argv.includes("--gpui")) {
    let checks = 0
    const proxy = relay(f, async (p) => {
      if (p === base + "/check") {
        checks++
        return Response.json({ ok: false, message: "Fixture declined generation", requests: [] })
      }
    })
    const url = "http://127.0.0.1:" + proxy.port
    const run = async (keys: string[]) => {
      const file = path.join(f.home, "providers")
      const events = ["redcode-settings", "settings-nav-providers", ...keys].map((key, i) => ({
        t: 6 + i * 3,
        type: "tap",
        key,
        wait_s: 75,
      }))
      await Bun.write(file + ".script", JSON.stringify({ events }))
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
          String(6 + events.length * 3),
          "--fps",
          "5",
          "--scale",
          "1",
          "--size",
          "1280x800",
          "--tree",
          file + ".json",
          "--snap",
          file + ".png",
        ],
        { cwd: f.cwd, env: await f.client("rune", url), stdout: "ignore", stderr: "inherit", timeout: 185000 },
      )
      assert.equal(await child.exited, 0)
      const tree: { path: string; text?: string }[] = (await Bun.file(file + ".json").json()).elements
      return tree
    }
    try {
      const options = await run(["settings-provider-options-openai"])
      assert.ok(options.some((e) => e.text === "Check active account"))
      assert.ok(options.some((e) => e.text === "Refresh models"))
      assert.ok(options.some((e) => e.text === "Reconnect"))
      const menu = await run(["settings-provider-accounts-openai"])
      assert.ok(menu.some((e) => e.text === first.label))
      assert.ok(menu.some((e) => e.text === "Test workspace"))
      await run(["settings-provider-options-openai", "popup-item-check"])
      assert.equal(checks, 1, "Check must use the selected integration")
      assert.equal((await accounts())[0].id, second.id)
      await run(["settings-provider-accounts-openai", "popup-item-acct:" + first.id])
      assert.equal((await accounts())[0].id, first.id, "Rune must activate the chosen account")
      console.log("Rune rendered, checked and switched accounts")
    } finally {
      proxy.stop(true)
    }
  } else {
    await mutate("/api/credential/" + first.id + "/activate", "POST", {})
  }
  await mutate(route, "DELETE")
  const remaining = await accounts()
  assert.deepEqual(
    remaining.map((a) => a.id),
    [first.id],
  )
  await mutate("/api/credential/" + first.id, "DELETE")
  assert.equal((await accounts()).length, 0)
  console.log("Removed secondary and final fixture accounts")
}, 0)
