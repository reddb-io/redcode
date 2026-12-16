export function indexVisibleTabs<T>(tabs: readonly T[], visibleKey: (tab: T) => string | undefined) {
  const keys: string[] = []
  const positions = new Map<string, number>()
  for (const tab of tabs) {
    const key = visibleKey(tab)
    if (key === undefined) continue
    positions.set(key, keys.length)
    keys.push(key)
  }
  return { keys, positions }
}

export function adjacentTabKey(order: string[], current: string | undefined, offset: -1 | 1) {
  if (!current || order.length === 0) return
  const index = order.indexOf(current)

  if (index === -1) return

  return order[(index + offset + order.length) % order.length]
}

export function mergeVisibleTabOrder(all: string[], current: string[], next: string[]) {
  const visible = new Set(current)
  const reordered = next.values()

  return all.map((key) => (visible.has(key) ? (reordered.next().value ?? key) : key))
}

/** Freeze visit order during a keyboard gesture. Previewing a tab never visits it. */
export function createRecentTabs() {
  let visits: string[] = []
  let cycle: string[] = []
  let index = 0

  function cancel() {
    cycle = []
    index = 0
  }

  return {
    visit(key: string | undefined, open: string[]) {
      const keep = new Set(open)
      visits = visits.filter((id) => keep.has(id) && id !== key)
      if (key && keep.has(key)) visits.unshift(key)
      if (cycle.length && (cycle[0] !== key || !keep.has(cycle[index]))) cancel()
    },
    step(current: string, visible: string[], delta: -1 | 1) {
      if (!cycle.length) {
        const remaining = new Set(visible)
        if (!remaining.delete(current) || !remaining.size) return
        cycle = [current, ...visits.filter((id) => remaining.delete(id)), ...remaining]
      }
      index = (index + delta + cycle.length) % cycle.length
      return { key: cycle[index], number: index + 1, total: cycle.length }
    },
    finish(current: string | undefined, visible: string[]) {
      const target = cycle[index]
      const valid = cycle[0] === current && target !== current && visible.includes(target)
      cancel()
      if (valid) return target
    },
    cancel,
  }
}
