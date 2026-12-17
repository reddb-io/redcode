// Native Windows interaction checks. Every state-changing call from Agents is intercepted.
import assert from "node:assert/strict"
import path from "node:path"
import { mkdir } from "node:fs/promises"
import { withDesktopFixture, relay } from "./fixture"
import { root } from "./product"

const output = path.join(root, "target/native-agents")
await mkdir(output, { recursive: true })
const nav = (id: string) => "agents-nav-" + id
const first = "agents-item-0-action-0"
const tasks = "agents-item-0-action-1"
const confirm = "agents-confirm"
type Check = {
  id: string
  keys: string[]
  text: string
  small?: boolean
  real?: boolean
  write?: string
  home?: boolean
}
const checks: Check[] = [
  { id: "sessions", keys: [], text: "Desktop performance sample", real: true },
  { id: "tasks", keys: [tasks], text: "Prepare release" },
  { id: "automations", keys: [nav("automations")], text: "Daily review" },
  { id: "bulk-pin", keys: ["agents-bulk", "agents-bulk-visible", "agents-bulk-pin"], text: "Unpin" },
  {
    id: "bulk-filter",
    keys: ["agents-bulk", "agents-bulk-visible", "agents-query", "type:Second", "agents-bulk-archive"],
    text: "Archive 1 selected",
  },
  {
    id: "bulk-unpin",
    keys: ["agents-bulk", "agents-bulk-visible", "agents-bulk-pin", "agents-bulk-pin"],
    text: "Selected sessions unpinned.",
  },
  { id: "auto-history", keys: [nav("automations"), "agents-item-0-action-3"], text: "Delivery confirmed" },
  {
    id: "auto-run",
    keys: [nav("automations"), "agents-item-0-action-2", confirm],
    text: "Request accepted",
    write: "automation/auto_fixture/run",
  },
  {
    id: "auto-fixed",
    keys: [tasks, nav("automations"), "agents-tools-action-1", "agents-trigger-2"],
    text: "Weekdays",
  },
  {
    id: "auto-event",
    keys: [
      tasks,
      nav("automations"),
      "agents-tools-action-1",
      "agents-trigger-3",
      "agents-field-one",
      "type:Review",
      "agents-field-two",
      "type:docs",
      "agents-field-three",
      "type:Review docs",
      "agents-field-zone",
      "type:updated",
      confirm,
    ],
    text: "Request accepted",
    write: "/automation",
  },
  {
    id: "bulk-review",
    keys: ["agents-bulk", "agents-bulk-visible", "agents-bulk-archive"],
    text: "Archive 2 selected",
  },
  {
    id: "bulk-guard",
    keys: ["agents-bulk", "agents-bulk-visible", "agents-bulk-archive", "agents-bulk-confirm"],
    text: "1 completed · 1 skipped",
    write: "ses_second/archive",
  },
  {
    id: "bulk-interrupt",
    keys: ["agents-bulk", "agents-bulk-visible", "agents-bulk-interrupt", "agents-bulk-confirm"],
    text: "1 completed · 1 skipped",
    write: "ses_second/interrupt",
  },
  { id: "inbox", keys: [nav("inbox")], text: "Allow once" },
  { id: "harness", keys: [nav("harness")], text: "Command center", real: true },
  {
    id: "cli-config",
    keys: [nav("harness"), tasks, confirm],
    text: "Authenticated",
    write: "harness/config",
  },
  {
    id: "cli-login",
    keys: [nav("harness"), "agents-item-0-action-2", confirm],
    text: "Agent sign-in completed.",
    write: "harness/codex-work/login",
  },
  {
    id: "cli-prompt",
    keys: [nav("harness"), tasks, "agents-field-one", "type:continue", confirm],
    text: "Request accepted",
    write: "harness/runs/run-one/prompt",
  },
  { id: "usage", keys: [nav("usage"), "agents-period-7"], text: "Prompts", real: true },
  { id: "project-environments", keys: [tasks, nav("project-environments")], text: "Build container" },
  { id: "new-recipe", keys: [tasks, nav("project-environments"), "agents-tools-action-1"], text: "Recipe ID" },
  {
    id: "recipe",
    keys: [tasks, nav("project-environments"), "agents-item-0-action-4", "recipe-compose"],
    text: "Compose file",
  },
  {
    id: "save-recipe",
    keys: [tasks, nav("project-environments"), "agents-item-0-action-4", "recipe-compose", confirm],
    text: "Request accepted",
    write: "project-environments/recipes",
  },
  {
    id: "restore",
    keys: [tasks, nav("worktrees"), "agents-item-2-action-0", confirm],
    text: "Request accepted",
    write: "/worktree",
  },
  { id: "memory-worker", keys: [nav("servers"), "agents-item-0-action-2"], text: "Service task" },
  {
    id: "sample-worker",
    keys: [nav("servers"), "agents-item-0-action-2", "agents-tools-action-0", confirm],
    text: "Request accepted",
    write: "workers/test/memory/captures",
  },
  {
    id: "sample-process",
    keys: [nav("servers"), "agents-item-0-action-2", "agents-item-1-action-0", confirm],
    text: "Request accepted",
    write: "workers/test/memory/captures",
  },
  {
    id: "cancel-worker",
    keys: [nav("servers"), "agents-item-0-action-2", first, confirm],
    text: "Request accepted",
    write: "workers/test/memory/captures/cap_test/run",
  },
  { id: "environments", keys: [nav("environments")], text: "Agent image" },
  {
    id: "env-stop",
    keys: [nav("environments"), first, confirm],
    text: "Request accepted",
    write: "/worker-environments/runner/stop",
  },
  {
    id: "env-start",
    keys: [nav("environments"), first, confirm],
    text: "Request accepted",
    write: "/worker-environments/runner/start",
  },
  { id: "worktrees", keys: [tasks, nav("worktrees")], text: "Inspect" },
  { id: "choose", keys: [nav("project-environments"), "agents-tools-action-0", first], text: "Build container" },
  {
    id: "inspect",
    keys: [tasks, nav("worktrees"), "agents-item-1-action-1", confirm],
    text: "Integrate",
    write: "worktree/inspect",
  },
  {
    id: "dirty",
    keys: [tasks, nav("worktrees"), "agents-item-1-action-1", confirm],
    text: "Checkpoint",
    write: "worktree/inspect",
  },
  {
    id: "worker",
    keys: [nav("inbox"), first, confirm],
    text: "Request accepted",
    write: "workers/batches/test_batch/answer",
  },
  { id: "apply", keys: [tasks, tasks, confirm], text: "Request accepted", write: "todo/task1/integration/apply" },
  { id: "real-inbox", keys: [nav("inbox")], text: "Worker batches", real: true },
  { id: "servers", keys: [nav("servers")], text: "Build host" },
  { id: "plan-form", keys: [nav("servers"), "agents-tools-action-5"], text: "Preview plan" },
  {
    id: "plan-draft",
    keys: [
      nav("servers"),
      "agents-tools-action-5",
      "agents-field-one",
      "type:Build feature",
      "agents-field-three",
      "type:/repo",
      confirm,
    ],
    text: "Run plan",
    write: "workers/plans",
  },
  { id: "plan-diff", keys: [nav("servers"), "agents-item-2-action-0"], text: "+Combined edits" },
  {
    id: "plan-ai",
    keys: [nav("servers"), "agents-item-2-action-0"],
    text: "Strategy · Split implementation and tests",
  },
  { id: "plan-page", keys: [nav("servers"), "agents-item-2-action-0", "plan-next"], text: "+Last line" },
  {
    id: "plan-apply",
    keys: [nav("servers"), "agents-item-2-action-0", first, confirm],
    text: "Applied the verified candidate.",
    write: "workers/plans/plan-test",
  },
  { id: "narrow", keys: ["agents-areas", nav("servers")], small: true, text: "Submit batch" },
  {
    id: "batch",
    keys: [nav("servers"), "agents-item-2-action-0", confirm],
    text: "Request accepted",
    write: "workers/batches/test_batch/control",
  },
  {
    id: "patch",
    keys: [nav("servers"), "agents-item-2-action-0", confirm],
    text: "+Collected line",
    write: "workers/batches/test_batch/collect",
  },
  { id: "filter", keys: ["agents-query", "type:nomatch", nav("inbox"), nav("sessions")], text: "No matching results." },
  {
    id: "answer",
    keys: [nav("inbox"), tasks, "agents-field-one", "type:testing", confirm],
    text: "Request accepted",
    write: "form/frm_test/reply",
  },
  { id: "advanced", keys: [nav("inbox"), tasks, "agents-option-0-0", "agents-option-1-1"], text: "Replicas" },
  {
    id: "bounds",
    keys: [nav("inbox"), tasks, "agents-option-0-0", "agents-option-1-1", confirm],
    text: "must be at most 5",
  },
  {
    id: "advanced-local",
    keys: [nav("inbox"), tasks, "agents-option-0-0", "agents-option-1-1", confirm],
    text: "Request accepted",
    write: "form/frm_test/reply",
  },
  {
    id: "advanced-worker",
    keys: [nav("inbox"), first, "agents-option-0-0", "agents-option-1-1", confirm],
    text: "Request accepted",
    write: "workers/batches/test_batch/answer",
  },
  {
    id: "hidden",
    keys: [nav("inbox"), tasks, "agents-option-0-0", "agents-option-1-1", "agents-option-0-1", confirm],
    text: "Request accepted",
    write: "form/frm_test/reply",
  },
  { id: "history", keys: [nav("usage"), "agents-period-7", "agents-squares"], text: "Spend · peak $2.40" },
  { id: "overlay", keys: [nav("usage"), "agents-period-7"], text: "Tokens · peak 12000" },
  { id: "overlay-cost", keys: [nav("usage"), "agents-period-7", "agents-spend-line"], text: "Spend · peak $2.40" },
  { id: "limits", keys: [nav("usage"), "agents-limits"], text: "74% used" },
  { id: "limit-link", keys: [nav("harness"), "agents-item-1-action-0"], text: "Selected · 74% used" },
  { id: "resource-history", keys: [nav("hosts"), "agents-squares"], text: "Recent samples", real: true },
  { id: "protected", keys: [nav("inbox")], text: "Build target" },
  {
    id: "worker-question",
    keys: [nav("inbox"), first, "agents-field-one", "type:testing", confirm],
    text: "Request accepted",
    write: "workers/batches/test_batch/answer",
  },
  { id: "mismatch", keys: [nav("inbox")], text: "Edit file" },
  { id: "more", keys: ["scroll", "agents-more", "scroll"], text: "Session 23" },
  {
    id: "queue-one",
    keys: ["agents-item-0-action-3", "agents-field-one", "type:continue", confirm],
    text: "Request accepted",
    write: "/prompt",
  },
  { id: "invalid", keys: ["agents-item-0-action-3", confirm], text: "Fill in every field" },
  { id: "hosts", keys: [nav("hosts")], text: "Server RSS", real: true },
  { id: "memory", keys: [nav("memory")], text: "Heap snapshot", real: true },
  { id: "approve", keys: [nav("inbox"), tasks, confirm], text: "Request accepted", write: "permission/per_test/reply" },
  { id: "cancel", keys: [nav("inbox"), tasks, "agents-cancel"], text: "Allow once" },
  { id: "open", keys: [nav("inbox"), first], text: "Review the next workspace change (18)." },
  { id: "return", keys: [nav("inbox"), first, "redcode-agents"], text: "Unified Inbox" },
  { id: "compact", keys: ["agents-areas", nav("hosts")], small: true, text: "Server RSS", real: true },
  { id: "home", keys: ["home"], text: "Memory & Hosts", home: true, real: true },
  { id: "error", keys: [nav("environments")], text: "Unavailable" },
  {
    id: "toggle",
    keys: [nav("automations"), tasks, confirm],
    text: "Request accepted",
    write: "automation/auto_fixture/control",
  },
  { id: "queue", keys: ["agents-tools-action-1"], text: "Queue for multiple agents" },
  { id: "command", keys: [nav("harness"), "agents-tools-action-0"], text: "Agent Command Center" },
]
const wanted = process.argv.slice(2)
for (const id of wanted)
  assert.ok(
    checks.some((c) => c.id === id),
    id,
  )
