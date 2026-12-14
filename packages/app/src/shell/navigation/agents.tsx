import type { SessionInfo } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { Icon } from "@opencode/ui/icon"
import { SearchSelect } from "@/runtime/react/search-select"
import { AgentSessionFilters } from "./agents-session-filters.react"
import type { UsageSettings } from "./usage-limits"
import { useQuery } from "@tanstack/solid-query"
import { Key } from "@solid-primitives/keyed"
import { createMemo, For, lazy, onCleanup, Show, Suspense, Switch, Match } from "solid-js"
import { createStore, type SetStoreFunction } from "solid-js/store"
import { createResizeObserver } from "@solid-primitives/resize-observer"
import { useLanguage } from "@/runtime/i18n/language"
import { ServerConnection, serverName } from "@/runtime/server/registry"
import { useGlobal, type ServerCtx } from "@/runtime/server/runtime"
import { useSettings } from "@/settings/model"
import { isSessionForm } from "@/session/requests/session-request-tree"
import { sessionLabel } from "@/session/title"
import { errorMessage } from "@/shell/layout/helpers"
import { showToast } from "@/shell/notifications/toast"
import { useNavigation } from "./controller"
import { AGENT_LABELS, AGENT_VIEWS, useAgentsScope } from "./agents-menu"
import { agentSessionTrees, SESSION_STATUSES, rollupSessionStatus, sessionAwaitsUser, sessionStatus } from "./model"

const AgentInbox = lazy(() => import("./agents-inbox"))
const AgentTasks = lazy(() => import("./agents-tasks"))
const AgentAutomations = lazy(() => import("./agents-automations"))
import { ReactView } from "@/runtime/react/view"
import { useCommand } from "@/shell/commands/command"
import { AgentShortcuts } from "./agents-shortcuts.react"
import { DesktopMemory } from "./desktop-memory"

const AgentUsage = lazy(() => import("./agents-usage"))
const AgentHosts = lazy(() => import("./agents-hosts"))
const AgentHarnesses = lazy(() => import("./agents-harnesses"))
const AgentServers = lazy(() => import("./agents-servers"))
const AgentEnvironments = lazy(() => import("./agents-environments"))
const ProjectEnvironments = lazy(() => import("./project-environments"))
const AgentWorktrees = lazy(() => import("./agents-worktrees"))

type AgentInstruction = {
  sessionID: string
  orienting: boolean
  text: string
  delivery: "steer" | "queue"
  busy: boolean
}

// Active sessions move to the front as their durable state changes. Keep the fleet view bounded; older history is
// still available through server-backed session search instead of being downloaded whenever this screen opens.
const AGENT_SESSION_LIMIT = 500

