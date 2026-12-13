import type { SessionInfo } from "@opencode/client/promise"
import { sessionHref } from "@/shell/routes/session"
import { partitionThreads } from "./thread-groups"
import { useDialog } from "@opencode/ui/context/dialog"
import { useNativeDialog } from "@/runtime/react/dialog"
import { sharedSource } from "@/runtime/react/source"
import { sharedLanguage } from "@/runtime/react/language"
import { ReactView } from "@/runtime/react/view"
import { DeleteHomeSessionDialog } from "./delete-dialog.react"
import { skipToken, useQuery, useQueryClient } from "@tanstack/solid-query"
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  startTransition,
  untrack,
} from "solid-js"
import { notifySessionTabsRemoved } from "@/shell/titlebar/session-events"
import { useCommand } from "@/shell/commands/command"
import {
  HOME_SESSION_INDEX_LIMIT,
  HOME_SESSION_LIMIT,
  loadHomeSessionIndex,
  mergeHomeSessionIndex,
  retainHomeSessions,
} from "@/home/sessions/index"
import { useLayout } from "@/shell/state/layout"
import { useLanguage } from "@/runtime/i18n/language"
import { ServerConnection } from "@/runtime/server/registry"
import type { ServerCtx } from "@/runtime/server/runtime"
import { sessionHasOpenTab, useTabs } from "@/shell/tabs/tabs"
import { errorMessage } from "@/shell/layout/helpers"
import { useSessionTabAvatarState } from "@/shell/layout/project-avatar-state"
import { sessionTreeIDs } from "@/session/requests/session-request-tree"
import { pathKey } from "@/workspaces/path-key"
import { fetchSessionExport, saveSessionExport, sessionExportFilename } from "@/session/commands/export"
import { usePlatform } from "@/runtime/platform/platform"
import { sessionLabel, sessionTitle } from "@/session/title"
import { showToast } from "@/shell/notifications/toast"
import { archiveHomeSession } from "./archive"
import { groupByDay } from "@/shell/navigation/model"
import type { HomeController } from "../model"
import type { HomeDrilldown } from "../drilldown"
import { buildHomeSessionRecords, homeProjectForSession, homeSessionLocation, type HomeSessionRecord } from "./records"

export type { HomeSessionRecord } from "./records"

// Keep the immutable result opaque so Solid Query does not recursively unwrap every session on mount.
const selectSessions = (sessions: SessionInfo[]) => () => sessions

export type HomeSessionGroup = {
  id: "today" | "yesterday" | "week" | "older" | `group-${string}`
  title: string
  sessions: HomeSessionRecord[]
}

export type OpenSessionOptions = { background?: boolean }

/**
 * The root sessions of one server, newest first per directory: the fetched index merged with
 * sessions the client already knows. Home and the sidemenu share the query cache entry.
 */
export function createHomeSessionIndex(
  conn: Accessor<ServerConnection.Any | undefined>,
  ctx: Accessor<ServerCtx | undefined>,
  archived: Accessor<boolean> = () => false,
) {
  const load = useQuery(() => {
    const context = ctx()
    return {
      queryKey: archived() ? (["home-sessions", conn(), "archived"] as const) : (["home-sessions", conn()] as const),
      enabled: !!context && context.sdk.connection.status() === "connected",
      queryFn: context
        ? ({ signal }: { signal: AbortSignal }) =>
            loadHomeSessionIndex((input, options) => context.sdk.api.session.list(input, options), signal, archived())
        : skipToken,
      retry: false,
      staleTime: 30_000,
      refetchOnMount: true,
      refetchOnReconnect: true,
      select: selectSessions,
    }
  })
  const sessions = createMemo(() => {
    const context = ctx()
    if (!context || !conn()) return []
    return retainHomeSessions(
      context.data.session.apply(
        mergeHomeSessionIndex(load.isPending ? [] : (load.data?.() ?? []), context.data.session.list(), archived()),
      ),
      HOME_SESSION_LIMIT,
      Date.now(),
    )
  })
  return { sessions, loading: () => load.isPending }
}

export function useSessionRename() {
  const language = useLanguage()
  const queryClient = useQueryClient()

  return async (conn: ServerConnection.Any, ctx: ServerCtx, session: SessionInfo, title: string) => {
    const next = title.trim()
    if (!next || next === sessionLabel(session)) return true

    return ctx.sdk.api.session
      .update({ sessionID: session.id, title: next })
      .then(() => {
        ctx.data.session.remember({ ...(ctx.data.session.get(session.id) ?? session), title: next })
        // Rename advances time.updated server-side; re-sync the canonical record for ordering.
        ctx.data.session.invalidate(session.id)
        void ctx.data.session.sync(session.id).catch(() => {})
        queryClient.setQueryData<SessionInfo[]>(["home-sessions", conn], (current) =>
          current?.map((item) => (item.id === session.id ? { ...item, title: next } : item)),
        )
        return true
      })
      .catch((cause) => {
        showToast({
          title: language.t("common.requestFailed"),
          description: errorMessage(cause, language.t("common.requestFailed")),
        })
        return false
      })
  }
}

