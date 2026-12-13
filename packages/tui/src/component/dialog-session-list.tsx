import { createMemo, createResource, createSignal, onMount, Show, type JSX } from "solid-js"
import path from "path"
import type { SessionInfo } from "@opencode/client"
import { sessionMatches, sessionWords } from "@opencode/util/session-search"
import { Project } from "@opencode/schema/project"
import { TextAttributes, type RGBA } from "@opentui/core"
import { useDialog } from "../ui/dialog"
import { DialogSelect } from "../ui/dialog-select"
import { useRoute } from "../context/route"
import { useData } from "../context/data"
import { Keymap } from "../context/keymap"
import { Locale } from "../util/locale"
import { useTheme } from "../context/theme"
import { useClient } from "../context/client"
import { useLocal } from "../context/local"
import { createDebouncedSignal } from "../util/signal"
import { useToast } from "../ui/toast"
import { DialogSessionRename } from "./dialog-session-rename"
import { Spinner } from "./spinner"
import { errorMessage } from "../util/error"
import { useSessionTabs } from "../context/session-tabs"
import { useStorage } from "../context/storage"
import { useConfig } from "../config"
import { withTimestampedFallback } from "@opencode/util/session-title-fallback"
import { projectName } from "../util/project"
import { useLocation } from "../context/location"

type Scope = "directory" | "project" | "all"

function isBusyError(error: unknown) {
  return error instanceof Error && error.name === "SessionBusyError"
}

