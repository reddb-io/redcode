type Thread = { metadata?: Record<string, unknown> }

export function threadGroup(session: Thread) {
  const group = session.metadata?.["redcode.threadGroup"]
  return typeof group === "string" ? group.trim() : ""
}

export function partitionThreads<T extends { session: Thread }>(records: readonly T[]) {
  const buckets = new Map<string, T[]>()
  const rest: T[] = []
  for (const record of records) {
    const group = threadGroup(record.session)
    if (!group) {
      rest.push(record)
      continue
    }
    const bucket = buckets.get(group)
    if (bucket) bucket.push(record)
    else buckets.set(group, [record])
  }
  const named = Array.from(buckets, ([title, sessions]) => ({
    id: `group-${encodeURIComponent(title)}` as const, title, sessions,
  }))
  return { named, rest }
}
