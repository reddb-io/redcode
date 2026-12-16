// Opt-in native acceptance for a disposable Redcode worker lab.
// The shell session is isolated locally. Only the routes below reach the lab.
import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { relay, withDesktopFixture } from "./fixture"
import { root } from "./product"

const port = Number(process.env.REDCODE_WORKSPACE_LAB_PORT)
assert.ok(Number.isInteger(port) && port > 0 && port < 65536)
const password = (await Bun.stdin.text()).trim()
assert.ok(password)
const base = "http://127.0.0.1:" + port
const headers = { authorization: "Basic " + btoa("opencode:" + password), "content-type": "application/json" }
const directory = "/lab/checkout"
const recipeID = "rune-" + Date.now()
const recipes = "/api/project-environments"
const archives = "/api/worktree/archives"
const captures = "/api/workers/lightworker/memory/captures"
async function lab(route: string, method = "GET", body?: unknown) {
  const response = await fetch(base + route, {
    headers,
    method,
    body: body === undefined ? undefined : JSON.stringify(body),
    redirect: "error",
  })
  assert.ok(response.ok, method + " " + route + " HTTP " + response.status)
  return response.status === 204 ? null : response.json()
}
const query = recipes + "?directory=" + encodeURIComponent(directory)
const projectID = (await lab(query)).projectID
assert.ok(projectID && projectID !== "global")
assert.ok(
  (await lab("/api/workers")).workers.some(
    (w: { worker: { id: string }; connection: string }) => w.worker.id === "lightworker" && w.connection === "online",
  ),
)
const definition = {
  id: recipeID,
  name: "Rune lab",
  backend: "commands",
  composeFile: "compose.yaml",
  prepare: "",
  start: "true",
  stop: "true",
  validate: "test -f README.md",
  timeoutSeconds: 30,
  secrets: {},
}
await lab(recipes + "/recipes", "PUT", { directory, definition, expectedRevision: 0 })
const archive = (await lab(archives + "?projectID=" + encodeURIComponent(projectID)))[0]
assert.ok(
  archive?.reference.startsWith("refs/redcode/archives/"),
  "Run the Rust workspace lab first to create an archive",
)
const output = path.join(root, "target/native-agents")
await mkdir(output, { recursive: true })
const confirm = "agents-confirm"
const scope = "agents-item-0-action-1"
const scenarios = [
  ["lab-worker", ["agents-nav-servers", "agents-item-0-action-2", "agents-tools-action-0", confirm], captures],
  [
    "lab-recipe",
    [scope, "agents-nav-project-environments", "agents-item-0-action-4", "recipe-compose", confirm],
    recipes + "/recipes",
  ],
  ["lab-restore", [scope, "agents-nav-worktrees", "agents-item-1-action-0", confirm], "/api/worktree"],
] as const
await withDesktopFixture(async (f) => {
  let expected = ""
  let operations = 0
  const gateway = relay(f, async (route, request) => {
    const search = new URL(request.url).search
    if (request.method === "GET") {
      if (route === "/api/session" && new URLSearchParams(search).get("limit") === "500") {
        return Response.json({ data: [{ id: f.id, title: "Remote lab", projectID, location: { directory } }] })
      }
      if (route === recipes) {
        const data = await lab(route + search)
        return Response.json({ ...data, recipes: data.recipes.filter((r: { id: string }) => r.id === recipeID) })
      }
      if (route === archives)
        return Response.json(
          (await lab(route + search)).filter((a: { reference: string }) => a.reference === archive.reference),
        )
      if (route === "/api/worktree")
        return Response.json(
          (await lab(route + search)).filter((w: { directory: string }) => w.directory === directory),
        )
      if (["/api/project", "/api/workers", captures, captures.slice(0, -9)].includes(route))
        return Response.json(await lab(route + search))
      return
    }
    if (route !== expected || operations) return
    const body = await request.json()
    if (route === captures) assert.deepEqual(body, { kind: "samples", target: { kind: "server" } })
    if (route === recipes + "/recipes")
      assert.deepEqual(body, { directory, expectedRevision: 1, definition: { ...definition, backend: "compose" } })
    if (route === "/api/worktree") assert.deepEqual(body, { projectID, from: directory, branch: archive.reference })
    operations++
    const result = await lab(route, request.method, body)
    await Bun.write(path.join(f.home, "result.json"), JSON.stringify(result))
    return Response.json(result)
  })
  try {
    const url = "http://127.0.0.1:" + gateway.port
    for (const [id, steps, route] of scenarios) {
      expected = route
      operations = 0
      const script = path.join(f.home, "lab.json")
      const events = ["redcode-agents", ...steps].map((key, i) => ({ t: 5 + 3 * i, type: "tap", key, wait_s: 8 }))
      await Bun.write(script, JSON.stringify({ events }))
      const file = path.join(output, id)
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
          String(11 + 3 * events.length),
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
        { cwd: f.cwd, env: await f.client(id, url), stdout: "ignore", stderr: "inherit", timeout: 180000 },
      )
      assert.equal(await child.exited, 0, id)
      assert.equal(operations, 1, id)
      const result = await Bun.file(path.join(f.home, "result.json")).json()
      if (id === "lab-worker") {
        assert.ok(result.id.startsWith("cap_"))
        const find = async () => (await lab(captures)).find((c: { id: string }) => c.id === result.id)
        for (let i = 0; i < 30 && (await find())?.state !== "completed"; i++) await Bun.sleep(500)
        assert.equal((await find()).state, "completed")
        await lab(captures + "/" + result.id, "DELETE")
      } else if (id === "lab-recipe") {
        const current = (await lab(query)).recipes.find((r: { id: string }) => r.id === recipeID)
        assert.equal(current.revision, 2)
        assert.equal(current.backend, "compose")
      } else {
        const inspect = await lab("/api/worktree/inspect", "POST", {
          projectID,
          directory: result.directory,
          target: directory,
        })
        assert.equal(inspect.head, archive.head)
        await lab("/api/worktree", "DELETE", { projectID, directory: result.directory, force: false })
      }
      console.log("PASS", id)
    }
  } finally {
    await gateway.stop(true)
  }
}, 2)
