/** @jsxImportSource react */
import { useEffect, useState } from "react"
import { Button } from "@reddb-io/design-system/base/Button"
import { quietControl } from "@reddb-io/design-system/base/recipes"
import type { NavigationView } from "./view"
import type { NavigationController } from "./controller"
import { sessionLabel } from "@/session/title"

type Choice = { id: string; key: string; title: string }
type Selection = {
  ids: Set<string>
  anchor?: string
  confirm?: boolean
  busy?: boolean
  issues?: string[]
}

// A project and Recents can both display the same session. Range endpoints are
// row keys, while mutations always address distinct session IDs.
function visible(view: NavigationView) {
  const open = (section: string) => view.tree.filtered || view.sections[section]
  const rows = (items: NavigationView["tree"]["recents"], prefix = "") =>
    items.map(({ session }) => ({
      id: session.id,
      key: prefix + "session:" + session.id,
      title: sessionLabel(session),
    }))
  const tree = view.tree
  return [
    ...(open("pinned") ? rows(tree.pinned) : []),
    ...(tree.grouping === "attention"
      ? tree.activity.flatMap((group) => (open(group.id) ? rows(group.items, "activity:") : []))
      : [
          ...(open("projects") ? tree.projects.flatMap((p) => (p.expanded ? rows(p.sessions) : [])) : []),
          ...(open("recents") ? rows(tree.recents, "recent:") : []),
        ]),
  ]
}

export function useSessionSelection(view: NavigationView, navigation: NavigationController) {
  const [state, set] = useState<Selection>()
  const order = state ? visible(view) : []
  const all = new Map(order.map((row) => [row.id, row]))
  const selected = [...all.values()].filter((row) => state?.ids.has(row.id))
  const busy = !!state?.busy
  const confirm = !!state?.confirm && selected.length === state.ids.size
  const pin = selected.some((row) => !view.sessions[row.id]?.pinned)
  const reset = () => set(undefined)

  useEffect(() => {
    set((current) => (current && !current.busy ? { ids: new Set<string>() } : current))
  }, [view.query])

  useEffect(() => set(undefined), [view.serverKey])

  useEffect(() => {
    if (!state || busy) return
    if (!view.opened || view.delegates) return set(undefined)
    if (selected.length !== state.ids.size) set({ ids: new Set(selected.map((row) => row.id)) })
  }, [view, state, busy, selected.length])

  const choose = (key: string, id: string, range: boolean) => {
    if (!state || busy) return
    const ids = new Set(state.ids)
    const start = order.findIndex((row) => row.key === state.anchor)
    const end = order.findIndex((row) => row.key === key)
    if (range && start >= 0 && end >= 0) {
      for (const row of order.slice(Math.min(start, end), Math.max(start, end) + 1)) ids.add(row.id)
      set({ ids, anchor: state.anchor })
      return
    }
    if (!ids.delete(id)) ids.add(id)
    set({ ids, anchor: key })
  }

  const archive = async (items: Choice[]) => {
    if (!state || busy || !items.length) return
    if (!confirm) return set({ ...state, confirm: true })
    set({ ids: state.ids, busy: true })
    const failures = await navigation.session.archiveSelected(items, view.serverKey)
    if (!failures.length) return reset()
    set({ ids: new Set(failures.map((row) => row.id)), issues: failures.map((row) => row.issue) })
  }

  const controls = !state ? (
    <Button
      variant="ghost"
      size="sm"
      className="text-caption"
      aria-label="Select sessions"
      onClick={() => set({ ids: new Set() })}
    >
      Select
    </Button>
  ) : (
    <div role="group" aria-label="Selected sessions" className="col-span-2 flex w-full flex-col gap-1">
      <div className="flex flex-wrap items-center gap-1 text-caption">
        <span className="px-1 font-medium tabular-nums">Selected ({selected.length})</span>
        {!busy && !confirm && (
          <Button
            variant="ghost"
            size="sm"
            aria-label="Select all visible"
            onClick={() => set({ ids: new Set(all.keys()) })}
          >
            Select all
          </Button>
        )}
        <Button variant="ghost" size="sm" disabled={busy} onClick={() => (confirm ? set({ ids: state.ids }) : reset())}>
          {confirm ? "Cancel" : "Done"}
        </Button>
      </div>
      <div className="flex flex-wrap gap-1">
        {!confirm && !busy && (
          <Button
            variant="ghost"
            size="sm"
            disabled={!selected.length}
            onClick={() => {
              for (const row of selected) {
                if (navigation.session.pinned(row.id) !== pin) navigation.session.togglePin(row.id)
              }
              set({ ids: state.ids })
            }}
          >
            {pin ? "Pin" : "Unpin"}
          </Button>
        )}
        <Button variant="ghost" size="sm" disabled={busy || !selected.length} onClick={() => void archive(selected)}>
          {busy ? "Archiving…" : confirm ? "Confirm archive" : "Archive"}
        </Button>
      </div>
      {state.issues?.length ? (
        <div role="status" className="max-h-24 overflow-auto px-1 text-caption text-ink-muted">
          {state.issues.map((issue, i) => (
            <div key={i}>{issue}</div>
          ))}
        </div>
      ) : null}
    </div>
  )
  return { active: !!state, busy, ids: state?.ids, choose, controls, reset }
}

export function SubagentSessions(props: { view: NavigationView; navigation: NavigationController }) {
  const [limit, setLimit] = useState(50)
  const data = props.view.delegates
  if (!data) return null
  const rows = data.rows
  return (
    <section aria-label="Subagent sessions" className="flex min-w-0 flex-col gap-1 px-2 text-caption">
      {!rows.length && (
        <div className="p-2 text-ink-muted">
          {data.loading ? "Loading subagents…" : data.failed ? "Could not load subagents." : "No matching subagents"}
        </div>
      )}
      {rows.slice(0, limit).map(({ session, depth, status }) => (
        <button
          key={session.id}
          type="button"
          className={quietControl({
            focus: "inset",
            class: "flex min-h-8 w-full min-w-0 items-center gap-2 rounded-sm px-2 text-start",
          })}
          style={{ paddingInlineStart: 8 + Math.min(depth, 4) * 10 }}
          title={[sessionLabel(session), session.agent, session.location.directory].filter(Boolean).join("\n")}
          onClick={() => props.navigation.session.open(session)}
        >
          <span className="min-w-0 flex-1 truncate">{sessionLabel(session)}</span>
          <span className="shrink-0 text-ink-muted">{status ?? (depth ? session.agent : "Parent")}</span>
        </button>
      ))}
      {rows.length > limit && (
        <Button variant="ghost" size="sm" onClick={() => setLimit((n) => n + 50)}>
          Show more
        </Button>
      )}
    </section>
  )
}
