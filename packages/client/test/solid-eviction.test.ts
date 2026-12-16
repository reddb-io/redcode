import { expect, setSystemTime, test } from "bun:test"
import { createRoot } from "solid-js"
import { createData, type CreateDataInput } from "../src/solid"
import { OpenCode, type OpenCodeEvent, type SessionInfo } from "../src/promise"

test("evicts a whole family while preserving metadata and attention", async () => {
  const setup = fixture()
  try {
    for (const id of ["ses_parent", "ses_child", "ses_grandchild", "ses_other"]) {
      await setup.data.session.message.sync(id)
      await setup.data.session.pending.sync(id)
    }
    setup.data.session.setStatus("ses_child", "running")
    setup.emit({
      id: "evt_permission",
      created: 1,
      type: "permission.asked",
      data: { id: "per_test", sessionID: "ses_child", action: "bash", resources: ["bun test"] },
    })

    setup.data.session.evict("ses_parent")

    for (const id of ["ses_parent", "ses_child", "ses_grandchild"]) {
      expect(setup.data.session.message.list(id)).toEqual([])
      expect(setup.data.session.message.get(id, "msg_page")).toBeUndefined()
      expect(setup.data.session.message.more(id)).toBe(false)
      expect(setup.data.session.message.loading(id)).toBe(false)
      expect(setup.data.session.pending.list(id)).toEqual([])
      expect(setup.data.session.input.list(id)).toEqual([])
      expect(setup.data.session.get(id)?.id).toBe(id)
    }
    expect(setup.data.session.family("ses_parent")).toEqual(["ses_parent", "ses_child", "ses_grandchild"])
    expect(setup.data.session.status("ses_child")).toBe("running")
    expect(setup.data.session.permission.list("ses_child")?.[0]?.id).toBe("per_test")
    expect(setup.data.session.message.list("ses_other")).toHaveLength(2)

    setup.emit({
      id: "evt_agent",
      created: 1,
      type: "session.agent.selected",
      durable: { aggregateID: "ses_parent", seq: 1, version: 1 },
      data: { sessionID: "ses_parent", agent: "build" },
    })
    expect(setup.data.session.message.list("ses_parent").map((item) => item.type)).toEqual(["agent-switched"])
    await setup.data.session.message.sync("ses_parent")
    expect(setup.data.session.message.list("ses_parent").map((item) => item.id)).toEqual(["msg_page"])
    await setup.data.session.message.sync("ses_grandchild")
    await setup.data.session.pending.sync("ses_grandchild")
    expect(setup.data.session.message.list("ses_grandchild")).toHaveLength(2)
    expect(setup.data.session.message.list("ses_child")).toEqual([])
  } finally {
    setup.dispose()
  }
})

test("jumping back to the live tail releases deep history but keeps local rows and reloads without gaps", async () => {
  const rows = Array.from({ length: 200 }, (_, i) => ({
    id: "msg_" + i, type: "user", text: "Row " + i, time: { created: i },
  }))
  const setup = fixture(async (url) => {
    if (!url.pathname.endsWith("/message")) return
    const end = Number(url.searchParams.get("cursor") ?? rows.length)
    const start = Math.max(0, end - Number(url.searchParams.get("limit")))
    return Response.json({ data: rows.slice(start, end).reverse(), cursor: start ? { next: String(start) } : {} })
  })
  const id = "ses_child"
  const message = setup.data.session.message
  try {
    await message.sync(id)
    await message.loadMore(id, { all: true })
    await setup.data.session.pending.sync(id)
    expect(message.list(id)).toHaveLength(201)
    message.returnToLatest(id)
    expect(message.list(id)).toHaveLength(81)
    expect(message.get(id, "msg_119")).toBeUndefined()
    expect(message.get(id, "msg_120")?.id).toBe("msg_120")
    expect(message.list(id).at(-1)?.id).toBe("msg_pending")
    await message.loadMore(id, { all: true })
    expect(message.list(id).map((row) => row.id)).toEqual([...rows.map((row) => row.id), "msg_pending"])
  } finally {
    setup.dispose()
  }
})

