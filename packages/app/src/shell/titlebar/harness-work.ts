import type { HarnessListOutput } from "@opencode/client/promise"
import { useQueryClient } from "@tanstack/solid-query"
import { createSignal, onCleanup } from "solid-js"

export function working(snapshot: HarnessListOutput | undefined) {
  return (
    snapshot?.activity?.some((row) => row.working) ??
    snapshot?.runs.some((run) => run.state === "starting" || run.state === "running") ??
    false
  )
}

// Watch only servers whose command center the user has already opened. While a host is
// busy, continue checking it after leaving the view, using the same cached query.
export function useHarnessWork() {
  const client = useQueryClient()
  const cache = client.getQueryCache()
  const [active, setActive] = createSignal(false)
  const timers = new Map<string, ReturnType<typeof setInterval>>()
  function update() {
    const busy = new Set<string>()
    for (const query of cache.findAll({ queryKey: ["harnesses"] })) {
      const key = query.queryKey
      if (key.length !== 2 || typeof key[1] !== "string" || query.state.status !== "success") continue
      if (!working(client.getQueryData<HarnessListOutput>(key))) continue
      busy.add(key[1])
      if (timers.has(key[1])) continue
      timers.set(
        key[1],
        setInterval(() => {
          if (!client.isFetching({ queryKey: key, exact: true }))
            void client.refetchQueries({ queryKey: key, type: document.hidden ? "all" : "inactive", exact: true })
        }, 5000),
      )
    }
    for (const [host, timer] of timers) {
      if (busy.has(host)) continue
      clearInterval(timer)
      timers.delete(host)
    }
    setActive(busy.size > 0)
  }
  const stop = cache.subscribe((event) => {
    if (event.query.queryKey[0] === "harnesses" && (event.type === "updated" || event.type === "removed")) update()
  })
  update()
  onCleanup(() => {
    stop()
    for (const timer of timers.values()) clearInterval(timer)
  })
  return active
}
