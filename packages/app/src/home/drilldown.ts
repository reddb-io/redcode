import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/solid-query"
import type { ModelRef, SessionInfo } from "@opencode/client/promise"
import { createEffect, createMemo, createSignal, onCleanup } from "solid-js"
import { resolveDashboardPeriod, type DashboardPeriod } from "@reddb-io/design-system/data/dashboard-period"
import { ServerConnection } from "@/runtime/server/registry"
import type { HomeController } from "./model"

type Filter = "running" | "attention" | ModelRef

export function createHomeDrilldown(home: HomeController) {
  const client = useQueryClient()
  const context = home.server.focusedContext
  const host = () => {
    const conn = home.server.focused()
    return conn && ServerConnection.key(conn)
  }
  const project = () => home.project.selected()?.id
  // Opened folders can share the global project ID, or have no Git project ID at all.
  const folder = () => (!project() || project() === "global" ? home.selection.value().directory : undefined)
  const connected = () => context()?.sdk.connection.status() === "connected"
  const [filter, select] = createSignal<Filter>()
  const [period, setPeriod] = createSignal<DashboardPeriod | null>("last_7d")
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const stats = useQuery(() => {
    const sdk = context()?.sdk
    const selection = period()
    const scope = project()
    const scopeDirectory = folder()
    return {
      queryKey: ["home-activity", host(), scope, scopeDirectory, timezone, selection],
      enabled: connected(),
      retry: false,
      staleTime: 60_000,
      queryFn: async ({ signal }) => {
        const now = new Date()
        const range = selection && resolveDashboardPeriod(selection, now, timezone)
        const report = await sdk!.api.session.stats(
          {
            from: range ? Date.parse(range.from) : undefined,
            to: range ? Date.parse(range.to) : now.getTime(),
            project: scope,
            scopeDirectory,
            timezone,
            tools: "none",
          },
          { signal },
        )
        if (scopeDirectory && report.range.scopeDirectory !== scopeDirectory)
          throw new Error("The server did not apply the requested session directory")
        return report
      },
    }
  })
  const activeKey = () => ["session-active", `${host()}:`]
  const attentionKey = () => ["agents-attention", host()]
  const active = useQuery(() => ({
    queryKey: activeKey(),
    enabled: connected(),
    retry: false,
    refetchInterval: 5000,
    queryFn: ({ signal }) => context()!.sdk.api.session.active({ signal }),
  }))
  const attention = useQuery(() => ({
    queryKey: attentionKey(),
    enabled: connected(),
    retry: false,
    refetchInterval: 5000,
    queryFn: ({ signal }) => context()!.sdk.api.server.attention({ signal }),
  }))
  createEffect(() => {
    const sdk = context()?.sdk
    if (!sdk) return
    const executionKey = activeKey()
    const requestKey = attentionKey()
    onCleanup(
      sdk.event.listen((event) => {
        switch (event.type) {
          case "session.execution.started":
          case "session.execution.succeeded":
          case "session.execution.failed":
          case "session.execution.interrupted":
            void client.invalidateQueries({ queryKey: executionKey, exact: true })
            break
          case "permission.asked":
          case "permission.replied":
          case "form.created":
          case "form.replied":
          case "form.cancelled":
            void client.invalidateQueries({ queryKey: requestKey, exact: true })
            break
        }
      }),
    )
  })

  const ids = createMemo(() => Object.keys(active.data ?? {}).sort())
  // Active children need not be in the recent root-session index. Fetch only missing headers.
  const missing = createMemo(() => ids().filter((id) => !context()?.data.session.get(id)))
  const headers = useQuery(() => {
    const sdk = context()?.sdk
    const entries = missing()
    const server = host()
    return {
      queryKey: ["home-active-headers", server, entries],
      enabled: connected() && entries.length > 0,
      retry: false,
      staleTime: 30_000,
      queryFn: async ({ signal }) => {
        const rows: SessionInfo[] = []
        for (const id of entries) {
          signal.throwIfAborted()
          const session = await client.fetchQuery({
            queryKey: ["home-session-header", server, id],
            staleTime: 30_000,
            retry: false,
            queryFn: ({ signal }) => sdk!.api.session.get({ sessionID: id }, { signal }),
          })
          rows.push(session)
        }
        return rows
      },
    }
  })
  const inProject = (session: SessionInfo) =>
    (!project() || session.projectID === project()) && (!folder() || session.location.directory === folder())
  const running = createMemo(() => {
    const known = new Map(headers.data?.map((session) => [session.id, session]))
    return ids().flatMap((id) => {
      const session = context()?.data.session.get(id) ?? known.get(id)
      return session && inProject(session) ? [session] : []
    })
  })
  const needsMe = createMemo(() =>
    (attention.data?.data ?? [])
      .filter((entry) => (entry.permissions.length || entry.forms.length) && inProject(entry.session))
      .map((entry) => entry.session),
  )
  const model = useInfiniteQuery(() => {
    const selected = filter()
    const ref = typeof selected === "object" ? selected : undefined
    const range = stats.data?.range
    const scope = project()
    const scopeDirectory = folder()
    const sdk = context()?.sdk
    return {
      queryKey: [
        "home-model-sessions",
        host(),
        scope,
        scopeDirectory,
        range?.from,
        range?.to,
        ref?.providerID,
        ref?.id,
        ref?.variant,
      ],
      enabled: connected() && !!range && !!ref && !stats.isError,
      initialPageParam: undefined as string | undefined,
      retry: false,
      queryFn: ({ pageParam, signal }) =>
        sdk!.api.session.modelSessions(
          {
            from: range!.from,
            to: range!.to,
            project: scope,
            scopeDirectory,
            providerID: ref!.providerID,
            modelID: ref!.id,
            variant: ref!.variant,
            before: pageParam,
          },
          { signal },
        ),
      getNextPageParam: (page) => page.next ?? undefined,
    }
  })
  const runningPending = () => active.isPending || (missing().length > 0 && headers.isPending)
  const runningError = () => active.isError || (missing().length > 0 && headers.isError)
  const partial = () => (attention.data?.unavailable.length ?? 0) > 0
  return {
    period,
    setPeriod,
    timezone,
    stats,
    filter,
    select,
    connected,
    runningCount: () => (connected() && !runningPending() && !runningError() ? running().length : undefined),
    attentionCount: () =>
      connected() && !attention.isPending && !attention.isError && !partial() ? needsMe().length : undefined,
    sessions: createMemo(() => {
      if (!connected()) return []
      if (filter() === "running") return running()
      if (filter() === "attention") return needsMe()
      return model.data?.pages.flatMap((page) => page.data) ?? []
    }),
    pending: () =>
      connected() &&
      (filter() === "running"
        ? runningPending()
        : filter() === "attention"
          ? attention.isPending
          : stats.isPending || (!stats.isError && model.isPending)),
    error: () =>
      !connected() ||
      (filter() === "running"
        ? runningError()
        : filter() === "attention"
          ? attention.isError
          : stats.isError || model.isError),
    partial: () => filter() === "attention" && partial(),
    more: () => typeof filter() === "object" && model.hasNextPage,
    loadingMore: () => model.isFetchingNextPage,
    next: () => void model.fetchNextPage(),
    retry: () => {
      if (filter() === "attention") return void attention.refetch()
      if (filter() === "running") {
        void active.refetch()
        if (missing().length) void headers.refetch()
        return
      }
      if (stats.isError) void stats.refetch()
      else void model.refetch()
    },
  }
}
export type HomeDrilldown = ReturnType<typeof createHomeDrilldown>
