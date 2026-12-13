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
