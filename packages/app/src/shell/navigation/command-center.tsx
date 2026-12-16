import type { HarnessListOutput, HarnessRun, HarnessRunActivity } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { TextField } from "@opencode/ui/text-field"
import { badge } from "@reddb-io/design-system/contracts/badge"
import { checkbox } from "@reddb-io/design-system/contracts/checkbox"
import { Key } from "@solid-primitives/keyed"
import { createMemo, createSignal, For, Show } from "solid-js"
import { uuid } from "@/runtime/persistence/uuid"
import { errorMessage } from "@/shell/layout/helpers"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"

const filters = ["All", "Working", "Needs input", "Queued", "Problems"] as const
type Filter = (typeof filters)[number]
type Row = { run: HarnessRun; activity: HarnessRunActivity }

const decisions = {
  permission: "Approval",
  question: "Question",
  plan: "Plan review",
  unsupported: "Unsupported request",
}

function matches({ run, activity }: Row, filter: Filter) {
  switch (filter) {
    case "All":
      return true
    case "Working":
      return activity.working
    case "Needs input":
      return activity.requests > 0 || run.state === "waiting"
    case "Queued":
      return run.queued > 0
    case "Problems":
      return ["failed", "unknown", "interrupted"].includes(run.state)
  }
}

function canQueue(run: HarnessRun) {
  return ["ready", "running", "waiting"].includes(run.state)
}

