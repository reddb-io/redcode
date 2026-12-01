import { createMemo, For, onCleanup, Show } from "solid-js"
import { createStore } from "solid-js/store"
import type { LocationRef, ServerCreatorPluginCreatorPluginPanelOutput } from "@opencode/client/promise"
import { ReactView } from "@opencode/ui/react-view"
import { PanelMetrics } from "./panel-metrics.react"
import { Button } from "@opencode/ui/button"
import { createKeyed, createLatest, useExtension, type ServerRef } from "../sdk"
import type definition from "./index"

type Value = ServerCreatorPluginCreatorPluginPanelOutput["data"]

function Result(props: { value: Value; depth: number }) {
  const render = () => {
    const value = props.value
    if (value === null) return "—"
    if (typeof value !== "object") return String(value)
    if (props.depth >= 3) return <pre class="whitespace-pre-wrap break-words">{JSON.stringify(value, null, 2)}</pre>
    if (Array.isArray(value))
      return (
        <ol class="space-y-2">
          <For each={value} fallback={<li>—</li>}>
            {(row) => (
              <li class="rounded border border-elevation-base-border p-2">
                <Result value={row} depth={props.depth + 1} />
              </li>
            )}
          </For>
        </ol>
      )
    return (
      <dl class="space-y-1">
        <For each={Object.entries(value)}>
          {([key, field]) => (
            <div class="grid grid-cols-[minmax(5rem,30%)_1fr] gap-2 border-b border-elevation-base-border py-1">
              <dt class="break-words text-ink-muted">{key.replace(/([a-z])([A-Z])/g, "$1 $2")}</dt>
              <dd class="min-w-0 break-words">
                <Result value={field} depth={props.depth + 1} />
              </dd>
            </div>
          )}
        </For>
      </dl>
    )
  }
  return <>{render()}</>
}

export default function PluginPanel(props: { server: ServerRef; location: LocationRef; id: string }) {
  const ctx = useExtension<typeof definition>()
  const [state, set] = createStore({ inventory: 0, action: 0, refresh: 0, selection: "" })
  const api = () => props.server.client["server.creatorPlugin"].creator.plugin
  const plugins = createLatest(
    () => ({ server: props.server.client, id: props.id, location: props.location, n: state.inventory }),
    ({ location, id }, signal) =>
      api()
        .list({ location }, { signal })
        .then((r) => r.data.find((item) => item.id === id)),
  )
  createKeyed(
    () => props.server.data,
    (data) => {
      const refresh = () => set("inventory", (n) => n + 1)
      onCleanup(data.on("creator.plugin.updated", refresh))
      onCleanup(data.on("plugin.updated", refresh))
    },
  )
  const active = createMemo(() =>
    !plugins.error && plugins.latest?.runtime === "active" && plugins.latest.panel ? plugins.latest : undefined,
  )
  const request = createMemo(() => {
    const plugin = active()
    if (!plugin || !plugin.panel?.actions[state.action]) return
    return {
      pluginID: plugin.id,
      expectedVersion: plugin.version,
      action: state.action,
      ...(state.selection ? { selection: state.selection } : {}),
      location: props.location,
      refresh: state.refresh,
    }
  })
  const result = createLatest(
    request,
    async ({ refresh: _, ...input }, signal) => (await api().panel(input, { signal })).data,
  )
  const rows = createMemo(() => {
    const value = result.latest
    if (result.loading || result.error || !value || typeof value !== "object" || Array.isArray(value)) return
    const actions = active()?.panel?.actions ?? []
    const index = actions.findIndex((action) => action.row?.from === state.action)
    const action = actions[index]
    if (!action?.row) return
    const list = value[action.row.list]
    if (!Array.isArray(list)) return
    const key = action.row.key
    return {
      index,
      label: action.label,
      key: action.row.list,
      list: list.flatMap((item) => {
        if (!item || typeof item !== "object" || Array.isArray(item)) return []
        const id = item[key]
        return typeof id === "string" && id.length > 0 && id.length <= 128 ? [{ id, item }] : []
      }),
    }
  })
  const metrics = createMemo((): [string, number][] => {
    const value = result.latest
    if (!value || typeof value !== "object" || Array.isArray(value)) return []
    const stats = value.stats
    if (!stats || typeof stats !== "object" || Array.isArray(stats)) return []
    const entries = Object.entries(stats)
    if (entries.length > 8 || !entries.every(([, n]) => typeof n === "number")) return []
    return entries.flatMap(([label, n]) => (typeof n === "number" ? [[label, n]] : []))
  })
  const summary = () => {
    const value = result.latest
    return value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(
          Object.entries(value).filter(([key]) => key !== rows()?.key && (key !== "stats" || !metrics().length)),
        )
      : value
  }
  return (
    <section class="h-full overflow-auto p-3 text-12-regular" data-slot="creator-live-panel">
      <p class="mb-2 truncate text-ink-muted" title={props.location.directory}>
        {props.server.name} · {props.location.directory}
      </p>
      <Show
        when={active()}
        fallback={
          <p role="status">{plugins.loading ? ctx.t("plugins.loading") : ctx.t("plugins.panel.unavailable")}</p>
        }
      >
        {(plugin) => (
          <>
            <div class="mb-3 flex flex-wrap items-center gap-1">
              <For each={plugin().panel?.actions}>
                {(action, index) => (
                  <Show when={!action.row}>
                    <Button
                      size="small"
                      variant={state.action === index() ? "outline" : "ghost"}
                      aria-pressed={state.action === index()}
                      onClick={() => set({ action: index(), selection: "" })}
                    >
                      {action.label}
                    </Button>
                  </Show>
                )}
              </For>
              <Button
                size="small"
                variant="ghost"
                disabled={result.loading}
                onClick={() => set("refresh", (n) => n + 1)}
              >
                {ctx.t("plugins.panel.refresh")}
              </Button>
            </div>
            <Show when={result.loading}>
              <p role="status">{ctx.t("plugins.panel.reading", { server: props.server.name })}</p>
            </Show>
            <Show when={result.error}>
              <p role="alert">{String(result.error)}</p>
            </Show>
            <Show when={!result.loading && !result.error && result.latest !== undefined}>
              <Show when={metrics().length}>
                <ReactView component={PanelMetrics} props={{ metrics: metrics() }} />
              </Show>
              <Show when={rows()}>
                {(items) => (
                  <ol class="mb-3 space-y-1" aria-label={items().key}>
                    <For each={items().list}>
                      {(row) => (
                        <li>
                          <Button
                            size="small"
                            variant="outline"
                            onClick={() => set({ action: items().index, selection: row.id })}
                          >
                            {row.id}
                          </Button>
                        </li>
                      )}
                    </For>
                  </ol>
                )}
              </Show>
              <Show when={metrics().length || rows()} fallback={<Result value={summary()!} depth={0} />}>
                <details>
                  <summary class="cursor-pointer text-ink-muted">{ctx.t("plugins.panel.details")}</summary>
                  <Result value={summary()!} depth={0} />
                </details>
              </Show>
            </Show>
          </>
        )}
      </Show>
      <Show when={plugins.error}>
        <p role="alert">{String(plugins.error)}</p>
      </Show>
    </section>
  )
}
