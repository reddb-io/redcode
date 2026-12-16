import type { Database } from "bun:sqlite"
import type { Harness } from "@opencode/schema/harness"

type Input = Pick<Harness.Run, "id" | "state" | "queued"> & {
  parent?: string
  requests: number
  decision?: Harness.Request["kind"]
  activeTasks: number
  waitingOnTask: boolean
}

const urgency = { permission: 0, plan: 1, question: 2, unsupported: 3 }

function urgent(a?: Harness.Request["kind"], b?: Harness.Request["kind"]) {
  if (!a || !b) return a ?? b
  return urgency[a] <= urgency[b] ? a : b
}

/** Keep providers' own run state intact. A ready parent can still have active descendants. */
export function runForest(inputs: readonly Input[]): Harness.RunActivity[] {
  const nodes = new Map(inputs.map((item) => [item.id, item]))
  const children = new Map<string, Input[]>()
  const roots: Input[] = []
  for (const item of inputs) {
    if (!item.parent || !nodes.has(item.parent) || item.parent === item.id) {
      roots.push(item)
      continue
    }
    const list = children.get(item.parent)
    if (list) list.push(item)
    else children.set(item.parent, [item])
  }
  const seen = new Set<string>()
  const groups: Harness.RunActivity[][] = [[], [], [], []]
  function visit(root: Input) {
    if (seen.has(root.id)) return
    const group: Harness.RunActivity[] = []
    const stack: { item: Input; parent?: Harness.RunActivity }[] = [{ item: root }]
    let priority = 3
    while (stack.length) {
      const { item, parent } = stack.pop()!
      if (seen.has(item.id)) continue
      seen.add(item.id)
      const working = item.state === "starting" || item.state === "running" || item.waitingOnTask
      const attention = item.requests > 0 || item.state === "waiting"
      const problem = item.state === "failed" || item.state === "unknown" || item.state === "interrupted"
      priority = Math.min(priority, attention ? 0 : working || item.queued ? 1 : problem ? 2 : 3)
      const row: Harness.RunActivity = {
        runID: item.id,
        ...(parent ? { parentRunID: parent.runID } : {}),
        ...(item.parent?.startsWith("session:") ? { parentSessionID: item.parent.slice(8) } : {}),
        depth: parent ? parent.depth + 1 : 0,
        requests: item.requests,
        ...(item.decision && { decision: item.decision }),
        ...(item.waitingOnTask && { waitingOnTask: true }),
        activeTasks: item.activeTasks,
        activeDescendants: 0,
        working,
      }
      group.push(row)
      const subs = children.get(item.id) ?? []
      for (let i = subs.length - 1; i >= 0; i--) stack.push({ item: subs[i], parent: row })
    }
    // Count descendants bottom up, including a child blocked on an approval.
    const totals = new Map<string, number>()
    const decisions = new Map<string, Harness.Request["kind"]>()
    for (let i = group.length - 1; i >= 0; i--) {
      const row = group[i]
      const count = totals.get(row.runID) ?? 0
      const descendantDecision = decisions.get(row.runID)
      group[i] = { ...row, activeDescendants: count, ...(descendantDecision && { descendantDecision }) }
      if (!row.parentRunID) continue
      const decision = urgent(row.decision, descendantDecision)
      if (decision) decisions.set(row.parentRunID, urgent(decisions.get(row.parentRunID), decision) ?? decision)
      const active = row.working || row.requests > 0 || nodes.get(row.runID)?.state === "waiting"
      totals.set(row.parentRunID, (totals.get(row.parentRunID) ?? 0) + count + Number(active))
    }
    for (const row of group) groups[priority].push(row)
  }
  for (const root of roots) visit(root)
  // An incomplete or cyclic journal must never hide a run or trap the renderer.
  for (const item of inputs) visit(item)
  return groups.flat()
}

const active = "json_extract(data, '$.status') = 'running'"

export function createRunOverview(db: Database) {
  // Only live work participates in polling. Avoid scanning archived command outputs on every refresh.
  db.exec("CREATE INDEX IF NOT EXISTS harness_queued_by_run ON prompt(run) WHERE status='queued'")
  db.exec("CREATE INDEX IF NOT EXISTS harness_active_by_run ON native_task(run) WHERE " + active)
  return (source: readonly Harness.Run[], pending: (id: string) => readonly Pick<Harness.Request, "kind">[]) => {
    if (!source.length) return { runs: [], activity: [] }
    const counts = db
      .query<
        { run: string; total: number },
        []
      >("SELECT run, count(*) AS total FROM prompt WHERE status='queued' GROUP BY run")
      .all()
    const queued = new Map(counts.map((row) => [row.run, row.total]))
    const tasks = db
      .query<{ run: string; total: number; required: number }, []>(
        `SELECT run, count(*) AS total,
         max(CASE WHEN json_extract(data, '$.kind') = 'agent' OR json_extract(data, '$.wait.state') = 'waiting' THEN 1 ELSE 0 END) AS required
       FROM native_task WHERE ${active} GROUP BY run`,
      )
      .all()
    const running = new Map(tasks.map((row) => [row.run, row]))
    const links = db
      .query<
        { child: string; parent: string },
        []
      >("SELECT child, parent FROM harness_delegation WHERE driver <> 'redcode'")
      .all()
    const parents = new Map(links.map((row) => [row.child, row.parent]))
    const runs = source.map((run) => ({ ...run, queued: queued.get(run.id) ?? 0 }))
    const activity = runForest(
      runs.map(({ id, state, queued }) => {
        const requests = pending(id)
        return {
          id,
          state,
          queued,
          parent: parents.get(id),
          requests: requests.length,
          decision: requests.reduce<Harness.Request["kind"] | undefined>((best, request) => urgent(best, request.kind), undefined),
          activeTasks: running.get(id)?.total ?? 0,
          waitingOnTask: running.get(id)?.required === 1,
        }
      }),
    )
    return { runs, activity }
  }
}