test("suspended history ages from fifteen to ten to three delivered rows and restores the page on demand", async () => {
  const requests: URL[] = []
  const rows = Array.from({ length: 45 }, (_, i) => ({
    id: "msg_" + i,
    type: "user",
    text: "Row " + i,
    time: { created: i },
  }))
  const setup = fixture(async (url) => {
    if (!url.pathname.endsWith("/message")) return
    requests.push(url)
    const end = Number(url.searchParams.get("cursor") ?? rows.length)
    const start = Math.max(0, end - Number(url.searchParams.get("limit")))
    return Response.json({ data: rows.slice(start, end).reverse(), cursor: start ? { next: String(start) } : {} })
  })
  const id = "ses_child"
  const message = setup.data.session.message
  const ids = () => message.list(id).map((item) => item.id)
  try {
    await message.sync(id)
    await message.loadMore(id)
    await setup.data.session.pending.sync(id)
    expect(ids()).toHaveLength(41)
    const now = Date.now()
    setSystemTime(now)
    message.suspend(id)
    expect(ids()).toEqual([...rows.slice(-15).map((row) => row.id), "msg_pending"])
    setSystemTime(now + 5 * 60_000 - 1)
    expect(message.rebalance(false)).toBe(true)
    expect(ids()).toHaveLength(16)
    setSystemTime(now + 5 * 60_000)
    message.rebalance(false)
    expect(ids()).toEqual([...rows.slice(-10).map((row) => row.id), "msg_pending"])
    expect(message.get(id, "msg_34")).toBeUndefined()
    expect(message.get(id, "msg_35")?.id).toBe("msg_35")
    setSystemTime(now + 30 * 60_000)
    message.rebalance(false)
    expect(ids()).toEqual(["msg_42", "msg_43", "msg_44", "msg_pending"])
    expect(message.trimmed(id)).toBe(true)
    message.resume(id)
    expect(message.rebalance(false)).toBe(false)
    await message.sync(id)
    expect(requests).toHaveLength(2)
    await message.loadMore(id)
    expect(requests[2]?.searchParams.has("cursor")).toBe(false)
    expect(requests[2]?.searchParams.get("order")).toBe("desc")
    expect(message.trimmed(id)).toBe(false)
    await message.loadMore(id)
    expect(ids()[0]).toBe("msg_1")
    expect(message.more(id)).toBe(true)
    await message.loadMore(id)
    expect(requests[4]?.searchParams.get("cursor")).toBe("1")
    expect(ids()).toEqual([...rows.map((row) => row.id), "msg_pending"])
    expect(message.more(id)).toBe(false)
    message.suspend(id)
    setup.emit(enqueued(id, "msg_new"))
    expect(ids().slice(-2)).toEqual(["msg_pending", "msg_new"])
    expect(ids()).toHaveLength(17)
  } finally {
    setSystemTime()
    setup.dispose()
  }
})

test("pressure drops only suspended history, keeps the inbox and fetches once on return", async () => {
  let requests = 0
  const setup = fixture(async (url) => {
    if (!url.pathname.endsWith("/message")) return
    requests++
    return Response.json({
      data: [{ id: "msg_" + requests, type: "user", text: "Delivered", time: { created: requests } }],
      cursor: { next: "earlier" },
    })
  })
  const message = setup.data.session.message
  const id = "ses_child"
  const ids = () => message.list(id).map((row) => row.id)
  try {
    await message.sync(id)
    await setup.data.session.pending.sync(id)
    await message.sync("ses_other")
    message.suspend(id)
    expect(message.rebalance(true)).toBe(false)
    expect(ids()).toEqual(["msg_pending"])
    expect(message.more(id)).toBe(false)
    expect(message.get(id, "msg_1")).toBeUndefined()
    expect(message.get("ses_other", "msg_2")).toMatchObject({ text: "Delivered" })
    setup.emit(enqueued(id, "msg_new"))
    expect(message.rebalance(false)).toBe(false)
    expect(ids()).toEqual(["msg_pending", "msg_new"])
    expect(requests).toBe(2)
    message.resume(id)
    await Promise.all([message.sync(id), message.sync(id)])
    expect(requests).toBe(3)
    expect(ids()).toEqual(["msg_3", "msg_pending", "msg_new"])
    expect(message.more(id)).toBe(true)
  } finally {
    setup.dispose()
  }
})

test("a page finishing after a quick switch cannot refill the suspended transcript", async () => {
  const requested = Promise.withResolvers<void>()
  const release = Promise.withResolvers<void>()
  const setup = fixture(async (url) => {
    if (url.searchParams.has("cursor")) {
      requested.resolve()
      await release.promise
    }
    const start = url.searchParams.has("cursor") ? 0 : 20
    return Response.json({
      data: Array.from({ length: 20 }, (_, i) => ({
        id: "msg_" + (start + 19 - i),
        type: "user",
        text: "Row",
        time: { created: start + 19 - i },
      })),
      cursor: start ? { next: "old" } : {},
    })
  })
  const id = "ses_child"
  const message = setup.data.session.message
  try {
    await message.sync(id)
    const pending = message.loadMore(id)
    await requested.promise
    message.suspend(id)
    message.resume(id)
    release.resolve()
    await pending
    expect(message.list(id)).toHaveLength(15)
    expect(message.loading(id)).toBe(false)
    expect(message.trimmed(id)).toBe(true)
  } finally {
    release.resolve()
    setup.dispose()
  }
})