type Element = { path: string; text?: string; rect: number[] }
await withDesktopFixture(
  async (f) => {
    let example = ""
    let writes: { route: string; method: string; body: any }[] = []
    let answered = false
    const gateway = relay(f, async (route, request) => {
      const plan = () => ({
        id: "plan-test",
        prompt: "Build feature",
        workers: ["test", "arm"],
        revision: 5,
        directory: "/repo",
        branch: "main",
        base: "abc",
        head: "def",
        check: "git",
        state: example === "plan-draft" ? "draft" : writes.length ? "applied" : "review",
        summary: writes.length ? "Applied the verified candidate." : "Ready for Agent Review.",
        verification: "Git checks passed",
        changes: example === "plan-page" ? "+Combined edits\n".repeat(40) + "+Last line" : "+Combined edits",
        planner: "provider/model",
        decisions: ["Strategy · Split implementation and tests"],
        tasks: [{ id: "step_1", worker: "arm", instruction: "Check work", wave: 1, state: "succeeded" }],
      })
      if (
        request.method !== "GET" &&
        /^\/api\/(session\/[^/]+\/(permission|form|prompt|automation|archive|interrupt|todo)|workers|worker-environments|worktree|harness|memory|project-environments)/.test(
          route,
        )
      ) {
        writes.push({ route, method: request.method, body: await request.json().catch(() => null) })
          if (route === "/api/harness/config") return Response.json({ installed: true, authenticated: true })
          if (route === "/api/harness/codex-work/login") return Response.json({ state: "pending" })
          if (route === "/api/harness/runs/run-one/prompt") return new Response(null, { status: 204 })
        if (route.startsWith("/api/workers/plans")) return Response.json(plan())
        if (route.endsWith("/interrupt")) return Response.json({ interrupted: true })
        if (route.endsWith("/permission/per_test/reply")) answered = true
        if (route.endsWith("/collect"))
          return Response.json({ task: { id: "job" }, files: [{}], patch: "+Collected line" })
        if (route.endsWith("/form/frm_test/reply")) {
          answered = true
          return new Response(null, { status: 204 })
        }
        if (route.endsWith("/worktree/inspect"))
          return Response.json({
            ...writes[0].body,
            managed: true,
            dirty: example === "dirty",
            targetDirty: false,
            head: "abc",
            targetHead: "def",
            status: "clean",
            diff: "+Review me",
          })
        return Response.json({ ok: true })
      }
      const test = checks.find((c) => c.id === example)!
      if (test.real) return
      const session = {
        id: f.id,
        title: "Desktop performance sample",
        projectID: "sample",
        location: { directory: f.cwd },
        cost: 2.5,
      }
      const perm = {
        id: "per_test",
        sessionID: example === "mismatch" ? "ses_stale" : f.id,
        action: "Edit file",
        resources: ["entry.rctest"],
      }
      const advanced = ["advanced", "advanced-local", "advanced-worker", "bounds", "hidden"].includes(example)
      const remote = ["worker", "worker-question", "advanced-worker"].includes(example)
      const question = {
        id: "frm_test",
        sessionID: f.id,
        title: "Build target",
        metadata: { kind: example === "protected" ? "vault" : "question" },
        fields: advanced
          ? [
              { key: "run", type: "boolean", title: "Run checks", required: true },
              {
                key: "checks",
                type: "multiselect",
                title: "Checks",
                required: true,
                options: [
                  { value: "ui", label: "Interface" },
                  { value: "unit", label: "Unit tests" },
                ],
                when: [{ key: "run", op: "eq", value: true }],
              },
              {
                key: "replicas",
                type: "integer",
                title: "Replicas",
                minimum: 1,
                maximum: 5,
                default: example === "bounds" ? 10 : 3,
                when: [{ key: "checks", op: "eq", value: "unit" }],
              },
              {
                key: "mode",
                type: "string",
                title: "Mode",
                default: "fast",
                options: [
                  { value: "fast", label: "Fast" },
                  { value: "full", label: "Full" },
                ],
                when: [{ key: "run", op: "neq", value: false }],
              },
            ]
          : [{ key: "target", type: "string", title: "Target" }],
      }
      if (example.startsWith("bulk-")) {
        if (route === "/api/session" && new URL(request.url).searchParams.get("limit") === "500")
          return Response.json({ data: [session, { ...session, id: "ses_second", title: "Second session" }] })
        if (route === "/api/session/active")
          return Response.json({ data: example === "bulk-interrupt" ? { ses_second: {} } : {} })
        if (route === "/api/attention")
          return Response.json({
            data: [
              { session: { ...session, id: "ses_child", parentID: session.id }, forms: [question], permissions: [] },
            ],
            unavailable: [],
          })
      }
      if (route === "/api/session" && new URL(request.url).searchParams.get("limit") === "500")
        return Response.json({
          data:
            example === "more"
              ? Array.from({ length: 23 }, (_, i) => ({
                  ...session,
                  id: "ses_sample_" + i,
                  title: "Session " + (i + 1),
                }))
              : [session],
        })
        if (example.startsWith("cli-") && route === "/api/harness/codex-work/login")
          return Response.json({ state: "complete" })
        if (example.startsWith("cli-") && route === "/api/harness")
          return Response.json({
            providers: [{ id: "codex-work", driver: "codex", label: "Work", executable: "codex", installed: true }],
            runs: example === "cli-prompt" ? [{ id: "run-one", driver: "codex", state: "ready", directory: f.cwd }] : [],
          })
      if (route === "/api/harness" && ["limits", "limit-link"].includes(example))
        return Response.json({
          providers: [
            {
              driver: "sample",
              label: "Sample",
              limits: [{ window: "five_hour", used: 74, resetsAt: "2026-12-17T00:00:00Z" }],
            },
          ],
          runs: [],
        })
      if (route === "/api/experimental/session/stats" && ["history", "overlay", "overlay-cost"].includes(example)) {
        const params = new URL(request.url).searchParams
        if (params.get("series") !== "daily" || params.get("timezone") !== "UTC")
          return new Response(null, { status: 400 })
        const series = [2, 3, 1, 5, 4, 6, 3].map((steps, i) => ({
          date: "2026-12-" + (10 + i),
          sessions: [1, 3, 2, 1, 4, 2, 3][i],
          steps,
          cost: steps * 0.4,
          tokens: { input: steps * 1200, output: steps * 800, reasoning: 0, cache: { read: 0, write: 0 } },
        }))
        return Response.json({
          data: {
            series,
            steps: 24,
            prompts: 13,
            sessions: 4,
            cost: 9.6,
            models: [],
            tokens: { input: 28800, output: 19200, reasoning: 0, cache: { read: 0, write: 0 } },
          },
        })
      }
      if (route === "/api/attention")
        return Response.json({
          data:
            answered || remote
              ? []
              : [
                  advanced || example === "answer" || example === "protected"
                    ? { session, forms: [question], permissions: [] }
                    : { session, forms: [], permissions: [perm] },
                ],
          unavailable: [],
        })
      if (route === "/api/session/" + f.id + "/todo/graph")
        return Response.json({
          data: {
            tasks: [
              {
                id: "task1",
                content: "Prepare release",
                status: "blocked",
                revision: 3,
                integration: { head: "abc", target: f.cwd, targetHead: "def" },
              },
            ],
            nodes: [{ taskID: "task1", waitingFor: ["lint"] }],
          },
        })
      if (route.endsWith("/automation/auto_fixture/history"))
        return Response.json({
          data: [
            {
              id: "arun_test",
              automationID: "auto_fixture",
              status: "admitted",
              created: 1797408000000,
              trigger: "manual",
              delivery: "confirmed",
            },
          ],
        })
      if (route === "/api/automations")
        return Response.json({
          data: [{ id: "auto_fixture", sessionID: f.id, title: "Daily review", enabled: true, trigger: "interval" }],
        })
      if (route === "/api/project-environments")
        return Response.json({
          directory: f.cwd,
          recipes: [
            {
              id: "dev",
              name: "Build container",
              backend: "commands",
              revision: 2,
              composeFile: "compose.yaml",
              start: "run",
              prepare: "",
              stop: "stop",
              validate: "check",
              timeoutSeconds: 90,
              secrets: { DB: "project-db" },
            },
          ],
          environments: [],
        })
      if (route === "/api/worker-environments")
        return example === "error"
          ? new Response(null, { status: 503 })
          : Response.json({
              engine: "docker",
              available: true,
              environments: [
                {
                  id: "runner",
                  image: "Agent image",
                  phase: "complete",
                  state: example === "env-start" ? "stopped" : "ready",
                },
              ],
            })
      if (route === "/api/project") return Response.json([{ id: "sample", canonical: f.cwd }])
      if (route === "/api/worktree/archives")
        return Response.json([{ reference: "refs/redcode/archives/1-abc", head: "cafe", createdAt: "2026-12-16" }])
      if (route === "/api/workers/test/memory")
        return Response.json({ entries: [{ title: "Service task", pid: 42, kind: "task", residentBytes: 41943040 }] })
      if (route === "/api/workers/test/memory/captures")
        return Response.json([{ id: "cap_test", state: "running", kind: "samples", target: { kind: "server" } }])
      if (route === "/api/worktree")
        return Response.json([{ directory: f.cwd }, { directory: f.cwd + "-other", strategy: "git" }])
      if (route === "/api/workers/plans") return Response.json(example.startsWith("plan-") ? [plan()] : [])
      if (route === "/api/workers/plans/plan-test") return Response.json(plan())
      if (route === "/api/workers")
        return Response.json({
          available: true,
          workers: [
            { worker: { id: "test", name: "Build host" }, platform: "Windows", connection: "online" },
            ...(example.startsWith("plan-")
              ? [{ worker: { id: "arm" }, platform: "Linux", connection: "online" }]
              : []),
          ],
          batches: ["worker", "worker-question", "advanced-worker", "batch", "patch"].includes(example)
            ? [
                {
                  id: "test_batch",
                  report: {
                    tasks: [
                      {
                        id: "job",
                        state: example === "batch" ? "queued" : example === "patch" ? "succeeded" : "running",
                        sessionID: example === "batch" ? undefined : f.id,
                      },
                    ],
                  },
                },
              ]
            : [],
        })
      if (route === "/api/workers/batches/test_batch/attention")
        return Response.json({
          data: [
            {
              task: { id: "job" },
              attention:
                example === "worker-question" || example === "advanced-worker"
                  ? { session, permissions: [], forms: [question] }
                  : { session, permissions: [perm], forms: [] },
            },
          ],
        })
    })
    try {
      const url = "http://127.0.0.1:" + gateway.port
      for (const check of checks) {
        if (wanted.length && !wanted.includes(check.id)) continue
        example = check.id
        writes = []
        answered = false
        const keys = ["redcode-agents", ...check.keys]
        const events = keys.map((key, i) =>
          key === "scroll"
            ? { t: 5 + 3 * i, type: "scroll", x: 780, y: 497, dy: -2900, dur: 0.4 }
            : key.startsWith("type:")
              ? { t: 5 + 3 * i, type: "type", text: key.slice(5), every: 0.01 }
              : { t: 5 + 3 * i, type: "tap", key, wait_s: 7 },
        )
        const script = path.join(f.home, "agents.json")
        await Bun.write(script, JSON.stringify({ events }))
        const file = path.join(output, check.id)
        const env = await f.client(check.id, url)
        const process = Bun.spawn(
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
            String((check.id === "memory" ? 14 : 8) + 3 * keys.length),
            "--fps",
            "5",
            "--scale",
            "1",
            "--size",
            check.id === "narrow" ? "840x680" : check.small ? "960x680" : "1280x800",
            "--tree",
            file + ".json",
            "--snap",
            file + ".png",
          ],
          { cwd: f.cwd, env, stdout: "ignore", stderr: "pipe", timeout: 300000 },
        )
        const [exitCode, diagnostics] = await Promise.all([process.exited, new Response(process.stderr).text()])
        if (diagnostics) console.error(diagnostics)
        assert.equal(exitCode, 0, check.id)
        assert.doesNotMatch(
          diagnostics,
          /unkeyed sibling shift [^\n]*(redcode-dashboard|agents-confirmation)/,
          check.id + " must keep stable control identities",
        )
        const elements: Element[] = (await Bun.file(file + ".json").json()).elements
        const workspace = elements.filter((e) => e.path.includes("/agents-workspace"))
        const page = check.home || ["open", "queue", "command"].includes(check.id) ? elements : workspace
        const values = page
          .map((e) => e.text)
          .filter(Boolean)
          .join(" / ")
        if (check.id.startsWith("overlay")) {
          assert.ok(values.includes("Sessions · peak 4"))
          assert.ok(workspace.some((e) => e.path.endsWith("/agents-comparison-plot") && e.rect[2] > 300))
        }
        if (
          ["history", "usage", "resource-history"].includes(check.id) &&
          !workspace.some((e) => e.path.endsWith("/agents-comparison-plot"))
        ) {
          if (check.id === "history") assert.ok(values.includes("Token mix · 48000 tokens"))
          const graphs = workspace.filter((e) => /\/agents-graph-\d+$/.test(e.path))
          assert.equal(graphs.length, 3, check.id + " expected three series")
          assert.ok(graphs.every((g) => g.rect[2] > 0 && g.rect[3] > 0))
        }
        if (check.id === "narrow") {
          const buttons = workspace.filter((e) => /\/agents-tools-action-\d+$/.test(e.path))
          assert.equal(buttons.length, 5)
          assert.ok(buttons.every((e) => e.rect[0] + e.rect[2] <= 840))
          assert.ok(new Set(buttons.map((e) => e.rect[1])).size > 1)
        }
        if (check.id === "mismatch") assert.ok(!values.includes("Allow once") && !values.includes("Deny"))
        if (check.id === "protected") assert.ok(!values.includes("Answer"))
        if (check.id === "bulk-filter")
          assert.ok(values.includes("Second session") && !values.includes("Desktop performance sample"))
        assert.equal(writes.length, check.write ? 1 : 0, check.id)
        if (check.write) {
          assert.ok(writes[0].route.endsWith(check.write))
          if (check.id === "cli-config") {
            assert.deepEqual(writes[0].body, {
              id: "codex-work", driver: "codex", label: "Work", executable: "codex", arguments: [],
            })
          } else if (check.id === "cli-login") {
            assert.equal(writes[0].method, "POST")
          } else if (check.id === "cli-prompt") {
            assert.ok(writes[0].body.id)
            assert.deepEqual(writes[0].body, { id: writes[0].body.id, text: "continue", delivery: "queue" })
          } else if (check.id === "save-recipe") {
            assert.equal(writes[0].method, "PUT")
            assert.deepEqual(writes[0].body, {
              directory: f.cwd,
              expectedRevision: 2,
              definition: {
                id: "dev",
                name: "Build container",
                backend: "compose",
                composeFile: "compose.yaml",
                start: "run",
                stop: "stop",
                prepare: "",
                validate: "check",
                timeoutSeconds: 90,
                secrets: { DB: "project-db" },
              },
            })
          } else if (check.id === "plan-draft")
            assert.deepEqual(writes[0].body, {
              prompt: "Build feature",
              planner: "default",
              workers: ["test", "arm"],
              directory: "/repo",
              check: "git",
            })
          else if (check.id === "plan-apply")
            assert.deepEqual(writes[0].body, { action: "apply", head: "def", revision: 5 })
          else if (check.id === "restore")
            assert.deepEqual(writes[0].body, {
              projectID: "sample",
              from: f.cwd,
              branch: "refs/redcode/archives/1-abc",
            })
          else if (check.id === "cancel-worker") assert.equal(writes[0].method, "DELETE")
          else if (check.id.startsWith("sample-"))
            assert.deepEqual(writes[0].body, {
              kind: "samples",
              target: check.id === "sample-worker" ? { kind: "server" } : { kind: "process", pid: 42 },
            })
          else if (check.id === "bulk-guard") assert.deepEqual(writes[0].body, { archived: true })
          else if (check.id === "bulk-interrupt" || check.id.startsWith("env-")) assert.deepEqual(writes[0].body, {})
          else if (check.id === "auto-run") assert.match(writes[0].body.id, /^arun_/)
          else if (check.id === "auto-event") {
            assert.deepEqual(writes[0].body.schedule, { type: "mcp_event", server: "docs", event: "updated" })
            assert.equal(writes[0].body.title, "Review")
            assert.equal(writes[0].body.prompt, "Review docs")
          } else if (check.id === "advanced-local" || check.id === "advanced-worker") {
            const answer = { run: true, checks: ["unit"], replicas: 3, mode: "fast" }
            assert.deepEqual(
              writes[0].body,
              check.id === "advanced-local"
                ? { answer }
                : { kind: "question", task: "job", formID: "frm_test", answer },
            )
          } else if (check.id === "hidden") {
            assert.deepEqual(writes[0].body, { answer: { run: false } })
          } else if (check.id === "apply") {
            assert.ok(writes[0].body.requestID)
            assert.deepEqual(writes[0].body, { requestID: writes[0].body.requestID, revision: 3, candidateHead: "abc" })
          } else if (check.id === "batch") {
            assert.deepEqual(writes[0].body, { kind: "cancel", task: "job" })
          } else if (check.id === "patch") {
            assert.deepEqual(writes[0].body, { task: "job" })
          } else if (check.id === "answer") {
            assert.deepEqual(writes[0].body, { answer: { target: "testing" } })
          } else if (check.id === "worker-question") {
            assert.deepEqual(writes[0].body, {
              kind: "question",
              task: "job",
              formID: "frm_test",
              answer: { target: "testing" },
            })
          } else if (check.id === "queue-one") {
            assert.deepEqual(writes[0].body, { delivery: "queue", text: "continue" })
          } else if (check.id === "worker") {
            assert.deepEqual(writes[0].body, {
              kind: "permission",
              decision: "once",
              task: "job",
              requestID: "per_test",
            })
          } else if (check.write === "worktree/inspect") {
            assert.deepEqual(writes[0].body, { projectID: "sample", directory: f.cwd + "-other", target: f.cwd })
            if (check.id === "dirty") assert.ok(!values.includes("Integrate"))
          } else assert.deepEqual(writes[0].body, check.id === "approve" ? { decision: "once" } : { enabled: false })
        }
        if (check.id === "plan-page") assert.ok(!values.includes("+Combined edits"))
        assert.ok(values.includes(check.text), check.id + " missing " + check.text)
        if (check.home || check.id === "open") assert.equal(workspace.length, 0)
        else if (!check.small)
          assert.equal(workspace.filter((e) => /\/agents-nav-items\/agents-nav-[a-z-]+$/.test(e.path)).length, 12)
        if (check.real) assert.ok(!values.includes("Unavailable ·"), check.id)
        console.log("PASS", check.id)
      }
    } finally {
      await gateway.stop(true)
    }
  },
  20,
  { activityDays: [6, 5, 5, 4, 3, 3, 3, 2, 1, 0] },
)
