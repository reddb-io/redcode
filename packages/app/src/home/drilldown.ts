import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/solid-query"
import type { ModelRef, SessionInfo } from "@opencode/client/promise"
import { owningWorktree, sameDirectory, getFilename } from "@opencode/util/path"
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
  const roots = createMemo(() => {
    const selected = home.project.selected()
    if (!selected?.id || selected.id === "global") return []
    const canonical = context()?.sync.data.project.find((item) => item.id === selected.id)?.worktree
    return [...new Set([canonical ?? selected.worktree, ...(selected.sandboxes ?? [])])]
  })
  const [choice, setChoice] = createSignal<{ server: string | undefined; project: string | undefined; root: string }>()
  const worktree = createMemo(() => {
    const current = choice()
    return current &&
      roots().length > 1 &&
      current.server === host() &&
      current.project === project() &&
      roots().includes(current.root)
      ? current.root
      : undefined
  })
  const chooseWorktree = (root: string | undefined) =>
    setChoice(root ? { server: host(), project: project(), root } : undefined)
  const connected = () => context()?.sdk.connection.status() === "connected"
  const [filter, select] = createSignal<Filter>()
  const [period, setPeriod] = createSignal<DashboardPeriod | null>("last_7d")
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const stats = useQuery(() => {
    const sdk = context()?.sdk
    const selection = period()
    const scope = project()
    const scopeDirectory = folder()
    const tree = worktree()
    return {
      queryKey: ["home-activity", host(), scope, scopeDirectory, tree, tree && roots(), timezone, selection],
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
            worktree: tree,
            timezone,
            tools: "none",
          },
          { signal },
        )
        if (tree && report.range.worktree !== tree) throw new Error("The server did not apply the requested worktree")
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
    (!project() || session.projectID === project()) &&
    (!folder() || sameDirectory(folder()!, session.location.directory))
  const pendingCheckouts = createMemo(
    () => new Map(attention.data?.data.map((entry) => [entry.session.id, entry.checkout])),
  )
  const owner = (session: SessionInfo) => {
    const checkout = pendingCheckouts().get(session.id)
    // Git resolves aliases such as Windows 8.3 paths on the host. Older servers only supply the session directory.
    return owningWorktree(session.location.directory, roots()) ?? (checkout ? roots().find((root) => sameDirectory(root, checkout)) : undefined)
  }
  const matches = (session: SessionInfo) => inProject(session) && (!worktree() || owner(session) === worktree())
  const running = createMemo(() => {
    const known = new Map(headers.data?.map((session) => [session.id, session]))
    return ids().flatMap((id) => {
      const session = context()?.data.session.get(id) ?? known.get(id)
      return session && matches(session) ? [session] : []
    })
  })
  const needsMe = createMemo(() =>
    (attention.data?.data ?? [])
      .filter((entry) => (entry.permissions.length || entry.forms.length) && inProject(entry.session))
      .map((entry) => entry.session),
  )
  const pendingByTree = createMemo(() => {
    const counts = new Map<string, number>()
    for (const session of needsMe()) {
      const root = owner(session)
      if (root) counts.set(root, (counts.get(root) ?? 0) + 1)
    }
    return counts
  })
  const waiting = createMemo(() => needsMe().filter(matches))
  const model = useInfiniteQuery(() => {
    const selected = filter()
    const ref = typeof selected === "object" ? selected : undefined
    const range = stats.data?.range
    const scope = project()
    const scopeDirectory = folder()
    const tree = worktree()
    const sdk = context()?.sdk
    return {
      queryKey: [
        "home-model-sessions",
        host(),
        scope,
        scopeDirectory,
        tree,
        tree && roots(),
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
            worktree: tree,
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
    matches,
    worktree,
    chooseWorktree,
    worktrees: createMemo(() =>
      roots().map((directory) => ({
        directory,
        name: context()?.data.location.vcs.info({ directory })?.branch.current || getFilename(directory) || directory,
        attention:
          connected() && !attention.isPending && !attention.isError && !partial()
            ? (pendingByTree().get(directory) ?? 0)
            : undefined,
      })),
    ),
    period,
    setPeriod,
    timezone,
    stats,
    filter,
    select,
    connected,
    runningCount: () => (connected() && !runningPending() && !runningError() ? running().length : undefined),
    attentionCount: () =>
      connected() && !attention.isPending && !attention.isError && !partial() ? waiting().length : undefined,
    sessions: createMemo(() => {
      if (!connected()) return []
      if (filter() === "running") return running()
      if (filter() === "attention") return waiting()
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