export function createHomeSessionsController(home: HomeController, dashboard: HomeDrilldown) {
  const layout = useLayout()
  const tabs = useTabs()
  const command = useCommand()
  const dialog = useDialog()
  const language = useLanguage()
  const platform = usePlatform()
  const queryClient = useQueryClient()
  const renameSession = useSessionRename()
  const [archived, setArchived] = createSignal(false)
  const index = createHomeSessionIndex(home.server.focused, home.server.focusedContext, archived)

  const scoped = useQuery(() => {
    const directory = home.selection.value().directory
    const id = home.project.selected()?.id
    const scope = id && id !== "global" ? { project: id, worktree: dashboard.worktree() } : { directory }
    const ctx = home.server.focusedContext()
    const archivedMode = archived() ? "only" : "exclude"
    return {
      queryKey: ["home-sessions", home.server.focused(), "scope", scope, archivedMode],
      enabled: !!directory && ctx?.sdk.connection.status() === "connected",
      retry: false,
      queryFn: ({ signal }: { signal: AbortSignal }) => ctx!.sdk.api.session.list({
        ...scope, limit: HOME_SESSION_INDEX_LIMIT, order: "desc", parentID: null, archived: archivedMode,
      }, { signal }).then(page => page.data),
      select: selectSessions,
    }
  })
  const indexedSessions = createMemo(() => {
    const ctx = home.server.focusedContext()
    if (!ctx) return []
    return retainHomeSessions(
      ctx.data.session.apply(
        mergeHomeSessionIndex([...index.sessions(), ...(scoped.isPending ? [] : scoped.data?.() ?? [])], ctx.data.session.list(), archived()),
      ),
      HOME_SESSION_LIMIT,
      Date.now(),
    )
  })
  const allRecords = createMemo(() =>
    buildHomeSessionRecords({
      sessions: () => indexedSessions().filter(dashboard.matches),
      projectDirectories: () => undefined,
      projects: home.project.list,
      resolveProject: (session) => home.server.focusedContext()?.projects.forSession(session),
    }),
  )

  const searchRecords = createMemo(() => dashboard.filter() ? buildHomeSessionRecords({
    sessions: dashboard.sessions,
    projectDirectories: () => undefined,
    projects: home.project.list,
    resolveProject: (session) => home.server.focusedContext()?.projects.forSession(session),
  }) : allRecords())
  const records = createMemo(() => dashboard.filter() ? searchRecords() : allRecords().slice(0, HOME_SESSION_LIMIT))
  const groups = createMemo(() => groupSessions(records(), language))
  const prefetched = new Set<string>()

  const location = (record: HomeSessionRecord) => {
    const branch = home.server.focusedContext()?.data.location.vcs.info(record.session.location)?.branch.current

    return homeSessionLocation(record.session.location.directory, branch)
  }

  const syncLocations = (record?: HomeSessionRecord) => {
    if (platform.platform !== "desktop") return
    const ctx = home.server.focusedContext()

    if (!ctx) return

    if (record) {
      void ctx.data.location.vcs.sync(record.session.location).catch(() => undefined)

      return
    }

    const locations = new Map(
      records().map((record) => [pathKey(record.session.location.directory), record.session.location] as const),
    )

    void Promise.allSettled(Array.from(locations.values(), (location) => ctx.data.location.vcs.sync(location)))
  }

  createEffect(() => {
    const ctx = home.server.focusedContext()
    const conn = home.server.focused()

    if (!ctx || !conn) return
    records()
      .slice(0, 2)
      .forEach((record) => {
        const key = `${ServerConnection.key(conn)}\0${record.session.id}`

        if (prefetched.has(key)) return
        prefetched.add(key)
        void untrack(() => ctx.data.session.sync(record.session.id)).catch(() => {})
      })
  })

  command.register("home.palette", () => [
    {
      id: "command.palette",
      title: language.t("command.palette"),
      hidden: true,
      onSelect: async () => {
        const conn = home.server.focused()

        if (!conn) return
        const ctx = home.server.focusedContext()

        if (!ctx) return
        const { HomeCommandPalette } = await import("./command-palette")
        void dialog.show(() => (
          <HomeCommandPalette
            server={conn}
            onSelectSession={(entry) => {
              if (!entry.sessionID || !entry.directory || !entry.server) return
              const sessionID = entry.sessionID
              const server = entry.server
              const directory = entry.project?.worktree ?? entry.directory
              ctx.projects.open(directory)
              ctx.projects.touch(directory)
              void startTransition(() => {
                const tab = tabs.addSessionTab({ server, sessionId: sessionID })
                tabs.select(tab)
              })
            }}
          />
        ))
      },
    },
  ])

  const rename = async (server: ServerConnection.Key, session: SessionInfo, title: string) => {
    const conn = home.server.list().find((item) => ServerConnection.key(item) === server)
    const ctx = conn ? home.server.context(conn) : undefined
    return conn && ctx ? renameSession(conn, ctx, session, title) : false
  }

  const exportSession = async (server: ServerConnection.Key, session: SessionInfo) => {
    const conn = home.server.list().find((item) => ServerConnection.key(item) === server)
    const ctx = conn ? home.server.context(conn) : undefined

    if (!ctx) return

    try {
      const data = await fetchSessionExport({ sessionID: session.id, api: ctx.sdk.api })
      const filename = sessionExportFilename(data.info)

      if (!(await saveSessionExport(filename, data, platform))) return
      showToast({
        variant: "success",
        icon: "circle-check",
        title: language.t("toast.session.export.success.title"),
        description: language.t("toast.session.export.success.description", { filename }),
      })
    } catch (cause) {
      showToast({
        variant: "error",
        title: language.t("toast.session.export.failed.title"),
        description: cause instanceof Error ? cause.message : language.t("toast.session.export.failed.description"),
      })
    }
  }

  const remove = async (server: ServerConnection.Key, session: SessionInfo) => {
    const conn = home.server.list().find((item) => ServerConnection.key(item) === server)
    const ctx = conn ? home.server.context(conn) : undefined

    if (!conn || !ctx) return false
    const ids = sessionTreeIDs(ctx.data.session.list(), session.id)

    return ctx.data.session
      .remove(session.id)
      .then(() => {
        notifySessionTabsRemoved({
          server: ServerConnection.key(conn),
          directory: session.location.directory,
          sessionIDs: ids,
        })

        return true
      })
      .catch((cause) => {
        showToast({
          title: language.t("session.delete.failed.title"),
          description: errorMessage(cause, language.t("session.delete.failed.title")),
        })

        return false
      })
      .finally(() => {
        void queryClient.invalidateQueries({ queryKey: ["home-sessions", conn] })
      })
  }

  function DeleteDialog(props: { server: ServerConnection.Key; session: SessionInfo }) {
    const modal = useNativeDialog()
    const name = () => sessionTitle(props.session.title) ?? language.t("command.session.new")
    const source = sharedSource(() => ({
      language: sharedLanguage(language),
      open: modal.open(),
      name: name(),
    }))
    const confirm = async () => {
      await remove(props.server, props.session)
      modal.close()
    }
    return <ReactView component={DeleteHomeSessionDialog} props={{ source, confirm, close: modal.close }} />
  }

  return {
    copy: {
      language,
    },
    data: {
      records,
      groups,
      loading: () => dashboard.filter() ? dashboard.pending() : index.loading(),
      dashboard,
      archived,
      toggleArchived: () => setArchived((value) => !value),
      searchRecords,
    },
    platform: {
      desktop: platform.platform === "desktop",
    },
    location: {
      value: location,
      sync: syncLocations,
    },
    session: {
      showProjectName: () => !home.project.selected(),
      server: () => home.selection.value().server,
      canCreate: () => !!home.project.newSession(),
      history: (query: string, exact: boolean) => {
        if (dashboard.filter()) return
        const ctx = home.server.focusedContext()
        if (!ctx) return
        const id = home.project.selected()?.id
        const directory = home.selection.value().directory
        const scope = id && id !== "global" ? { project: id, worktree: dashboard.worktree() } : { directory }
        const mode = archived() ? "only" : "exclude"
        // Track connection changes too, so reconnecting retries the current query.
        const connected = ctx.sdk.connection.status() === "connected"
        return async (signal: AbortSignal) => {
          if (!connected) throw new Error("Server disconnected")
          if (exact) return [await ctx.sdk.api.session.get({ sessionID: query }, { signal })]
          const page = await ctx.sdk.api.session.list({
            ...scope, search: query, limit: 100, parentID: null, order: "desc", archived: mode,
          }, { signal })
          return page.data
        }
      },
      historyRows: (items: SessionInfo[]) => {
        const ctx = home.server.focusedContext()
        if (!ctx || !items.length || dashboard.filter()) return []
        const current = ctx.data.session.apply(items.map((item) => ctx.data.session.get(item.id) ?? item))
        return buildHomeSessionRecords({
          sessions: () => current.filter((item) =>
            (item.time.archived !== undefined) === archived() && dashboard.matches(item)),
          projectDirectories: () => undefined,
          projects: home.project.list,
          resolveProject: (session) => ctx.projects.forSession(session),
        })
      },
      create: home.project.openNewSession,
      open: (session: SessionInfo, options?: OpenSessionOptions) => {
        const project = homeProjectForSession(session, home.project.list())
        const conn = home.server.focused()

        if (!conn) return
        const connKey = ServerConnection.key(conn)
        const directory = project?.worktree ?? session.location.directory
        const ctx = home.server.focusedContext()

        if (!ctx) return

        if (!options?.background) void ctx.data.session.message.sync(session.id).catch(() => undefined)
        // Commit cache/project changes with navigation instead of rebuilding
        // the outgoing Home list before leaving it.
        void startTransition(() => {
          const tab = tabs.addSessionTab({ server: connKey, sessionId: session.id })

          if (!options?.background) tabs.select(tab)
          ctx.data.session.remember(session)
          ctx.projects.open(directory)

          if (!options?.background) ctx.projects.touch(directory)
        })
      },
      archive: async (session: SessionInfo) => {
        const conn = home.server.focused()
        const ctx = home.server.focusedContext()

        if (!conn || !ctx) return
        const restore = session.time.archived !== undefined
        const failure = (cause: unknown) => {
          showToast({
            title: language.t("common.requestFailed"),
            description: errorMessage(cause, language.t("common.requestFailed")),
          })
        }
        const update = async (sessionID: string) => {
          await ctx.data.session.archive(sessionID, !restore)
          await queryClient.invalidateQueries({ queryKey: ["home-sessions", conn] })
        }
        if (restore) return update(session.id).catch(failure)
        await archiveHomeSession({
          server: ServerConnection.key(conn),
          session,
          archive: update,
          remove() {},
          onError: failure,
        })
      },
      openWindow: (session: SessionInfo) => {
        const server = home.selection.value().server
        if (!server) return
        const route = sessionHref(server, session.id)
        const url = platform.platform === "desktop" ? new URL("index.html#" + route, window.location.href).href : route
        window.open(url, "_blank", "noopener,noreferrer")
      },
      group: async (session: SessionInfo, value: string) => {
        const ctx = home.server.focusedContext()
        if (!ctx) return false
        try {
          await ctx.sdk.api.session.update({ sessionID: session.id, threadGroup: value.trim() })
          const updated = await ctx.sdk.api.session.get({ sessionID: session.id })
          ctx.data.session.remember(updated)
          return true
        } catch (cause) {
          showToast({ variant: "error", title: "Could not change thread group", description: String(cause) })
          return false
        }
      },
      rename,
      export: exportSession,
      pinned: (session: SessionInfo) => {
        const server = home.selection.value().server
        return !!server && layout.navigation.pinned.has(server, session.id)
      },
      togglePin: (session: SessionInfo) => {
        const server = home.selection.value().server
        if (server) layout.navigation.pinned.toggle({ server, session: session.id })
      },
      showDelete: (server: ServerConnection.Key, session: SessionInfo) =>
        dialog.show(() => <DeleteDialog server={server} session={session} />),
    },
    tab: {
      isOpen: (record: HomeSessionRecord) => {
        const server = home.selection.value().server

        return !!server && sessionHasOpenTab(tabs.store, server, record.session)
      },
    },
  }
}