test("evicting history preserves queued work and reloads the transcript", async () => {
  const setup = fixture()
  try {
    await setup.data.session.message.sync("ses_child")
    await setup.data.session.pending.sync("ses_child")
    setup.data.session.evictHistory("ses_parent")
    expect(setup.data.session.message.list("ses_child").map((item) => item.id)).toEqual(["msg_pending"])
    expect(setup.data.session.pending.list("ses_child").map((item) => item.id)).toEqual(["msg_pending"])
    await setup.data.session.message.sync("ses_child")
    expect(setup.data.session.message.list("ses_child").map((item) => item.id)).toEqual(["msg_page", "msg_pending"])
    expect(setup.data.session.pending.list("ses_child").map((item) => item.id)).toEqual(["msg_pending"])
  } finally {
    setup.dispose()
  }
})

test("evicting an in-flight read leaves the next sync invalidated", async () => {
  const requested = Promise.withResolvers<void>()
  const release = Promise.withResolvers<void>()
  let requests = 0
  const setup = fixture(async () => {
    if (++requests !== 1) return
    requested.resolve()
    await release.promise
  })
  try {
    const initial = setup.data.session.message.sync("ses_child")
    await requested.promise
    setup.data.session.evict("ses_parent")
    release.resolve()
    await initial
    await setup.data.session.message.sync("ses_child")
    expect(requests).toBe(2)
    expect(setup.data.session.message.list("ses_child")).toHaveLength(1)
  } finally {
    release.resolve()
    setup.dispose()
  }
})

test.each(["echo", "reject"] as const)("eviction preserves optimistic submissions until %s", async (mode) => {
  const release = Promise.withResolvers<void>()
  const setup = fixture(async (url) => {
    if (!url.pathname.endsWith("/prompt")) return undefined
    await release.promise
    return mode === "reject"
      ? Response.json({ message: "rejected" }, { status: 400 })
      : Response.json({ id: "msg_local" })
  })
  try {
    const request = setup.data.session.prompt({ sessionID: "ses_child", id: "msg_local", text: "local" })
    const settled = Promise.allSettled([request])
    setup.data.session.evict("ses_parent")
    expect(setup.data.session.message.list("ses_child").map((item) => ({ ...item }))).toMatchObject([
      { id: "msg_local", text: "local" },
    ])
    if (mode === "echo") setup.emit(enqueued("ses_child", "msg_local"))
    release.resolve()
    await settled
    expect(setup.data.session.message.list("ses_child")).toHaveLength(mode === "echo" ? 1 : 0)
    expect(setup.data.session.pending.list("ses_child")).toHaveLength(mode === "echo" ? 1 : 0)
  } finally {
    release.resolve()
    setup.dispose()
  }
})

function info(id: string, parentID?: string): SessionInfo {
  return {
    id,
    parentID,
    projectID: "project",
    cost: 0,
    tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
    time: { created: 0, updated: 0 },
    location: { directory: "/project" },
  }
}

function enqueued(sessionID: string, inboxID = "msg_pending"): OpenCodeEvent {
  return {
    id: `evt_${inboxID}`,
    created: 1,
    type: "session.inbox.enqueued",
    durable: { aggregateID: sessionID, seq: 1, version: 1 },
    data: { sessionID, inboxID, item: { type: "user", delivery: "steer", payload: { text: "pending" } } },
  }
}

function fixture(read?: (url: URL) => Promise<Response | void>) {
  const listeners = new Set<Parameters<CreateDataInput["event"]["listen"]>[0]>()
  const api = OpenCode.make({
    baseUrl: "http://opencode.local",
    fetch: async (input) => {
      const url = new URL(input instanceof Request ? input.url : String(input))
      const response = await read?.(url)
      if (response) return response
      const sessionID = url.pathname.split("/")[3]
      if (url.pathname.endsWith("/inbox"))
        return Response.json({
          data: [
            {
              id: "msg_pending",
              sessionID,
              type: "user",
              delivery: "steer",
              payload: { text: "pending" },
              time: { created: 1 },
            },
          ],
        })
      return Response.json({
        data: [{ id: "msg_page", type: "user", text: "page", time: { created: 0 } }],
        cursor: url.searchParams.has("cursor") ? {} : { next: "older" },
      })
    },
  })
  return createRoot((dispose) => {
    const data = createData({
      api: () => api,
      directory: "/project",
      event: {
        on: () => () => {},
        listen(handler) {
          listeners.add(handler)
          return () => listeners.delete(handler)
        },
      },
    })
    data.session.remember(info("ses_parent"))
    data.session.remember(info("ses_child", "ses_parent"))
    data.session.remember(info("ses_grandchild", "ses_child"))
    data.session.remember(info("ses_other"))
    return {
      data,
      dispose,
      emit: (details: OpenCodeEvent) => listeners.forEach((listener) => listener({ name: details.type, details })),
    }
  })
}