/** A metadata-only fleet view; transcripts load only when the user opens a session. */
export default function Agents() {
  const language = useLanguage()
  const global = useGlobal()
  const navigation = useNavigation()
  const scope = useAgentsScope()
  const [usage, setUsage] = createStore<Record<string, UsageSettings>>({})
  const command = useCommand()
  const [state, setState] = createStore({
    query: "",
    attention: false,
    selected: "",
    panelServer: "",
    panelSession: "",
  })
  const selection = { get: () => state.selected, set: (key: string) => setState("selected", key) }
  return (
    <section
      aria-label={language.t("agents.title")}
      data-component="agents-workspace"
      class="flex h-full min-h-0 w-full flex-col px-[var(--shell-inline-inset,8px)] pb-[var(--shell-bottom-inset,8px)] pt-[var(--shell-top-inset,8px)]"
    >
      <div class="flex min-h-0 min-w-0 flex-1 flex-col rounded-lg border border-v2-border-border-base bg-v2-background-bg-base">
        <header class="flex shrink-0 flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)] border-b border-v2-border-border-base px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)]">
          <div class="min-w-0 flex-1">
            <h1 class="sr-only text-16-medium md:not-sr-only">{language.t(AGENT_LABELS[scope.view()])}</h1>
            <div class="md:hidden">
              <SearchSelect
                label={language.t("agents.scope.view")}
                value={scope.view()}
                class="w-full"
                options={AGENT_VIEWS.map((view) => ({ value: view, label: language.t(AGENT_LABELS[view]) }))}
                onChange={(value) => {
                  const view = AGENT_VIEWS.find((view) => view === value)
                  if (view) scope.select(view)
                }}
              />
            </div>
            <p class="hidden text-13-regular leading-[var(--line-height-base)] text-v2-text-text-muted md:block">
              {language.t(
                scope.view() === "automations"
                  ? "agents.automations.description"
                  : scope.view() === "servers"
                    ? "infrastructure.description"
                    : "agents.description",
              )}
            </p>
          </div>
          <Button
            variant="outline"
            aria-label={language.t("command.session.new")}
            class="shrink-0 max-md:h-[var(--reddb-spatial-target-min)] max-md:w-[var(--reddb-spatial-target-min)] max-md:p-0"
            onClick={navigation.go.newSession}
          >
            <span class="md:hidden">
              <Icon name="plus" />
            </span>
            <span class="hidden md:inline">{language.t("command.session.new")}</span>
          </Button>
          <ReactView
            component={AgentShortcuts}
            props={{
              title: language.t("agents.shortcuts"),
              triggerLabel: language.t("agents.shortcuts"),
              groups: [
                {
                  id: "available",
                  label: language.t("agents.shortcuts.available"),
                  items: command.options.flatMap((item) => {
                    const keys = command.keybindParts(item.id)
                    return keys.length && !item.disabled ? [{ id: item.id, label: item.title, keys }] : []
                  }),
                },
              ],
            }}
          />
          <Show when={scope.view() === "sessions"}>
            <ReactView
              component={AgentSessionFilters}
              props={{
                query: state.query,
                attention: state.attention,
                filterLabel: language.t("agents.filter"),
                attentionLabel: language.t("agents.attention"),
                setQuery: (value) => setState("query", value),
                setAttention: (value) => setState("attention", value),
              }}
            />
          </Show>
        </header>
        <div
          ref={(element) =>
            createResizeObserver(element, (rect) =>
              element.style.setProperty("--agents-content-height", `${rect.height}px`),
            )
          }
          class="flex min-h-0 min-w-0 w-full flex-1"
        >
          <div class="min-h-0 min-w-0 w-full flex-1 overflow-y-auto px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)] [overflow-wrap:anywhere]">
          <Show when={scope.servers().length === 0}>
            <p role="status">{language.t("agents.scope.missing")}</p>
          </Show>
          <Show when={scope.view() === "memory"}>
            <DesktopMemory />
          </Show>
          <Key each={scope.view() === "servers" ? scope.servers().slice(0, 1) : []} by={ServerConnection.key}>
            {(server) => (
              <section class="flex h-full min-h-0 flex-col">
                <h2 class="mb-2 text-13-medium text-v2-text-text-muted">{serverName(server())}</h2>
                <Show
                  when={!global.servers.health[ServerConnection.key(server())]?.unauthorized}
                  fallback={<p role="alert">{language.t("agents.unavailable")}</p>}
                >
                  <Suspense fallback={<p role="status">{language.t("agents.loading")}</p>}>
                    <AgentServers server={server()} />
                  </Suspense>
                </Show>
              </section>
            )}
          </Key>
          <For each={scope.view() === "servers" ? [] : scope.servers()}>
            {(server) => (
              <section class="mb-5">
                <h2 class="mb-2 text-13-medium text-v2-text-text-muted">{serverName(server)}</h2>
                <Show
                  when={!global.servers.health[ServerConnection.key(server)]?.unauthorized}
                  fallback={<p role="alert">{language.t("agents.unavailable")}</p>}
                >
                  <Switch>
                    <Match when={scope.view() === "sessions"}>
                      <ServerAgents
                        server={server}
                        context={global.ensureServerCtx(server)}
                        query={state.query}
                        attention={state.attention}
                        focusedSessionID={state.panelSession}
                        focus={(sessionID) =>
                          setState({
                            panelServer: ServerConnection.key(server),
                            panelSession: sessionID,
                          })
                        }
                        open={(session) => {
                          navigation.session.open(session, { server })
                        }}
                      />
                    </Match>
                    <Match when={scope.view() === "inbox"}>
                      <AgentInbox server={server} selection={selection} />
                    </Match>
                    <Match when={scope.view() === "tasks"}>
                      <AgentTasks server={server} open={(session) => navigation.session.open(session, { server })} />
                    </Match>
                    <Match when={scope.view() === "automations"}>
                      <Suspense fallback={<p role="status">{language.t("agents.loading")}</p>}>
                        <AgentAutomations server={server} />
                      </Suspense>
                    </Match>
                    <Match when={scope.view() === "usage"}>
                      <AgentUsage
                        server={server}
                        settings={usage[ServerConnection.key(server)] ?? {}}
                        update={(patch) => setUsage(ServerConnection.key(server), patch)}
                      />
                    </Match>
                    <Match when={scope.view() === "hosts"}>
                      <AgentHosts server={server} />
                    </Match>
                    <Match when={scope.view() === "memory"}>
                      <AgentHosts server={server} memory />
                    </Match>
                    <Match when={scope.view() === "harness"}>
                      <AgentHarnesses
                        server={server}
                        openLimit={(target) => {
                          const host = ServerConnection.key(server)
                          setUsage(host, { limits: true, target })
                          scope.select("usage", host)
                        }}
                      />
                    </Match>
                    <Match when={scope.view() === "environments"}>
                      <AgentEnvironments server={server} />
                    </Match>
                    <Match when={scope.view() === "project-environments"}>
                      <ProjectEnvironments server={server} />
                    </Match>
                    <Match when={scope.view() === "worktrees"}>
                      <AgentWorktrees server={server} />
                    </Match>
                  </Switch>
                </Show>
              </section>
            )}
          </For>
          </div>
          <Show when={scope.view() === "sessions" && !!state.panelSession}>
            <aside
              aria-label={language.t("agentTasks.activity")}
              class="flex w-[min(28rem,45%)] min-w-72 shrink-0 flex-col border-l border-v2-border-border-base bg-v2-background-bg-base"
            >
              <div class="flex shrink-0 items-center justify-between border-b border-v2-border-border-base px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-inset-sm)]">
                <span class="text-13-medium">{language.t("agentTasks.activity")}</span>
                <Button
                  size="small"
                  variant="ghost"
                  aria-label={language.t("common.close")}
                  onClick={() => setState({ panelServer: "", panelSession: "" })}
                >
                  <Icon name="close" />
                </Button>
              </div>
              <div class="min-h-0 flex-1 overflow-y-auto px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-inset-sm)] [overflow-wrap:anywhere]">
                <For each={scope.servers()}>
                  {(server) => (
                    <Show when={ServerConnection.key(server) === state.panelServer}>
                      <Suspense fallback={<p role="status">{language.t("common.loading")}</p>}>
                        <AgentTasks
                          server={server}
                          open={(session) => navigation.session.open(session, { server })}
                          sessionID={state.panelSession}
                        />
                      </Suspense>
                    </Show>
                  )}
                </For>
              </div>
            </aside>
          </Show>
        </div>
      </div>
    </section>
  )
}

