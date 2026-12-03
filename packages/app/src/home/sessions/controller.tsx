import type { SessionInfo } from "@opencode/client/promise"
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
  onCleanup,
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
import { useLayout, type LocalProject } from "@/shell/state/layout"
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
  id: "today" | "yesterday" | "week" | "older"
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
  const projectDirectories = createMemo(() => {
    const selected = home.selection.value().directory
    if (!selected) return
    const project = home.project.selected()
    return project ? directories(project) : [selected]
  })
  const [archived, setArchived] = createSignal(false)
  const index = createHomeSessionIndex(home.server.focused, home.server.focusedContext, archived)

  // A globally old but selected project may not occur in the bounded bootstrap page. Read only its
  // directories so opening a quiet project still shows its newest sessions without scanning history.
  const [scopedSessions, setScopedSessions] = createSignal<SessionInfo[]>([])
  let scopedKey: string | undefined

  createEffect(() => {
    const selected = projectDirectories()
    const conn = home.server.focused()
    const ctx = home.server.focusedContext()
    if (!selected || !conn || !ctx) {
      scopedKey = undefined
      setScopedSessions([])
      return
    }
    const key = `${ServerConnection.key(conn)}\0${archived()}\0${selected.map(pathKey).join("\0")}`
    if (key === scopedKey) return
    scopedKey = key
    const controller = new AbortController()
    setScopedSessions([])
    void Promise.allSettled(
      selected.map((directory) =>
        ctx.sdk.api.session.list(
          {
            directory,
            limit: HOME_SESSION_INDEX_LIMIT,
            order: "desc",
            parentID: null,
            archived: archived() ? "only" : "exclude",
          },
          { signal: controller.signal },
        ),
      ),
    ).then((results) => {
      if (controller.signal.aborted) return
      setScopedSessions(results.flatMap((result) => (result.status === "fulfilled" ? result.value.data : [])))
    })
    onCleanup(() => controller.abort())
  })

  const indexedSessions = createMemo(() => {
    const ctx = home.server.focusedContext()
    if (!ctx) return []
    return retainHomeSessions(
      ctx.data.session.apply(
        mergeHomeSessionIndex([...index.sessions(), ...scopedSessions()], ctx.data.session.list(), archived()),
      ),
      HOME_SESSION_LIMIT,
      Date.now(),
    )
  })
  const allRecords = createMemo(() =>
    buildHomeSessionRecords({
      sessions: indexedSessions,
      projectDirectories,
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
        void queryClient.invalidateQueries({ queryKey: ["home-sessions", conn], exact: true })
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
      lookup: async (sessionID: string) => {
        if (dashboard.filter()) return searchRecords().find(record => record.session.id === sessionID)
        const ctx = home.server.focusedContext()

        if (!ctx) return
        const result = await ctx.sdk.api.session.get({ sessionID })

        if ((result.time.archived !== undefined) !== archived()) return

        return buildHomeSessionRecords({
          sessions: () => [result],
          projectDirectories,
          projects: home.project.list,
          resolveProject: ctx.projects.forSession,
        })[0]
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

function directories(project: LocalProject) {
  return [project.worktree, ...(project.sandboxes ?? [])]
}

export function homeSessionSearchKey(record: HomeSessionRecord) {
  return `${pathKey(record.session.location.directory)}:${record.session.id}`
}

function groupSessions(records: HomeSessionRecord[], language: ReturnType<typeof useLanguage>): HomeSessionGroup[] {
  const groups = groupByDay(records, (record) => record.session.time.updated ?? record.session.time.created, new Date())
  const titles = {
    today: language.t("home.sessions.group.today"),
    yesterday: language.t("home.sessions.group.yesterday"),
    week: language.t("home.sessions.group.week"),
    // A lone "Older" group reads as the whole recent list.
    older: language.t(groups.length === 1 ? "sidebar.project.recentSessions" : "home.sessions.group.older"),
  }
  return groups.map((group) => ({ id: group.id, title: titles[group.id], sessions: group.items }))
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
