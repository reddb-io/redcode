import { expect, test } from "bun:test"
import { $ } from "bun"
import { mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"

test("worktrees list --all from outside Git includes legacy worktrees and estimates only eligible space", async () => {
  const root = await realpath(await mkdtemp(path.join(tmpdir(), "redcode-inventory-")))
  const repo = path.join(root, "repo")
  const outside = path.join(root, "outside")
  const home = path.join(root, "home")
  const old = path.join(repo, ".red", "worktrees", "legacy")
  const active = path.join(home, ".red", "worktrees", "repo-bucket", "2026-12-09-active")
  const external = path.join(root, "external")
  const dirty = path.join(root, "dirty")
  const ahead = path.join(root, "ahead")
  const forgottenRepo = path.join(root, "forgotten-repo")
  const forgottenTree = path.join(home, "data", "opencode", "worktree", "abc123", "old-task")
  const longRunning = path.join(root, "long-running")
  let liveStatusAvailable = true
  const used = Date.now() + 60_000
  const paths: string[] = []
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch(request) {
      const url = new URL(request.url)
      paths.push(url.pathname)
      if (url.pathname === "/api/info") return Response.json({ pid: process.pid, version: "local" })
      if (url.pathname === "/api/project")
        return Response.json([{ id: "repo", canonical: repo, vcs: "git", sandboxes: [] }])
      if (url.pathname === "/api/worktree")
        return Response.json(
          [old, active, longRunning, dirty, ahead].map((directory) => ({ directory, strategy: "git" })),
        )
      if (url.pathname === "/api/session/active" && liveStatusAvailable)
        return Response.json({ data: { ses_running: { type: "running" } } })
      if (url.pathname === "/api/session")
        return Response.json({
          data: url.searchParams.has("cursor")
            ? [
                {
                  id: "ses_active",
                  location: { directory: path.join(active, "src") },
                  time: { updated: 1, viewed: used },
                },
                { id: "ses_running", location: { directory: longRunning }, time: { updated: 1 } },
              ]
            : [],
          cursor: { next: url.searchParams.has("cursor") ? null : "second" },
        })
      return new Response("Unexpected request", { status: 404 })
    },
  })
  try {
    await Promise.all([repo, home, outside].map((directory) => mkdir(directory)))
    await $`git init -b main`.cwd(repo).quiet()
    await $`git -c user.name=Fixture -c user.email=test@example.com -c commit.gpgsign=false commit --allow-empty -m initial`
      .cwd(repo)
      .quiet()
    for (const directory of [old, active, longRunning, external, dirty, ahead])
      await $`git worktree add --detach -- ${directory} HEAD`.cwd(repo).quiet()
    await $`git -c user.name=Fixture -c user.email=test@example.com -c commit.gpgsign=false commit --allow-empty -m pending`
      .cwd(ahead)
      .quiet()
    await $`git clone --local -- ${repo} ${forgottenRepo}`.quiet()
    await $`git worktree add --detach -- ${forgottenTree} HEAD`.cwd(forgottenRepo).quiet()
    await mkdir(path.join(active, "src"))
    await writeFile(path.join(dirty, "draft.txt"), "keep")
    const state = path.join(home, "state")
    const registration = path.join(state, "opencode", "service-local.json")
    await mkdir(path.dirname(registration), { recursive: true })
    await writeFile(registration, JSON.stringify({ url: server.url.href, pid: process.pid, version: "local" }))
    const command = [
      process.execPath,
      "--preload",
      Bun.resolveSync("@opentui/solid/preload", import.meta.dir),
      path.resolve(import.meta.dir, "../src/index.ts"),
      "worktrees",
      "list",
      "--all",
    ]
    const env = {
      ...process.env,
      REDCODE_TEST_HOME: home,
      OPENCODE_TEST_HOME: home,
      XDG_STATE_HOME: state,
      XDG_DATA_HOME: path.join(home, "data"),
      XDG_CACHE_HOME: path.join(home, "cache"),
      XDG_CONFIG_HOME: path.join(home, "config"),
      OPENCODE_DISABLE_MODELS_FETCH: "1",
    }
    async function run(args: string[]) {
      const child = Bun.spawn([...command, ...args], {
        cwd: outside,
        env,
        stdout: "pipe",
        stderr: "pipe",
        timeout: 30_000,
      })
      const [stdout, stderr, exit] = await Promise.all([
        new Response(child.stdout).text(),
        new Response(child.stderr).text(),
        child.exited,
      ])
      expect(exit, stderr).toBe(0)
      return stdout
    }
    const report = JSON.parse(await run(["--json"]))
    expect(report.worktrees).toHaveLength(7)
    expect(report.worktrees).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ path: forgottenTree, repository: forgottenRepo, registered: false, reclaimable: false }),
        expect.objectContaining({ path: old, reclaimable: true }),
        expect.objectContaining({ path: active, activity: used, current: true, reclaimable: false }),
        expect.objectContaining({ path: longRunning, current: true, reclaimable: false }),
        expect.objectContaining({ path: external, registered: false, reclaimable: false }),
        expect.objectContaining({ path: dirty, changes: { tracked: 0, untracked: 1 }, reclaimable: false }),
        expect.objectContaining({ path: ahead, ahead: 1, reclaimable: false }),
      ]),
    )
    expect(report.reclaimableBytes).toBe((await Bun.file(path.join(old, ".git")).arrayBuffer()).byteLength)
    const table = await run([])
    expect(table).toContain("Last use:")
    expect(table).toContain("Estimated reclaimable:")
    expect(table).toContain(old)
    liveStatusAvailable = false
    const legacyReport = JSON.parse(await run(["--json"]))
    expect(legacyReport.reclaimableBytes).toBeNull()
    expect(legacyReport.worktrees).toHaveLength(7)
    expect(legacyReport.warnings).toHaveLength(1)
    expect(paths).not.toContain("/api/location")
  } finally {
    server.stop(true)
    await rm(root, { recursive: true, force: true })
  }
}, 90_000)
