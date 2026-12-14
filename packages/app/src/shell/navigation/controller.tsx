import type { SessionInfo } from "@opencode/client/promise"
import { locationKey } from "@opencode/client/solid"
import { createMediaQuery } from "@solid-primitives/media"
import { useQuery } from "@tanstack/solid-query"
import { createEffect, createMemo, startTransition, untrack } from "solid-js"
import { createSimpleContext } from "@opencode/ui/context"
import { sharedState } from "@/runtime/react/state"
import { observeShared } from "@/runtime/react/source"
import { useNavigate } from "@solidjs/router"
import { addProjects } from "@/home/projects/add"
import { useProjectActions } from "@/home/projects/actions"
import { createHomeSessionIndex, useSessionRename } from "@/home/sessions/controller"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { ServerConnection, useServers } from "@/runtime/server/registry"
import { useGlobal, useServerCtx } from "@/runtime/server/runtime"
import { isSessionForm } from "@/session/requests/session-request-tree"
import { useSettings } from "@/settings/model"
import { useSettingsSurface } from "@/settings/surface"
import { useSettingsCommand } from "@/settings/command"
import { useCommand } from "@/shell/commands/command"
import { homeProjectDirectories } from "@/shell/layout/helpers"
import { useLayout, type LocalProject } from "@/shell/state/layout"
import { useTabs } from "@/shell/tabs/tabs"
import { useDirectoryPicker } from "@/workspaces/selection/picker"
import {
  agentSessionTrees,
  buildNavigationTree,
  navigationProjectKey,
  navigationSessionOrder,
  nextSessionAwaitingUser,
  sessionStatus,
  type SessionStatus,
  stepNavigation,
} from "./model"

// A pending grandchild may be newer than its parent's last entry in the sidebar.
// Fetch missing links once per batch. A broken chain keeps that directory out of the batch.
async function archiveGuard(
  known: SessionInfo[],
  active: string[],
  lookup: (sessionID: string) => Promise<SessionInfo>,
) {
  const sessions = new Map(known.map((session) => [session.id, session]))
  const protectedIDs = new Set<string>()
  const unavailable = new Set<string>()
  let remaining = 32
  for (const id of active) {
    const seen = new Set<string>()
    const directory = sessions.get(id)?.location.directory
    let cursor: string | undefined = id
    while (cursor) {
      protectedIDs.add(cursor)
      if (seen.has(cursor)) {
        if (directory) unavailable.add(directory)
        break
      }
      seen.add(cursor)
      if (!sessions.has(cursor)) {
        const session: SessionInfo | undefined = remaining-- > 0 ? await lookup(cursor).catch(() => undefined) : undefined
        if (!session || session.id !== cursor) {
          if (directory) unavailable.add(directory)
          break
        }
        sessions.set(cursor, session)
      }
      cursor = sessions.get(cursor)?.parentID
    }
  }
  return { protectedIDs, unavailable }
}

/**
 * The rail and sidemenu's shared state. It lives in the shell, so the tree, the pins and the
 * previous/next commands work while the sidemenu is collapsed to the rail.
 */