function ServerAgents(props: {
  server: ServerConnection.Any
  context: ServerCtx
  query: string
  attention: boolean
  focusedSessionID?: string
  focus?: (sessionID: string) => void
  open: (session: SessionInfo) => void
}) {
  const language = useLanguage()
  const settings = useSettings()
  const [instruction, setInstruction] = createStore<AgentInstruction>({
    sessionID: "",
    orienting: false,
    text: "",
    delivery: "steer",
    busy: false,
  })
  const lifetime = { active: true }
  onCleanup(() => (lifetime.active = false))
  // Own pending controls with the draft: moving a family between status groups remounts its rows.
  const run = (sessionID: string, request: () => Promise<unknown>, reset = false) => {
    if (instruction.busy) return
    setInstruction("busy", true)
    void request()
      .then(() => {
        if (lifetime.active && reset && instruction.sessionID === sessionID)
          setInstruction({ orienting: false, text: "" })
      })
      .catch((error) => {
        if (!lifetime.active) return
        showToast({
          title: language.t("common.requestFailed"),
          description: errorMessage(error, language.t("common.requestFailed")),
        })
      })
      .finally(() => {
        if (lifetime.active) setInstruction("busy", false)
      })
  }
  const query = useQuery(() => ({
    queryKey: ["agents-sessions", ServerConnection.key(props.server)],
    enabled: props.context.sdk.connection.status() === "connected",
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      const page = await props.context.sdk.api.session.list(
        { limit: AGENT_SESSION_LIMIT, order: "desc", archived: "exclude" },
        { signal },
      )
      return page.data
    },
    retry: false,
    staleTime: 30000,
  }))
  const sessions = createMemo(() =>
    props.context.data.session
      .apply([
        ...new Map(
          [...(query.data ?? []), ...props.context.data.session.list()].map((item) => [item.id, item]),
        ).values(),
      ])
      .filter((item) => !item.time.archived),
  )
  const status = (session: SessionInfo) =>
    sessionStatus({
      approval:
        props.context.data.session.permission
          .list(session.id)
          ?.some((request) => !settings.permissions.autoApprove() || request.metadata?.protected !== undefined) ??
        false,
      input: props.context.data.session.form.list(session.id)?.some(isSessionForm) ?? false,
      working: props.context.data.session.status(session.id) === "running",
      queued: props.context.data.session.pending.list(session.id).some((item) => item.type !== "synthetic"),
      failed: props.context.notification.session.all(session.id).at(-1)?.type === "error",
      done: props.context.notification.session.unseenCount(session.id) > 0,
    })
  const trees = createMemo(() =>
    agentSessionTrees(sessions()).map((tree) => ({
      ...tree,
      status: rollupSessionStatus(tree.rows.map((row) => status(row.session))),
    })),
  )
  const groups = createMemo(() =>
    [...SESSION_STATUSES, undefined].flatMap((group) => {
      const list = trees().filter(
        (tree) =>
          tree.status === group &&
          (!props.attention || sessionAwaitsUser(group)) &&
          tree.rows.some(({ session: item }) =>
            `${sessionLabel(item)} ${item.location.directory} ${item.agent ?? ""}`
              .toLowerCase()
              .includes(props.query.toLowerCase()),
          ),
      )
      return list.length ? [{ status: group, list }] : []
    }),
  )
  return (
    <>
      <Show when={query.isFetching && query.isPending}>
        <p role="status">{language.t("common.loading")}</p>
      </Show>
      <Show when={props.context.sdk.connection.status() !== "connected"}>
        <p role="status" class="text-13-regular text-v2-text-text-muted">
          {language.t("agents.reconnecting")}
        </p>
      </Show>
      <Show when={query.isError}>
        <Button variant="outline" onClick={() => void query.refetch()}>
          {language.t("common.retry")}
        </Button>
        <p role="alert">{errorMessage(query.error, language.t("common.requestFailed"))}</p>
      </Show>
      <Show when={!query.isPending && !groups().length}>
        <p class="text-13-regular text-v2-text-text-muted">{language.t("agents.empty")}</p>
      </Show>
      <For each={groups().map((group) => group.status ?? "idle")}>
        {(groupID) => {
          const group = () => groups().find((item) => (item.status ?? "idle") === groupID)
          return (
            <section class="mb-4">
              <h3 class="mb-2 text-12-medium text-v2-text-text-muted">
                {groupID === "idle" ? language.t("agents.idle") : language.t(`navigation.status.${groupID}`)}
              </h3>
              <For each={group()?.list.map((tree) => tree.root.id) ?? []}>
                {(rootID) => {
                  const tree = () => group()?.list.find((item) => item.root.id === rootID)
                  const root = () => tree()?.root
                  return (
                    <div class="mb-2 rounded-lg border border-v2-border-border-base">
                      <div
                        class="truncate border-b border-v2-border-border-base px-3 py-1 text-12-regular text-v2-text-text-muted"
                        title={root()?.location.directory}
                      >
                        <Show when={root()}>
                          {(session) =>
                            props.context.projects.forSession(session())?.name ??
                            props.context.projects.forSession(session())?.worktree ??
                            session().location.directory
                          }
                        </Show>
                      </div>
                      <For each={tree()?.rows.map((row) => row.session.id) ?? []}>
                        {(sessionID) => {
                          const row = () => tree()?.rows.find((item) => item.session.id === sessionID)
                          return (
                            <Show when={row()}>
                              {(entry) => (
                                <AgentSession
                                  session={entry().session}
                                  context={props.context}
                                  instruction={instruction}
                                  setInstruction={setInstruction}
                                  run={(request, reset) => run(entry().session.id, request, reset)}
                                  depth={entry().depth}
                                  status={status(entry().session)}
                                  focused={props.focusedSessionID === entry().session.id}
                                  focus={props.focus ? () => props.focus?.(entry().session.id) : undefined}
                                  open={() => props.open(entry().session)}
                                />
                              )}
                            </Show>
                          )
                        }}
                      </For>
                    </div>
                  )
                }}
              </For>
            </section>
          )
        }}
      </For>
    </>
  )
}