export function CommandCenter(props: {
  snapshot: HarnessListOutput
  current: string
  inspect: (id: string) => void
  queue: (runID: string, id: string, text: string) => Promise<unknown>
  refresh: () => void
  stale: boolean
}) {
  const language = useLanguage()
  const choice = checkbox()
  const [state, set] = createStore({ search: "", filter: "All" as Filter, limit: 40, folded: {} as Record<string, boolean> })
  const browsing = () => state.filter === "All" && !state.search.trim()
  const rows = createMemo(() => {
    const runs = new Map(props.snapshot.runs.map((run) => [run.id, run]))
    return (props.snapshot.activity ?? []).flatMap((activity) => {
      const run = runs.get(activity.runID)
      return run ? [{ run, activity }] : []
    })
  })
  const counts = createMemo(() => filters.map((filter) => rows().filter((row) => matches(row, filter)).length))
  const [targets, select] = createSignal<string[]>([])
  const [instruction, edit] = createSignal("")
  const [sending, pending] = createSignal(false)
  const [report, summarize] = createSignal("")
  const retry = new Map<string, { text: string; id: string }>()
  const byID = createMemo(() => new Map(props.snapshot.runs.map((run) => [run.id, run])))
  function toggle(id: string) {
    if (sending()) return
    select((ids) => (ids.includes(id) ? ids.filter((item) => item !== id) : [...ids, id]))
  }
  async function submit() {
    const text = instruction().trim()
    const ids = targets()
    if (sending() || props.stale || !text || !ids.length) return
    pending(true)
    summarize("")
    const failures = new Map<string, string>()
    // Bound admission requests. Each provider executes its own queue independently.
    for (let i = 0; i < ids.length; i += 4) {
      await Promise.all(
        ids.slice(i, i + 4).map(async (id) => {
          const run = byID().get(id)
          if (!run || !canQueue(run) || props.stale) {
            failures.set(id, "Run unavailable")
            return
          }
          const previous = retry.get(id)
          const message = previous?.text === text ? previous : { text, id: uuid() }
          retry.set(id, message)
          try {
            await props.queue(id, message.id, text)
            retry.delete(id)
          } catch (error) {
            failures.set(id, errorMessage(error, "Could not queue instruction"))
          }
        }),
      )
    }
    select(ids.filter((id) => failures.has(id)))
    if (!failures.size) edit("")
    summarize(
      [
        `Accepted by ${ids.length - failures.size} of ${ids.length} runs.`,
        ...Array.from(failures, ([id, reason]) => `${id} · ${reason}`),
      ].join("\n"),
    )
    pending(false)
    props.refresh()
  }
  const visible = createMemo(() => {
    const parts = state.search.toLowerCase().trim().split(/\s+/).filter(Boolean)
    const selected = new Set<string>()
    const include = new Set<string>()
    const parents = new Set<string>()
    // Reverse preorder adds ancestors once, even for a very deep delegation chain.
    for (let i = rows().length - 1; i >= 0; i--) {
      const row = rows()[i]
      const { run, activity } = row
      const text = parts.length
        ? [
            run.driver,
            run.model,
            run.effectiveModel,
            run.host,
            run.directory,
            run.id,
            run.nativeID,
            activity.parentSessionID,
          ]
            .join(" ")
            .toLowerCase()
            .replaceAll("\\", "/")
        : ""
      if (matches(row, state.filter) && parts.every((part) => text.includes(part.replaceAll("\\", "/")))) {
        selected.add(run.id)
        include.add(run.id)
      }
      if (include.has(run.id) && activity.parentRunID) {
        include.add(activity.parentRunID)
        parents.add(activity.parentRunID)
      }
    }
    const hidden = new Set<string>()
    return rows().flatMap((row) => {
      if (!include.has(row.run.id)) return []
      const parent = row.activity.parentRunID
      if (parent && hidden.has(parent)) {
        hidden.add(row.run.id)
        return []
      }
      const expandable = browsing() && parents.has(row.run.id)
      const folded = expandable && !!state.folded[row.run.id]
      if (folded) hidden.add(row.run.id)
      return [{ ...row, context: !selected.has(row.run.id), expandable, folded }]
    })
  })
  return (
    <section aria-label="Agent Command Center" class="flex min-w-0 flex-col gap-3">
      <div class="flex flex-wrap items-center gap-1">
        <For each={filters}>
          {(filter, index) => (
            <Button
              size="small"
              variant={state.filter === filter ? "outline" : "ghost"}
              aria-pressed={state.filter === filter}
              onClick={() => set({ filter, limit: 40 })}
            >
              {filter} <span class="font-mono tabular-nums text-ink-muted">{counts()[index()]}</span>
            </Button>
          )}
        </For>
      </div>
      <TextField
        label="Search runs"
        hideLabel
        placeholder="Search by project, agent, model or ID"
        value={state.search}
        onChange={(search) => set({ search, limit: 40 })}
      />
      <Show when={props.stale}>
        <p role="alert">Refresh failed. Showing the last available runs.</p>
      </Show>
      <Show when={visible().length}>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            size="small"
            variant="ghost"
            disabled={sending() || props.stale}
            onClick={() =>
              select((ids) => [
                ...new Set([
                  ...ids,
                  ...visible()
                    .slice(0, state.limit)
                    .filter((row) => !row.context && canQueue(row.run))
                    .map((row) => row.run.id),
                ]),
              ])
            }
          >
            Select visible matches
          </Button>
        </div>
      </Show>
      <Show when={targets().length}>
        <div class="flex flex-col gap-2">
          <div class="max-h-32 overflow-y-auto text-12-regular" aria-label="Selected runs">
            <For each={targets()}>
              {(id) => (
                <div class="break-words">
                  {byID().get(id)?.directory} · {id}
                </div>
              )}
            </For>
          </div>
          <TextField label="Shared instruction" value={instruction()} disabled={sending()} onChange={edit} />
          <div class="flex flex-wrap items-center gap-2">
            <Button
              size="small"
              variant="contrast"
              disabled={sending() || props.stale || !instruction().trim()}
              onClick={() => void submit()}
            >
              {sending() ? "Sending…" : `Queue for ${targets().length} ${targets().length === 1 ? "run" : "runs"}`}
            </Button>
            <Button
              size="small"
              variant="ghost"
              disabled={sending()}
              onClick={() => {
                select([])
                edit("")
                retry.clear()
                summarize("")
              }}
            >
              Clear selection
            </Button>
          </div>
        </div>
      </Show>
      <Show when={report()}>
        <p class="whitespace-pre-wrap break-words text-12-regular" role="status">
          {report()}
        </p>
      </Show>
      <Show
        when={visible().length}
        fallback={
          <p role="status" class="text-ink-muted">
            No matching runs.
          </p>
        }
      >
        <div class="max-h-80 overflow-y-auto rounded-md border border-muted" role="list" aria-label="Agent runs">
          <Key each={visible().slice(0, state.limit)} by={(row) => row.run.id}>
            {(row) => {
              const run = () => row().run
              const info = () => row().activity
              const path = () => run().directory.replaceAll("\\", "/")
              const selected = () => props.current === run().id
              return (
                <div
                  role="listitem"
                  class="flex min-w-0 items-center gap-2 border-b border-muted px-2 py-2 last:border-b-0"
                  classList={{ "bg-surface-raised-base": selected() }}
                >
                  <span class={choice.root()}>
                    <input
                      class={choice.control()}
                      type="checkbox"
                      aria-label={`Select ${run().id}`}
                      checked={targets().includes(run().id)}
                      disabled={sending() || (!canQueue(run()) && !targets().includes(run().id))}
                      onChange={() => toggle(run().id)}
                    />
                    <span aria-hidden="true" class={choice.box()} />
                    <span aria-hidden="true" class={choice.mark()} />
                  </span>
                  <div
                    class="flex min-w-0 flex-1 flex-col gap-1"
                    style={{ "padding-inline-start": Math.min(info().depth, 5) * 12 + "px" }}
                  >
                    <div class="flex flex-wrap items-center gap-1">
                      <Show when={info().parentRunID || info().parentSessionID}>
                        <span aria-label="Delegated run" class="text-ink-muted">
                          ↳
                        </span>
                      </Show>
                      <span class="truncate text-13-medium" title={path()}>
                        {path().split("/").at(-1) || path()} · {language.t(`harness.driver.${run().driver}`)}
                      </span>
                      <span class={badge()}>
                        {info().decision
                          ? decisions[info().decision!]
                          : info().waitingOnTask && run().state === "ready"
                            ? "Waiting on tasks"
                            : language.t(`harness.state.${run().state}`)}
                      </span>
                      <Show when={row().expandable}>
                        <Button
                          variant="ghost"
                          size="small"
                          aria-expanded={!row().folded}
                          onClick={() => set("folded", run().id, !row().folded)}
                        >
                          {row().folded ? "Show children" : "Hide children"}
                        </Button>
                      </Show>
                      <Show when={row().folded && info().descendantDecision}>
                        {(kind) => <span class={badge()}>Child · {decisions[kind()]}</span>}
                      </Show>
                      <Show when={row().context}>
                        <span class="text-ink-muted">Parent</span>
                      </Show>
                    </div>
                    <span class="truncate font-mono text-12-regular text-ink-muted" title={run().id}>
                      {[run().model ?? run().effectiveModel, run().id].filter(Boolean).join(" · ")}
                    </span>
                    <Show when={info().requests || run().queued || info().activeTasks || info().activeDescendants}>
                      <div class="flex flex-wrap gap-2 text-12-regular">
                        <Show when={info().requests}>
                          <span class="font-medium">Requests · {info().requests}</span>
                        </Show>
                        <Show when={run().queued}>
                          <span>Queued · {run().queued}</span>
                        </Show>
                        <Show when={info().activeTasks}>
                          <span>Live tasks · {info().activeTasks}</span>
                        </Show>
                        <Show when={info().activeDescendants}>
                          <span>Active children · {info().activeDescendants}</span>
                        </Show>
                      </div>
                    </Show>
                  </div>
                  <Button
                    size="small"
                    variant={info().requests ? "contrast" : "outline"}
                    aria-pressed={selected()}
                    onClick={() => props.inspect(run().id)}
                  >
                    Inspect
                  </Button>
                </div>
              )
            }}
          </Key>
          <Show when={visible().length > state.limit}>
            <Button size="small" variant="ghost" onClick={() => set("limit", (limit) => limit + 40)}>
              Show more runs
            </Button>
          </Show>
        </div>
      </Show>
    </section>
  )
}
