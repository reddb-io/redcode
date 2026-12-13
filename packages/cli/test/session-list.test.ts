import { expect, test } from "bun:test"
import path from "node:path"
import { OPENCODE_VERSION } from "../src/version"

test("session list preserves project scope unless --all-projects is explicit", async () => {
  const cwd = path.join(import.meta.dir, "..")
  const calls: URLSearchParams[] = []
  let locations = 0
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch(request) {
      const url = new URL(request.url)
      if (url.pathname === "/api/info")
        return Response.json({ version: OPENCODE_VERSION, pid: process.pid, urls: [], paths: { tmp: cwd } })
      if (url.pathname === "/api/location") {
        locations++
        return Response.json({ directory: cwd, project: { id: "demo", directory: cwd, canonical: cwd } })
      }
      if (url.pathname !== "/api/session") return new Response("Unexpected request", { status: 404 })
      calls.push(url.searchParams)
      return Response.json({
        data: [
          {
            id: "ses_found",
            projectID: "demo",
            title: "Fix scroll",
            metadata: { "redcode.threadGroup": "Inbox" },
            location: { directory: cwd },
            cost: 0,
            tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
            time: { created: 1, updated: 2 },
          },
        ],
        cursor: {},
      })
    },
  })
  async function list(...args: string[]) {
    const child = Bun.spawn(
      [process.execPath, "run", "src/index.ts", "session", "list", "--server", server.url.href, ...args],
      {
        cwd,
        stdin: "ignore",
        stdout: "pipe",
        stderr: "pipe",
      },
    )
    const [stdout, stderr, code] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ])
    expect(code, stderr).toBe(0)
    return stdout
  }
  try {
    const result = await list(
      "--all-projects",
      "--search",
      "  scroll fix  ",
      "--archived",
      "only",
      "--max-count",
      "2",
      "--format",
      "json",
    )
    expect(JSON.parse(result)).toMatchObject([{ id: "ses_found", directory: cwd, group: "Inbox" }])
    expect(locations).toBe(0)
    expect(Object.fromEntries(calls[0]!)).toMatchObject({ search: "scroll fix", limit: "2", archived: "only" })
    expect(calls[0]!.has("project")).toBe(false)
    expect(await list("--search", "fix")).toContain("ses_found\tFix scroll\t")
    expect(locations).toBe(1)
    expect(Object.fromEntries(calls[1]!)).toMatchObject({ search: "fix", project: "demo", archived: "exclude" })
  } finally {
    server.stop(true)
  }
}, 120_000)