export function homeSessionSearchKey(record: HomeSessionRecord) {
  return `${pathKey(record.session.location.directory)}:${record.session.id}`
}

function groupSessions(records: HomeSessionRecord[], language: ReturnType<typeof useLanguage>): HomeSessionGroup[] {
  const { named, rest } = partitionThreads(records)
  const groups = groupByDay(rest, (record) => record.session.time.updated ?? record.session.time.created, new Date())
  const titles = {
    today: language.t("home.sessions.group.today"),
    yesterday: language.t("home.sessions.group.yesterday"),
    week: language.t("home.sessions.group.week"),
    // A lone "Older" group reads as the whole recent list.
    older: language.t(groups.length === 1 ? "sidebar.project.recentSessions" : "home.sessions.group.older"),
  }
  return [...named, ...groups.map((group) => ({ id: group.id, title: titles[group.id], sessions: group.items }))]
}

export type HomeSessionsController = ReturnType<typeof createHomeSessionsController>

export function HomeSessionStatusController(props: {
  server: ServerConnection.Key
  record: HomeSessionRecord
  isOpenTab: (record: HomeSessionRecord) => boolean
  render: (state: { unread: Accessor<boolean>; loading: Accessor<boolean>; open: Accessor<boolean> }) => JSX.Element
}) {
  const avatar = useSessionTabAvatarState(
    () => props.server,
    () => props.record.session.id,
    () => true,
  )

  return props.render({
    unread: avatar.unread,
    loading: avatar.loading,
    open: () => props.isOpenTab(props.record),
  })
}
