import { createEffect, onCleanup, untrack } from "solid-js"
import { usePlatform } from "@/runtime/platform/platform"
import { useGlobal } from "@/runtime/server/runtime"
import { useCurrentRoute, type LayoutRoute } from "@/shell/state/layout"
import { tabKey, useTabs, type SessionTab } from "./tabs"

/** Keep a small transcript while away and release it after the last tab closes. */
export function SessionHistoryCache() {
  const tabs = useTabs()
  const global = useGlobal()
  const platform = usePlatform()
  const route = useCurrentRoute()
  let previous = new Map<string, SessionTab>()
  const closed = new Map<string, SessionTab>()
  let active: Extract<LayoutRoute, { type: "session" }> | undefined

  // One sample per window, independent of the number of tabs and connected hosts.
  const hosts = new Set<SessionTab["server"]>()
  let timer: ReturnType<typeof setTimeout> | undefined
  async function maintain() {
    const pressure = await platform.memoryPressure?.().catch(() => false)
    for (const server of hosts) {
      if (!global.serverCtx(server)?.data.session.message.rebalance(pressure ?? false)) hosts.delete(server)
    }
    timer = hosts.size ? setTimeout(maintain, 30_000) : undefined
  }
  onCleanup(() => {
    hosts.clear()
    clearTimeout(timer)
  })

  createEffect(() => {
    if (!tabs.ready()) return
    const current = route()
    const next = current.type === "session" ? current : undefined
    if (active && (active.sessionId !== next?.sessionId || active.server !== next.server)) {
      const { server, sessionId } = active
      const data = global.serverCtx(server)?.data
      if (data) {
        untrack(() => data.session.message.suspend(sessionId))
        hosts.add(server)
        timer ??= setTimeout(maintain, 30_000)
      }
    }
    active = next
    if (next) {
      const data = global.serverCtx(next.server)?.data
      untrack(() => data?.session.message.resume(next.sessionId))
    }
    const open = new Map(tabs.store.flatMap((tab) => (tab.type === "session" ? [[tabKey(tab), tab] as const] : [])))

    for (const [key, tab] of previous) {
      if (!open.has(key)) closed.set(key, tab)
    }
    previous = open

    for (const [key, tab] of closed) {
      const data = global.serverCtx(tab.server)?.data
      if (!data) {
        closed.delete(key)
        continue
      }
      const root = data.session.root(tab.sessionId)
      const stillOpen = [...open.values()].some(
        (item) =>
          item.server === tab.server &&
          (data.session.root(item.sessionId) === root ||
            (item.routeSessionId && data.session.root(item.routeSessionId) === root)),
      )
      if (stillOpen) {
        closed.delete(key)
        continue
      }
      if (current.type === "session" && current.server === tab.server && data.session.root(current.sessionId) === root)
        continue
      closed.delete(key)
      untrack(() => data.session.evictHistory(tab.sessionId))
    }
  })

  return null
}
