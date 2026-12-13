import { useCommand } from "@/shell/commands/command"
import { useLayout } from "@/shell/state/layout"
import { useLanguage } from "@/runtime/i18n/language"
import { serverName } from "@/runtime/server/registry"
import { displayName } from "@opencode/ui/project-avatar"
import type { SessionInfo } from "@opencode/client/promise"
import { homeSearchIndex, scheduleHistorySearch } from "./history-search"
import { makeEventListener } from "@solid-primitives/event-listener"
import { createEffect, createMemo, onCleanup, onMount } from "solid-js"
import { createStore } from "solid-js/store"
import type { HomeController } from "../model"
import { homeSessionSearchKey, type HomeSessionRecord, type HomeSessionsController } from "./controller"
import { looksLikeSessionID } from "@/session/search"

type HomeSessionSearchSource = Pick<HomeSessionsController, "data" | "session">

export function createHomeSessionSearchController(home: HomeController, sessions: HomeSessionSearchSource) {
  const command = useCommand()
  const language = useLanguage()
  const layout = useLayout()

  const [state, setState] = createStore<{
    value: string
    focused: boolean
    highlighted: string
    history: SessionInfo[]
    failed: boolean
    lookingUp: boolean
  }>({
    value: "",
    focused: false,
    highlighted: "",
    history: [],
    failed: false,
    lookingUp: false,
  })

  let root: HTMLDivElement | undefined
  let input: HTMLInputElement | undefined
  let list: HTMLDivElement | undefined
  const query = createMemo(() => state.value.trim())

  const open = createMemo(() => state.focused && query().length > 0)
  const index = createMemo(() => (open() ? homeSearchIndex(sessions.data.searchRecords()) : undefined))
  const history = createMemo(() => sessions.session.historyRows(state.history))
  const results = createMemo(() => index()?.(query(), history()) ?? [])

  const active = createMemo(() => {
    const records = results()

    if (records.some((record) => homeSessionSearchKey(record) === state.highlighted)) return state.highlighted

    return records[0] ? homeSessionSearchKey(records[0]) : ""
  })

  createEffect(() => {
    const value = query()
    const exact = !/\s/.test(value) && looksLikeSessionID(value)
    const read = open() ? sessions.session.history(value, exact) : undefined
    setState({ history: [], failed: false, lookingUp: !!read })
    if (!read) return
    onCleanup(
      scheduleHistorySearch(
        read,
        (items, failed) => {
          setState({ history: items, failed, lookingUp: false })
        },
        exact,
      ),
    )
  })

  const placeholder = createMemo(() => {
    const project = home.project.selected()

    if (project) return language.t("home.sessions.search.placeholder.scoped", { scope: displayName(project) })

    if (home.server.list().length > 1) {
      const conn = home.server.focused()

      if (conn) return language.t("home.sessions.search.placeholder.scoped", { scope: serverName(conn) })
    }

    return language.t("home.sessions.search.placeholder")
  })

  onCleanup(
    makeEventListener(document, "pointerdown", (event) => {
      if (!open()) return
      const target = event.target

      if (!(target instanceof Node) || root?.contains(target)) return
      close()
    }),
  )
  onMount(() => {
    if (layout.home.searchFocus.take()) focus()
  })

  command.register("home.search", () => [
    {
      id: "home.sessions.search.focus",
      title: placeholder(),
      keybind: "mod+f",
      hidden: true,
      onSelect: focus,
    },
  ])

  function focus() {
    input?.focus()
    setState("focused", true)
  }

  function close() {
    setState({ value: "", focused: false, highlighted: "", history: [], failed: false, lookingUp: false })
  }

  function update(value: string) {
    setState({ value, highlighted: "" })
  }

  function select(record: HomeSessionRecord, options?: { background?: boolean }) {
    sessions.session.open(record.session, options)

    if (!options?.background) close()
  }

  return {
    query: {
      value: () => state.value,
      placeholder,
      open,
      focus,
      input: update,
      close,
    },
    result: {
      loading: () => sessions.data.loading() || state.lookingUp,
      failed: () => state.failed,
      list: results,
      active,
      noResultsLabel: () =>
        state.failed
          ? "Could not search session history. Try again."
          : language.t("home.sessions.search.noResults", { query: query() }),
      highlight: (record: HomeSessionRecord) => setState("highlighted", homeSessionSearchKey(record)),
      move: (delta: number) => {
        const records = results()

        if (records.length === 0) return
        const index = records.findIndex((record) => homeSessionSearchKey(record) === active())
        const next = ((index === -1 ? 0 : index) + delta + records.length) % records.length
        setState("highlighted", homeSessionSearchKey(records[next]))
        list
          ?.querySelector<HTMLElement>(`[data-key="${CSS.escape(state.highlighted)}"]`)
          ?.scrollIntoView({ block: "nearest" })
      },
      select,
      selectActive: () => {
        const record = results().find((item) => homeSessionSearchKey(item) === active())

        if (record) select(record)
      },
    },
    element: {
      setRoot: (element: HTMLDivElement) => (root = element),
      setInput: (element: HTMLInputElement) => {
        input = element
        // A route shortcut can request focus before the native view mounts.
        if (state.focused) element.focus()
      },
      setList: (element: HTMLDivElement) => (list = element),
    },
  }
}

export type HomeSessionSearchController = ReturnType<typeof createHomeSessionSearchController>