function AgentSession(props: {
  session: SessionInfo
  context: ServerCtx
  depth: number
  instruction: AgentInstruction
  setInstruction: SetStoreFunction<AgentInstruction>
  run: (request: () => Promise<unknown>, reset?: boolean) => void
  status: ReturnType<typeof sessionStatus>
  focused?: boolean
  focus?: () => void
  open: () => void
}) {
  const language = useLanguage()
  const state = props.instruction
  const setState = props.setInstruction
  return (
    <div
      class="border-b border-v2-border-border-base px-3 py-2 last:border-b-0"
      style={{ "padding-inline-start": `${12 + props.depth * 16}px` }}
    >
      <div class="flex flex-wrap items-center gap-2">
        <button type="button" class="min-w-0 flex-1 text-start" onClick={props.open}>
          <span class="block truncate text-13-medium">{sessionLabel(props.session)}</span>
          <span class="block truncate text-12-regular text-v2-text-text-muted">
            {props.session.agent} · {props.session.location.directory}
          </span>
        </button>
        <Show when={props.status}>
          {(status) => (
            <span class="text-12-regular text-v2-text-text-muted">{language.t(`navigation.status.${status()}`)}</span>
          )}
        </Show>
        <Button
          size="small"
          variant="ghost"
          disabled={state.busy}
          onClick={() =>
            setState({
              sessionID: props.session.id,
              orienting: state.sessionID !== props.session.id || !state.orienting,
              text: state.sessionID === props.session.id ? state.text : "",
            })
          }
        >
          {language.t("agents.orient")}
        </Button>
        <Show when={props.status === "working"}>
          <Button
            size="small"
            variant="outline"
            disabled={state.busy}
            onClick={() => props.run(() => props.context.sdk.api.session.interrupt({ sessionID: props.session.id }))}
          >
            {language.t("agents.interrupt")}
          </Button>
        </Show>
        <Show when={props.focus}>
          <Button
            size="small"
            variant={props.focused ? "outline" : "ghost"}
            aria-pressed={props.focused}
            aria-label={language.t("agentTasks.activity")}
            title={language.t("agentTasks.activity")}
            onClick={() => props.focus?.()}
          >
            {language.t("agentTasks.activity")}
          </Button>
        </Show>
      </div>
      <Show when={state.orienting && state.sessionID === props.session.id}>
        <form
          class="mt-2 flex flex-wrap gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            if (state.text.trim())
              props.run(
                () =>
                  props.context.sdk.api.session.prompt({
                    sessionID: props.session.id,
                    text: state.text,
                    delivery: state.delivery,
                  }),
                true,
              )
          }}
        >
          <textarea
            class="w-full rounded-md border border-v2-border-border-base bg-transparent p-2 text-13-regular"
            aria-label={language.t("agents.instruction")}
            placeholder={language.t("agents.instruction")}
            value={state.text}
            disabled={state.busy}
            onInput={(event) => setState("text", event.currentTarget.value)}
          />
          <select
            aria-label={language.t("agents.delivery")}
            value={state.delivery}
            disabled={state.busy}
            onChange={(event) => setState("delivery", event.currentTarget.value === "queue" ? "queue" : "steer")}
          >
            <option value="steer">{language.t("agents.steer")}</option>
            <option value="queue">{language.t("agents.queue")}</option>
          </select>
          <Button type="submit" size="small" disabled={state.busy || !state.text.trim()}>
            {language.t("agents.send")}
          </Button>
        </form>
      </Show>
    </div>
  )
}
