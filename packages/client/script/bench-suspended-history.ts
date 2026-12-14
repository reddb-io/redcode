// Run manually with Bun from packages/client. This measures the client store in
// JavaScriptCore, excluding Chromium, GPUI, renderer caches and server history.
import { heapStats } from "bun:jsc"
import { createRoot } from "solid-js"
import { OpenCode } from "@opencode/client/promise"
import { createData } from "@opencode/client/solid"

const tabs = Array.from({ length: 200 }, (_, i) => "ses_history_" + i)
const perTab = 100
const api = OpenCode.make({
  baseUrl: "http://opencode.local",
  fetch: async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    const session = url.pathname.split("/")[3]
    const data = Array.from({ length: Number(url.searchParams.get("limit")) }, (_, index) => {
      const id = "msg_" + session + "_" + (perTab - index)
      return { type: "user", id, text: (id + " message body ").repeat(32), time: { created: perTab - index } }
    })
    return Response.json({ data, cursor: {} })
  },
})
const client = createRoot((dispose) => ({
  dispose,
  data: createData({
    api: () => api,
    directory: "/synthetic",
    initialMessageLimit: () => perTab,
    event: { on: () => () => {}, listen: () => () => {} },
  }),
}))

const message = client.data.session.message
async function snapshot() {
  const rows = tabs.reduce((total, id) => total + message.list(id).length, 0)
  await Bun.sleep(0)
  Bun.gc(true)
  return { rows, heapBytes: heapStats().heapSize }
}

try {
  const empty = await snapshot()
  for (const id of tabs) await message.sync(id)
  const loaded = await snapshot()
  for (const id of tabs.slice(1)) message.suspend(id)
  const suspended = await snapshot()
  message.rebalance(true)
  const pressure = await snapshot()
  if (
    loaded.rows !== tabs.length * perTab ||
    suspended.rows !== perTab + (tabs.length - 1) * 15 ||
    pressure.rows !== perTab
  )
    throw new Error("Unexpected transcript retention")
  console.log(JSON.stringify({ tabs: tabs.length, perTab, empty, loaded, suspended, pressure }))
} finally {
  client.dispose()
}