export function createNavigationController() {
  const layout = useLayout()
  const servers = useServers()
  const global = useGlobal()
  const tabs = useTabs()
  const command = useCommand()
  const language = useLanguage()
  const navigate = useNavigate()
  const settings = useSettingsSurface()
  // Route content can still be loading when the shell receives the first shortcut.
  useSettingsCommand()
  const preferences = useSettings()
  const platform = usePlatform()
  const pickDirectory = useDirectoryPicker()
  const actions = useProjectActions()
  const mobile = createMediaQuery("(max-width: 767px)")
  const store = sharedState({
    query: "",
    delegates: false,
    delegateQuery: "",
    showAll: {} as Record<string, boolean>,
    since: {} as Record<string, number>,
    hidden: {} as Record<string, true>,
  })

  const state = observeShared(store)

  const conn = createMemo<ServerConnection.Any | undefined>(
    () =>
      servers.visible.find((item) => ServerConnection.key(item) === layout.home.selection().server) ??
      servers.visible[0],
  )
  const serverKey = () => {
    const current = conn()
    return current ? ServerConnection.key(current) : undefined
  }
  const ctx = useServerCtx(conn)
  const index = createHomeSessionIndex(conn, ctx)
  const renameSession = useSessionRename()
  const pinned = createMemo(() =>
    layout.navigation.pinned
      .list()
      .filter((item) => item.server === serverKey())
      .map((item) => item.session),
  )
  const unread = (sessionID: string) => (ctx()?.notification.session.unseenCount(sessionID) ?? 0) > 0
  // One status per root session. Requests raised by a subagent belong to the root the sidemenu shows.
  const statuses = createMemo(() => {
    const context = ctx()
    if (!context) return new Map<string, SessionStatus>()
    const data = context.data
    const roots = (ids: string[]) => new Set(ids.map((id) => data.session.root(id)))
    const approval = roots(
      data.session.permission
        .sessions()
        .filter((id) =>
          data.session.permission
            .list(id)
            ?.some((request) => !preferences.permissions.autoApprove() || request.metadata?.protected !== undefined),
        ),
    )
    const input = roots(
      data.session.form.sessions().filter((id) => data.session.form.list(id)?.some(isSessionForm) ?? false),
    )
    const working = roots(data.session.active())
    return new Map(
      index.sessions().flatMap((session) => {
        const status = sessionStatus({
          approval: approval.has(session.id),
          input: input.has(session.id),
          working: working.has(session.id),
          // Like the session tab, parked synthetic context is not work waiting to run.
          queued: data.session.pending.list(session.id).some((item) => item.type !== "synthetic"),
          failed: context.notification.session.all(session.id).at(-1)?.type === "error",
          done: unread(session.id),
        })
        return status ? [[session.id, status] as const] : []
      }),
    )
  })
  const status = (sessionID: string) => statuses().get(sessionID)
  const familyQuery = useQuery(() => {
    const context = ctx()
    return {
      queryKey: ["agents-sessions", serverKey()],
      enabled: state().delegates && context?.sdk.connection.status() === "connected",
      queryFn: async ({ signal }: { signal: AbortSignal }) => {
        if (!context) return []
        const page = await context.sdk.api.session.list({ limit: 500, order: "desc", archived: "exclude" }, { signal })
        return page.data
      },
      staleTime: 30_000,
      retry: false,
    }
  })
  const attention = useQuery(() => {
    const context = ctx()
    return {
      queryKey: ["agents-attention", serverKey()],
      enabled: state().delegates && context?.sdk.connection.status() === "connected",
      queryFn: ({ signal }: { signal: AbortSignal }) => context!.sdk.api.server.attention({ signal }),
      retry: false,
    }
  })
  const delegates = createMemo(() => {
    const context = ctx()
    if (!state().delegates || !context) return
    const sessions = context.data.session
    const pending = attention.data?.data ?? []
    const waitingIDs = new Set(pending.map((item) => item.session.id))
    const known = [...(familyQuery.data ?? []), ...pending.map((item) => item.session), ...sessions.list()]
    const families = agentSessionTrees(
      sessions.apply([...new Map(known.map((item) => [item.id, item])).values()]).filter((s) => !s.time.archived),
    )
    const words = state().delegateQuery.trim().toLowerCase().split(/\s+/)
    const rows = families.flatMap(({ root, rows }) => {
      const matches = rows.filter(({ session }) => {
        if (!session.parentID) return false
        const text = [root.title, session.title, session.agent, session.location.directory].join(" ").toLowerCase()
        return words.every((word) => text.includes(word))
      })
      if (!matches.length) return []
      return root.parentID ? matches : [{ session: root, depth: 0 }, ...matches]
    })
    return {
      loading: familyQuery.isPending,
      failed: familyQuery.isError,
      rows: rows.map((row) => {
        const id = row.session.id
        const waiting =
          waitingIDs.has(id) || sessions.permission.list(id)?.length || sessions.form.list(id)?.some(isSessionForm)
        return { ...row, status: waiting ? "Needs input" : sessions.status(id) === "running" ? "Running" : undefined }
      }),
    }
  })
  // When this client first saw each session running, for the live elapsed time. The server does not
  // publish when an execution started, so one already running when the app loads counts from then.
  createEffect(() => {
    const active = ctx()?.data.session.active() ?? []
    const now = Date.now()
    const since = untrack(() => state().since)
    store.update({ since: Object.fromEntries(active.map((id) => [id, since[id] ?? now])) })
  })
  const tree = createMemo(() =>
    buildNavigationTree({
      grouping: layout.navigation.grouping(),
      projects: ctx()?.projects.list() ?? [],
      sessions: index.sessions(),
      pinned: pinned(),
      query: state().query,
      expanded: layout.navigation.expanded,
      showAll: (key) => !!state().showAll[key],
      hidden: new Set(Object.keys(state().hidden)),
      status,
    }),
  )

  // Share one cached read per visible Location, rather than querying once per session row.
  createEffect(() => {
    if (!(mobile() ? layout.mobileSidebar.opened() : layout.navigation.opened())) return
    const context = ctx()
    if (!context) return
    const current = tree()
    const open = (id: string) => current.filtered || layout.navigation.sectionOpen(id)
    const visible = [
      ...(open("pinned") ? current.pinned : []),
      ...(current.grouping === "attention"
        ? current.activity.filter((group) => open(group.id)).flatMap((group) => group.items)
        : [
            ...(open("projects")
              ? current.projects.filter((project) => project.expanded).flatMap((project) => project.sessions)
              : []),
            ...(open("recents") ? current.recents : []),
          ]),
    ]
    new Map(visible.map((item) => [locationKey(item.session.location), item.session.location])).forEach((location) => {
      if (context.data.location.vcs.info(location)) return
      void context.data.location.vcs.sync(location).catch(() => undefined)
    })
  })

  // The root session the current route shows, when it belongs to the sidemenu's server.
  const currentSession = createMemo(() => {
    const route = layout.route()
    if (route.type !== "session" || route.server !== serverKey()) return
    return ctx()?.data.session.root(route.sessionId) ?? route.sessionId
  })
  const currentProject = createMemo(() => {
    const id = currentSession()
    if (!id) return
    return tree().projects.find(
      (project) =>
        project.sessions.some((item) => item.session.id === id) ||
        (ctx()?.data.session.get(id)?.location.directory ?? "") === project.project.worktree,
    )?.key
  })

  // Running root sessions on every reachable server: the rail's background work badge.
  const background = createMemo(() =>
    servers.visible.flatMap((item) => {
      const key = ServerConnection.key(item)
      if (global.servers.health[key]?.unauthorized) return []
      const data = global.ensureServerCtx(item).data
      return [...new Set(data.session.active().map((id) => data.session.root(id)))].flatMap((id) => {
        const session = data.session.get(id)
        return session ? [{ server: item, session }] : []
      })
    }),
  )

  const closeDrawer = () => {
    if (mobile()) layout.mobileSidebar.hide()
  }
  const showAgents = () => {
    closeDrawer()
    navigate("/agents")
  }

  function openSession(session: SessionInfo, options?: { background?: boolean; server?: ServerConnection.Any }) {
    const target = options?.server ?? conn()
    if (!target) return
    const context = global.ensureServerCtx(target)
    const directory = context.projects.forSession(session)?.worktree ?? session.location.directory
    if (!options?.background) void context.data.session.message.sync(session.id).catch(() => undefined)
    void startTransition(() => {
      const tab = tabs.addSessionTab({ server: ServerConnection.key(target), sessionId: session.id })
      if (!options?.background) tabs.select(tab)
      context.data.session.remember(session)
      context.projects.open(directory)
      if (!options?.background) context.projects.touch(directory)
    })
    if (!options?.background) closeDrawer()
  }

  function toggle() {
    if (mobile()) {
      layout.mobileSidebar.toggle()
      return
    }
    layout.navigation.setOpened(!layout.navigation.opened())
  }

  function stepSession(delta: 1 | -1) {
    const next = stepNavigation(navigationSessionOrder(tree()), currentSession(), delta)
    const session = next ? index.sessions().find((item) => item.id === next) : undefined
    if (session) openSession(session)
  }

  function nextAwaitingUser() {
    const next = nextSessionAwaitingUser(tree(), status, currentSession())
    const session = next ? index.sessions().find((item) => item.id === next) : undefined
    if (session) openSession(session)
  }

  function stepProject(delta: 1 | -1) {
    const projects = tree().projects
    const key = stepNavigation(
      projects.map((project) => project.key),
      currentProject(),
      delta,
    )
    const project = projects.find((item) => item.key === key)
    if (!project) return
    const latest = project.sessions[0]?.session
    if (latest) {
      openSession(latest)
      return
    }
    const server = serverKey()
    if (!server) return
    layout.home.setSelection({ server, directory: project.project.worktree })
    navigate("/")
  }

  command.register("navigation", () => [
    {
      id: "sidebar.toggle",
      title: language.t("command.sidebar.toggle"),
      category: language.t("command.category.view"),
      keybind: "mod+b",
      onSelect: toggle,
    },
    {
      id: "session.previous",
      title: language.t("command.session.previous"),
      category: language.t("command.category.session"),
      keybind: "alt+arrowup",
      onSelect: () => stepSession(-1),
    },
    {
      id: "session.next",
      title: language.t("command.session.next"),
      category: language.t("command.category.session"),
      keybind: "alt+arrowdown",
      onSelect: () => stepSession(1),
    },
    {
      id: "session.awaiting.next",
      title: language.t("command.session.awaiting.next"),
      category: language.t("command.category.session"),
      keybind: "alt+shift+arrowdown",
      onSelect: nextAwaitingUser,
    },
    {
      id: "project.previous",
      title: language.t("command.project.previous"),
      category: language.t("command.category.project"),
      keybind: "mod+alt+arrowup",
      onSelect: () => stepProject(-1),
    },
    {
      id: "project.next",
      title: language.t("command.project.next"),
      category: language.t("command.category.project"),
      keybind: "mod+alt+arrowdown",
      onSelect: () => stepProject(1),
    },
  ])

  const navigation = {
    language,
    mobile,
    server: conn,
    serverKey,
    context: ctx,
    tree,
    delegates,
    toggleDelegates: () => store.update({ delegates: !state().delegates, delegateQuery: "" }),
    loading: index.loading,
    current: { session: currentSession, project: currentProject },
    background,
    panel: {
      opened: () => (mobile() ? layout.mobileSidebar.opened() : layout.navigation.opened()),
      width: layout.navigation.width,
      resize: layout.navigation.resize,
      toggle,
      close: () => (mobile() ? layout.mobileSidebar.hide() : layout.navigation.setOpened(false)),
    },
    filter: {
      value: () => (state().delegates ? state().delegateQuery : state().query),
      set: (value: string) => store.update(state().delegates ? { delegateQuery: value } : { query: value }),
      clear: () => store.update(state().delegates ? { delegateQuery: "" } : { query: "" }),
    },
    section: {
      open: layout.navigation.sectionOpen,
      toggle: layout.navigation.toggleSection,
    },
    grouping: {
      set: (value: "attention" | "projects") => {
        store.update({ delegates: false, delegateQuery: "" })
        layout.navigation.setGrouping(value)
      },
    },
    project: {
      expanded: (key: string) => tree().projects.find((project) => project.key === key)?.expanded ?? true,
      toggle: (key: string) => layout.navigation.setExpanded(key, !layout.navigation.expanded(key)),
      showAll: (key: string, value: boolean) => store.update({ showAll: { ...state().showAll, [key]: value } }),
      showingAll: (key: string) => !!state().showAll[key],
      newSession: (project: LocalProject) => {
        const current = conn()
        if (!current) return
        actions.newSession(current, project.worktree)
        closeDrawer()
      },
      add: () => {
        const current = conn()
        if (!current) return
        pickDirectory({
          server: current,
          title: language.t("command.project.open"),
          multiple: true,
          onSelect: (result) => addProjects(global.ensureServerCtx(current), homeProjectDirectories(result)),
        })
      },
      unseen: (project: LocalProject) => {
        const current = conn()
        return current ? actions.unseenCount(current, project) : 0
      },
      actions,
    },
    session: {
      open: openSession,
      rename: async (session: SessionInfo, title: string) => {
        const server = conn()
        const context = ctx()
        return server && context ? renameSession(server, context, session, title) : false
      },
      status,
      /** When this client first saw the session's current execution running. */
      since: (sessionID: string) => state().since[sessionID] as number | undefined,
      unread,
      markRead: (sessionID: string) => ctx()?.notification.session.markViewed(sessionID),
      pinned: (sessionID: string) => {
        const server = serverKey()
        return !!server && layout.navigation.pinned.has(server, sessionID)
      },
      togglePin: (sessionID: string) => {
        const server = serverKey()
        if (server) layout.navigation.pinned.toggle({ server, session: sessionID })
      },
      archive: async (sessionID: string) => {
        const context = ctx()
        if (!context) return
        await context.data.session.archive(sessionID, true)
      },
      async archiveSelected(items: { id: string; title: string }[], server: ReturnType<typeof serverKey>) {
        const context = ctx()
        const issues: { id: string; issue: string }[] = []
        if (!context || !server || serverKey() !== server)
          return items.map(({ id, title }) => ({ id, issue: title + " — server changed" }))
        // A child without an open tab may have no entry in the local family index.
        const snapshot = await context.sdk.api.server.attention().catch(() => undefined)
        const data = context.data.session
        const known = [...(familyQuery.data ?? []), ...data.list(), ...(snapshot?.data.map((row) => row.session) ?? [])]
        const { protectedIDs, unavailable } = await archiveGuard(
          known,
          [...(snapshot?.data.map((row) => row.session.id) ?? []), ...data.active()],
          (sessionID) => context.sdk.api.session.get({ sessionID }),
        )
        for (const { id, title } of items) {
          if (serverKey() !== server) {
            issues.push({ id, issue: title + " — server changed" })
            continue
          }
          const session = index.sessions().find((s) => s.id === id)
          if (
            !snapshot ||
            !session ||
            unavailable.has(session.location.directory) ||
            snapshot.unavailable.some((ref) => ref.directory === session.location.directory)
          ) {
            issues.push({ id, issue: title + " — could not verify pending requests" })
            continue
          }
          const current = status(id)
          const waiting =
            protectedIDs.has(id) ||
            [id, ...data.family(id)].some(
              (sid) =>
                data.permission.list(sid)?.length ||
                data.form.list(sid)?.some(isSessionForm) ||
                data.pending.list(sid).some((item) => item.type !== "synthetic"),
            )
          if (
            waiting ||
            current === "working" ||
            current === "queued" ||
            current === "approval" ||
            current === "input"
          ) {
            issues.push({ id, issue: title + " — busy or awaiting input" })
            continue
          }
          const archived = await data.archive(id, true).then(
            () => true,
            () => false,
          )
          if (!archived) issues.push({ id, issue: title + " — archive failed" })
          else if (layout.navigation.pinned.has(server, id)) layout.navigation.pinned.toggle({ server, session: id })
        }
        return issues
      },
      restore: async (sessionID: string) => {
        const context = ctx()
        if (!context) return
        await context.data.session.archive(sessionID, false)
      },
      remove: async (sessionID: string) => {
        const context = ctx()
        if (!context) return
        await context.sdk.api.session.remove({ sessionID })
      },
      /** Hides the session from this client's lists without touching the server. */
      hide: (sessionID: string) => store.update({ hidden: { ...state().hidden, [sessionID]: true } }),
      unhide: (sessionID: string) => {
        const next = { ...state().hidden }
        delete next[sessionID]
        store.update({ hidden: next })
      },
      hidden: (sessionID: string) => !!state().hidden[sessionID],
    },
    route: {
      agents: () => layout.route().type === "agents",
      home: () => layout.route().type === "home",
      settings: () => layout.route().type === "settings",
      servers: () => layout.route().type === "settings" && settings.view().tab === "servers",
    },
    go: {
      agents: showAgents,
      home: () => {
        closeDrawer()
        if (layout.route().type === "home") return
        command.trigger("home.toggle")
      },
      newSession: () => {
        closeDrawer()
        command.trigger("tab.new")
      },
      search: () => command.show(),
      settings: () => {
        closeDrawer()
        settings.open()
      },
      servers: () => {
        closeDrawer()
        settings.open("servers")
      },
      help: () => platform.openExternal("https://github.com/reddb-io/redcode/issues/new"),
    },
    key: navigationProjectKey,
  }
  command.register(() => [
    {
      id: "agents.open",
      title: language.t("agents.title"),
      category: language.t("command.category.view"),
      keybind: "mod+shift+a",
      onSelect: showAgents,
    },
  ])
  return navigation
}

export type NavigationController = ReturnType<typeof createNavigationController>

export const { use: useNavigation, provider: NavigationProvider } = createSimpleContext({
  name: "Navigation",
  init: createNavigationController,
})
