import { describe, expect, test } from "bun:test"
import type { SessionInfo } from "@opencode/client/promise"
import { buildHomeSessionRecords } from "./records"
import { homeSearchIndex, scheduleHistorySearch } from "./history-search"

function row(id: string, title: string) {
  const session = {
    id,
    title,
    cost: 0,
    tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
    projectID: "demo",
    location: { directory: "D:\\dev\\My_Worktree" },
    time: { created: 1, updated: 1 },
    agent: "review",
    metadata: { "redcode.threadGroup": "Iteration 8" },
  } satisfies SessionInfo
  return buildHomeSessionRecords({
    sessions: () => [session],
    projectDirectories: () => undefined,
    projects: () => [],
  })[0]!
}

describe("Home session search", () => {
  test("keeps live titles and stable keyboard order when history arrives", () => {
    const live = row("one", "Scroll today")
    const old = row("two", "Fix Julius’s scroll at 100%")
    const find = homeSearchIndex([live, row("three", "Renamed")])
    const history = [old, row("one", "Scroll yesterday"), row("three", "Scroll again")]
    expect(find("scroll", [])).toEqual([live])
    expect(find("scroll", history)).toEqual([live, old])
    expect(find("REVIEW julius's 100% scroll D:/dev/my_ iteration", history)).toEqual([old])
    expect(find("   ", history)).toEqual([])
    expect(find("100_", history)).toEqual([])
  })

  test("matches a full session ID without title collisions", () => {
    const id = "ses_abcdefghijklmnopq"
    const match = row(id, "First")
    expect(homeSearchIndex([row("two", id)])(id, [match])).toEqual([match])
  })

  test("cancels pending reads and ignores late replies after a scope change", async () => {
    const started = Promise.withResolvers<AbortSignal>()
    const response = Promise.withResolvers<string[]>()
    const seen: string[][] = []
    const cancel = scheduleHistorySearch(
      (signal) => {
        started.resolve(signal)
        return response.promise
      },
      (items) => seen.push(items),
      true,
    )
    const signal = await started.promise
    cancel()
    response.resolve(["stale"])
    await response.promise
    expect(signal.aborted).toBe(true)
    expect(seen).toEqual([])
  })

  test("reports unavailable history separately from an empty page", async () => {
    const run = (read: () => Promise<string[]>) =>
      new Promise<boolean>((resolve) => scheduleHistorySearch(read, (_, failed) => resolve(failed), true))
    expect(await run(async () => [])).toBe(false)
    expect(await run(() => Promise.reject(new Error("offline")))).toBe(true)
  })
})