export function DialogSessionList() {
  const dialog = useDialog()
  const route = useRoute()
  const data = useData()
  const theme = useTheme().surface("dialog")
  const client = useClient()
  const local = useLocal()
  const sessionTabs = useSessionTabs()
  const config = useConfig().data
  const toast = useToast()
  const activeLocation = useLocation()
  const [filter, setFilter] = createSignal("")
  const shortcuts = Keymap.useShortcuts()
  const [search, setSearch] = createDebouncedSignal("", 150)
  const [archived, setArchived] = createSignal(false)
  const [toDelete, setToDelete] = createSignal<string>()
  const [forceArchive, setForceArchive] = createSignal<string>()
  const [prefs, updatePrefs] = useStorage().store<{ allProjects: boolean; scope: Scope }>("session-list", {
    initial: {
      allProjects: config.tabs?.scope !== "cwd",
      scope: config.session?.list_scope ?? (config.tabs?.scope !== "cwd" ? "all" : "directory"),
    },
  })
  const scope = (): Scope => prefs.scope ?? (prefs.allProjects ? "all" : "directory")
  const nextScope = (): Scope => (scope() === "directory" ? "project" : scope() === "project" ? "all" : "directory")
  const pickerLocation = () =>
    (route.data.type === "session" ? data.session.get(route.data.sessionID)?.location : undefined) ??
    activeLocation.ref ??
    data.location.default()

  const [searchResults, { mutate: setSearchResults, refetch }] = createResource(
    () => ({
      query: search().trim(),
      scope: scope(),
      archived: archived(),
      location: pickerLocation(),
    }),
    async ({ query, scope, location, archived }) => {
      try {
        if (!data.location.info(location)) await data.location.sync(location)
        const current = data.location.info(location)
        if (!current) throw new Error("Location unavailable")
        const response = await client.api.session.list({
          ...(scope === "all"
            ? {}
            : current.project.id === Project.ID.global
              ? { directory: current.directory }
              : {
                  project: current.project.id,
                  ...(scope === "project"
                    ? {}
                    : { subpath: path.relative(current.project.directory, current.directory).replaceAll("\\", "/") }),
                }),
          ...(query ? { search: query } : {}),
          archived: archived ? "only" : "exclude",
          limit: 50,
          order: "desc",
          parentID: null,
        })
        return { query, scope, archived, sessions: response.data, error: undefined }
      } catch (error) {
        // A transient transport failure must degrade search, not crash the TUI
        // through the root ErrorBoundary when the errored resource is read.
        return { query, scope, archived, sessions: [] as SessionInfo[], error }
      }
    },
  )

  const currentSessionID = createMemo(() => (route.data.type === "session" ? route.data.sessionID : undefined))
  const localSessions = createMemo(() => {
    const query = filter().trim().toLowerCase()
    const current = data.location.info(pickerLocation())
    const sessions = data.session
      .list()
      .filter((session) => (session.time.archived !== undefined) === archived())
      .filter(
        (session) =>
          scope() === "all" ||
          (session.projectID === current?.project.id &&
            ((scope() === "project" && current?.project.id !== Project.ID.global) ||
              session.location.directory === current?.directory)),
      )
    if (!query) return sessions
    const words = sessionWords(query)
    return sessions.filter(
      (session) =>
        !session.parentID &&
        sessionMatches(
          words,
          session,
          withTimestampedFallback(session),
          projectName(data.project.get(session.projectID)),
        ),
    )
  })
  const sessions = createMemo(() => {
    const query = filter().trim()
    const local = localSessions()
    if (searchResults.latest?.archived !== archived()) return local
    if (query !== search().trim() || searchResults.loading) return local
    const result = searchResults()
    if (result?.query !== query || result.scope !== scope() || result.error) return local
    if (!query) return result.sessions
    // A remote title can predate a live rename or a newly opened session.
    const known = new Set(data.session.list().map((item) => item.id))
    return [...local, ...result.sessions.filter((item) => !known.has(item.id))]
  })
  const searchState = createMemo(() => {
    const query = filter().trim()
    if (query !== search().trim() || searchResults.loading)
      return { message: query ? "Searching sessions…" : "Loading sessions…", error: false }
    const result = searchResults()
    if (result?.query === query && result.error)
      return {
        message: query ? "Could not search sessions. Change the search to try again." : "Could not load sessions.",
        error: true,
      }
    return { message: query ? "No sessions found" : "No sessions available", error: false }
  })

  const quickSwitchHint = createMemo(() => {
    if (sessionTabs.enabled()) return
    const first = shortcuts.get("session.quick_switch.1")
    const last = shortcuts.get("session.quick_switch.9")
    if (!first || !last) return
    return quickSwitchRange(first, last)
  })
  const quickSwitchFooterHints = createMemo(() => {
    const hint = quickSwitchHint()
    return hint && local.session.slots().length > 0 ? [{ title: "switch", label: hint }] : []
  })
  const currentProjectName = createMemo(() => {
    const current = data.location.info(pickerLocation())
    if (!current) return ""
    const project = data.project.get(current.project.id)
    return projectName(project) ?? ""
  })

  const options = createMemo(() => {
    const today = new Date().toDateString()
    const sessionMap = new Map(
      sessions()
        .filter((session) => !session.parentID)
        .map((session) => [session.id, session]),
    )
    const awaiting = Array.from(sessionMap.values()).filter((session) => sessionTabs.status(session.id).attention)
    const awaitingSet = new Set(awaiting.map((session) => session.id))
    const pinned = sessionTabs.enabled()
      ? []
      : local.session.pinned().filter((sessionID) => sessionMap.has(sessionID) && !awaitingSet.has(sessionID))
    const pinnedSet = new Set(pinned)
    const slotByID = new Map(local.session.slots().map((sessionID, index) => [sessionID, index + 1]))

    const option = (session: SessionInfo, category: string) => {
      const directory = session.location.directory
      const project = data.project.get(session.projectID)
      const root = session.subpath ? path.resolve(directory, ...session.subpath.split("/").map(() => "..")) : directory
      const relative = path.relative(project?.canonical ?? root, root)
      const footer =
        relative.startsWith("..") || path.isAbsolute(relative)
          ? Locale.truncate(path.basename(relative), 25)
          : undefined
      const slot = sessionTabs.enabled() ? undefined : slotByID.get(session.id)
      const deleting = toDelete() === session.id
      const attention = sessionTabs.status(session.id).attention
      return {
        title: deleting
          ? `Press ${shortcuts.get("session.delete")} again to confirm`
          : withTimestampedFallback(session),
        value: session.id,
        category,
        footer,
        bg: deleting ? theme.background.action.destructive.focused : undefined,
        fg: deleting ? theme.text.action.destructive.focused : undefined,
        gutter: sessionStatusGutter(
          theme,
          attention,
          !attention &&
            (data.session.status(session.id) === "running" ||
              data.session.family(session.id).some((id) => data.session.status(id) === "running")),
          slot === undefined ? undefined : () => <text fg={theme.text.formfield.selected}>{slot}</text>,
        ),
      }
    }

    const remaining = sessions()
      .filter((session) => !session.parentID && !pinnedSet.has(session.id) && !awaitingSet.has(session.id))
      .map((session) => {
        const date = new Date(session.time.updated).toDateString()
        return option(session, date === today ? "Today" : date)
      })

    return [
      ...awaiting.map((session) => option(session, "Needs input")),
      ...pinned.map((sessionID) => option(sessionMap.get(sessionID)!, "Pinned")),
      ...remaining,
    ]
  })

  onMount(() => dialog.setSize("large"))

  return (
    <DialogSelect
      title={archived() ? "Archived sessions" : "Sessions"}
      titleView={
        <box flexDirection="row">
          <text fg={theme.text.base} attributes={TextAttributes.BOLD}>
            {archived() ? "Archived sessions" : "Sessions"}
          </text>
          <Show when={scope() !== "all" && currentProjectName()}>
            <text fg={theme.text.muted}> for {currentProjectName()}</text>
          </Show>
        </box>
      }
      options={options()}
      skipFilter={true}
      current={currentSessionID()}
      onFilter={(query) => {
        setFilter(query)
        setSearch(query)
      }}
      bindings={[
        {
          bind: "ctrl+r",
          title: archived() ? "Show active sessions" : "Show archived sessions",
          group: "Dialog",
          run: () => setArchived((value) => !value),
        },
        {
          bind: "ctrl+a",
          title: `Show ${nextScope() === "all" ? "all" : `current ${nextScope()}`} sessions`,
          group: "Dialog",
          run: () => {
            void updatePrefs((draft) => {
              draft.scope = nextScope()
            }).catch(() => {})
          },
        },
      ]}
      emptyView={
        <box paddingLeft={4} paddingRight={4}>
          <text fg={searchState().error ? theme.text.feedback.error.base : theme.text.muted}>
            {searchState().message}
          </text>
        </box>
      }
      noMatchView={
        <box paddingLeft={4} paddingRight={4}>
          <text fg={searchState().error ? theme.text.feedback.error.base : theme.text.muted}>
            {searchState().message}
          </text>
        </box>
      }
      onMove={() => setToDelete(undefined)}
      onSelect={(option) => {
        route.navigate({ type: "session", sessionID: option.value })
        dialog.clear()
      }}
      actions={[
        {
          command: "session.archive",
          bind: "ctrl+e",
          title: archived() ? "restore" : "archive",
          onTrigger: (option: { value: string }) => {
            const restoring = archived()
            const archive = (force: boolean) =>
              data.session.archive(option.value, !restoring, force).then(
                async () => {
                  await refetch()
                  if (!restoring) sessionTabs.close(option.value)
                },
                (error: unknown) => {
                  if (!restoring && !force && isBusyError(error)) {
                    toast.show({
                      message: `${errorMessage(error)} Press ctrl+e again to archive anyway.`,
                      variant: "error",
                      duration: 10000,
                    })
                    setForceArchive(option.value)
                    return
                  }
                  toast.show({ message: errorMessage(error), variant: "error", duration: 5000 })
                },
              )
            if (!restoring && forceArchive() === option.value) {
              setForceArchive(undefined)
              void archive(true)
              return
            }
            void archive(false)
          },
        },
        {
          command: "session.pin.toggle",
          title: "pin/unpin",
          hidden: sessionTabs.enabled(),
          onTrigger: (option) => local.session.togglePin(option.value),
        },
        {
          command: "session.delete",
          title: "delete",
          onTrigger: (option: { value: string }) => {
            if (toDelete() !== option.value) {
              setToDelete(option.value)
              return
            }
            void client.api.session
              .remove({ sessionID: option.value })
              .then(() => {
                setSearchResults((result) =>
                  result
                    ? { ...result, sessions: result.sessions.filter((session) => session.id !== option.value) }
                    : result,
                )
              })
              .catch((error) => {
                setToDelete(undefined)
                toast.show({
                  message: `Failed to delete session: ${errorMessage(error)}`,
                  variant: "error",
                  duration: 5000,
                })
              })
          },
        },
        {
          command: "session.rename",
          title: "rename",
          onTrigger: (option: { value: string; title: string }) =>
            DialogSessionRename.show(dialog, option.value, option.title),
        },
      ]}
      footerHints={[
        ...quickSwitchFooterHints(),
        { title: archived() ? "active sessions" : "archived sessions", label: "ctrl+r", side: "right" },
        { title: nextScope() === "all" ? "all projects" : `current ${nextScope()}`, label: "ctrl+a", side: "right" },
      ]}
    />
  )
}

function quickSwitchRange(first: string, last: string) {
  const prefix = first.slice(0, -1)
  if (first.endsWith("1") && last === `${prefix}9`) return `${prefix}1-9`
  return `${first} through ${last}`
}

export function sessionStatusGutter(
  theme: ReturnType<ReturnType<typeof useTheme>["surface"]>,
  attention: "permission" | "question" | false,
  running: boolean,
  fallback?: () => JSX.Element,
) {
  if (attention) {
    return (color: RGBA) => (
      <text
        fg={color === theme.text.action.primary.focused ? color : theme.text.feedback.warning.base}
        attributes={TextAttributes.BOLD}
      >
        {attention === "permission" ? "!" : "?"}
      </text>
    )
  }
  if (running) return (color: RGBA) => <Spinner color={color} />
  return fallback
}
