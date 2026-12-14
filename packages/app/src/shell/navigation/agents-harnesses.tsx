import { Harness } from "@opencode/schema/harness"
import { useSearchParams } from "@solidjs/router"
import { useQuery } from "@tanstack/solid-query"
import { card } from "@reddb-io/design-system/contracts/card"
import { input } from "@reddb-io/design-system/contracts/input"
import { textarea } from "@reddb-io/design-system/contracts/textarea"
import { Button } from "@opencode/ui/button"
import { Icon } from "@opencode/ui/icon"
import { Tabs } from "@opencode/ui/tabs"
import { badge } from "@reddb-io/design-system/contracts/badge"
import { multiColumnLayout } from "@reddb-io/design-system/contracts/multi-column-layout"
import { SearchSelect } from "@/runtime/react/search-select"
import { sidebarPanel } from "@reddb-io/design-system/contracts/sidebar-panel"
import { batch, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js"
import { createStore, reconcile } from "solid-js/store"
import { Key } from "@solid-primitives/keyed"
import { useLanguage } from "@/runtime/i18n/language"
import { uuid } from "@/runtime/persistence/uuid"
import { useGlobal } from "@/runtime/server/runtime"
import { ServerConnection, serverName } from "@/runtime/server/registry"
import { errorMessage } from "@/shell/layout/helpers"
import { useNavigation } from "./controller"
import { limitName, limitReset, limitTarget, type LimitTarget } from "./usage-limits"
import { ServerCapabilities } from "@opencode/schema/server-capabilities"
import { useSettingsSurface } from "@/settings/surface"
import { IntegrationConnections } from "@opencode/util/integration-connections"
import { CommandCenter } from "./command-center"

function HarnessExecution(props: {
  run: Pick<Harness.Run, "driver" | "model" | "effectiveModel" | "modelReroute" | "account" | "providerInstanceID" | "host" | "wait">
  host: string
}) {
  const language = useLanguage()
  return (
    <div class="min-w-0 space-y-1 text-caption" data-component="harness-execution">
      <p class="m-0 truncate text-ink-muted" title={props.run.host ?? props.host}>
        {[language.t(`harness.executor.${props.run.driver}`),
          props.run.model ?? props.run.effectiveModel ?? language.t("harness.execution.defaultModel"),
          IntegrationConnections.executorAccountLabel(props.run.account) ?? props.run.providerInstanceID,
          props.run.host ?? props.host].filter(Boolean).join(" · ")}
      </p>
      <Show when={props.run.wait}>
        {(waiting) => <HarnessWait wait={waiting()} />}
      </Show>
      <Show when={props.run.modelReroute}>
        {(reroute) => (
          <p class="m-0 text-ink-muted" title={reroute().reason}>
            {language.t("harness.execution.rerouted", { from: reroute().from, to: reroute().to })}
          </p>
        )}
      </Show>
    </div>
  )
}

function HarnessWait(props: { wait: NonNullable<Harness.Run["wait"]> }) {
  const language = useLanguage()
  const [now, setNow] = createSignal(Date.now())
  const timer = setInterval(() => setNow(Date.now()), 1000)
  onCleanup(() => clearInterval(timer))
  return (
    <p class="m-0 text-ink-muted" data-component="harness-wait">
      {[language.t(`harness.execution.wait.${props.wait.kind}`), props.wait.operation].filter(Boolean).join(" · ")}{" · "}
      {Math.max(0, Math.floor((now() - props.wait.since) / 1000))}s
    </p>
  )
}

export default function AgentHarnesses(props: { server: ServerConnection.Any; openLimit: (target: LimitTarget) => void }) {
  const language = useLanguage()
  const global = useGlobal()
  const navigation = useNavigation()
  const settings = useSettingsSurface()
  const [params, setParams] = useSearchParams()
  const api = () => global.ensureServerCtx(props.server).sdk.api.harness
  const connected = () => global.ensureServerCtx(props.server).sdk.connection.status() === "connected"
  const [state, setState] = createStore({
    view: "sessions",
    driver: "redcode" as Harness.Driver | "redcode",
    providerInstanceID: "",
    directory: "",
    mcpScope: "",
    mcpServers: [] as string[],
    originalImages: false,
    model: "",
    customModel: false,
    effort: "" as Harness.Effort | "",
    permissionMode: "default" as Harness.PermissionMode,
    backgroundWait: false,
    delegation: false,
    computerUse: false,
    executable: {} as Record<string, string>,
    home: {} as Record<string, string>,
    idleTimeoutSeconds: {} as Record<string, string>,
    environment: {} as Record<string, string>,
    arguments: {} as Record<string, string>,
    newInstance: {
      driver: "codex" as Harness.Driver,
      id: "",
      label: "",
      executable: "codex",
      home: "",
      idleTimeoutSeconds: "60",
    },
    busy: false,
    error: "",
    runID: "",
    inspecting: false,
    prompt: "",
    images: [] as Harness.Image[],
    promptID: uuid(),
    delivery: "queue" as "queue" | "steer",
    answers: {} as Record<string, string>,
    declineMessages: {} as Record<string, string>,
    stopped: false,
    login: undefined as string | undefined,
  })
  const lifetime = { active: true }
  onCleanup(() => {
    lifetime.active = false
  })
  const appearance = card({ padding: "md" })
  const inspector = sidebarPanel()
  const columns = multiColumnLayout()
  const query = useQuery(() => ({
    queryKey: ["harnesses", ServerConnection.key(props.server)],
    queryFn: ({ signal }) => api().list({ signal }),
    enabled: connected(),
    retry: false,
    refetchInterval: 3000,
  }))
  const tools = useQuery(() => ({
    queryKey: ["agent-tools", ServerConnection.key(props.server), "harness-binding"],
    queryFn: ({ signal }) => global.ensureServerCtx(props.server).sdk.api.agentTools.list({ signal }),
    enabled: connected() && state.view === "sessions" && state.driver !== "redcode",
    retry: false,
    refetchInterval: 5000,
  }))
  const computerUse = () => tools.data?.tools.find((tool) => tool.id === "computer-use")
  const computerUseReady = () => {
    const item = computerUse()
    return (
      ServerCapabilities.supports(
        global.servers.health[ServerConnection.key(props.server)]?.capabilities,
        ServerCapabilities.Feature.computerUseHarnessBinding,
      ) &&
      !!item?.supported &&
      !!item.installed &&
      !!item.settings.enabled
    )
  }
  const detail = useQuery(() => ({
    queryKey: ["harness-run", ServerConnection.key(props.server), state.runID],
    queryFn: ({ signal }) => api().read({ runID: state.runID }, { signal }),
    enabled: connected() && !!state.runID && state.inspecting,
    retry: false,
    refetchInterval: 1000,
  }))
  const login = useQuery(() => ({
    queryKey: ["harness-login", ServerConnection.key(props.server), state.login],
    queryFn: ({ signal }) => api().loginStatus({ providerInstanceID: state.login! }, { signal }),
    enabled: connected() && !!state.login,
    retry: false,
    refetchInterval: (query) => (query.state.data?.state === "pending" ? 1000 : false),
  }))
  const action = async (run: () => Promise<unknown>) => {
    if (state.busy) return
    setState({ busy: true, error: "" })
    try {
      await run()
      if (lifetime.active) {
        void query.refetch()
        if (state.runID && state.inspecting) void detail.refetch()
      }
    } catch (error) {
      if (lifetime.active) setState("error", errorMessage(error, language.t("common.requestFailed")))
    } finally {
      if (lifetime.active) setState("busy", false)
    }
  }
  // Each change gives the instruction a new identity, so a retried send never repeats an older one.
  const attach = (files: File[]) =>
    void action(async () => {
      const runID = state.runID
      const images = await Promise.all(
        files
          .filter((file) => file.type.startsWith("image/"))
          .slice(0, MAX_IMAGES - state.images.length)
          // An image the browser cannot decode or encode is rejected like an unsupported one.
          .map((file) => harnessImage(file, state.originalImages).catch(() => undefined)),
      )
      if (runID !== state.runID || !lifetime.active) return
      const accepted = images.filter((image) => image !== undefined)
      if (accepted.length) setState({ images: [...state.images, ...accepted], promptID: uuid() })
      if (accepted.length < images.length) throw new Error(language.t("harness.imageRejected"))
    })
  let imageInput: HTMLInputElement | undefined
  let inspectorElement: HTMLElement | undefined
  let requestsElement: HTMLElement | undefined
  const outputPositions = new Map<string, number>()
  let openElement: HTMLButtonElement | undefined
  const focusInspector = () => {
    if (!inspectorElement?.isConnected) return
    inspectorElement.focus({ preventScroll: true })
    inspectorElement.scrollIntoView({ block: "nearest" })
  }
  const drafts = new Map<
    string,
    { prompt: string; images: Harness.Image[]; delivery: "queue" | "steer"; promptID: string }
  >()
  const positions = new Map<string, { start: number; end: number; top: number }>()
  const responses = new Map<string, { answers: Record<string, string>; declineMessages: Record<string, string> }>()
  let composer: HTMLTextAreaElement | undefined
  const rememberPosition = () => {
    if (!composer?.isConnected || !state.runID || !state.prompt) return
    positions.set(state.runID, { start: composer.selectionStart, end: composer.selectionEnd, top: composer.scrollTop })
  }
  function restorePosition(element: HTMLTextAreaElement) {
    composer = element
    const id = state.runID
    queueMicrotask(() => {
      const position = positions.get(id)
      if (!position || !element.isConnected || state.runID !== id || composer !== element) return
      element.setSelectionRange(position.start, position.end)
      element.scrollTop = position.top
    })
  }
  const inspect = (runID: string) => {
    if (runID === state.runID && state.inspecting) return focusInspector()
    const visible = state.inspecting
    batch(() => {
      if (runID !== state.runID) {
        rememberPosition()
        if (state.runID && (state.prompt || state.images.length)) {
          drafts.set(state.runID, {
            prompt: state.prompt,
            images: [...state.images],
            delivery: state.delivery,
            promptID: state.promptID,
          })
        }
        if (state.runID && (Object.keys(state.answers).length || Object.keys(state.declineMessages).length))
          responses.set(state.runID, { answers: { ...state.answers }, declineMessages: { ...state.declineMessages } })
        const response = responses.get(runID)
        setState("answers", reconcile(response?.answers ?? {}))
        setState("declineMessages", reconcile(response?.declineMessages ?? {}))
        responses.delete(runID)
      }
      setState({
        ...(runID !== state.runID
          ? {
              stopped: false,
              prompt: "",
              images: [],
              delivery: "queue" as const,
              promptID: uuid(),
              ...drafts.get(runID),
            }
          : {}),
        runID,
        inspecting: !!runID,
      })
      drafts.delete(runID)
    })
    if (visible) {
      queueMicrotask(focusInspector)
      if (composer) restorePosition(composer)
    }
  }
  const back = () => {
    rememberPosition()
    setState("inspecting", false)
    queueMicrotask(() => {
      if (!openElement?.isConnected) return
      openElement.focus({ preventScroll: true })
      openElement.scrollIntoView({ block: "nearest" })
    })
  }
  const directory = () => state.directory || (typeof params.directory === "string" ? params.directory : "")
  const providerID = (provider: { id?: string; driver: Harness.Driver }) => provider.id ?? provider.driver
  const managedChatGPT = (provider: Pick<Harness.Provider, "account">) => provider.account?.method === "chatgpt-token-sharing"
  const selectedProviderID = () => {
    if (state.driver === "redcode") return "redcode"
    const provider = query.data?.providers.find((item) => item.driver === state.driver)
    return state.providerInstanceID || (provider ? providerID(provider) : state.driver)
  }
  const acp = () => state.driver === "acp" || state.driver === "antigravity"
  const scope = () => JSON.stringify([ServerConnection.key(props.server), selectedProviderID(), directory()])
  const selectedMcp = () => (acp() && state.mcpScope === scope() ? state.mcpServers : [])
  const servers = useQuery(() => ({
    queryKey: ["harness-mcp", scope()],
    enabled: false,
    retry: false,
    queryFn: ({ signal }) =>
      global.ensureServerCtx(props.server).sdk.api.mcp.list({ location: { directory: directory() } }, { signal }),
  }))
  return (
    <div class="flex flex-col gap-4 text-13-regular leading-[var(--line-height-base)]">
      <Show when={query.isError || !connected()}>
        <p role="alert">{language.t("harness.externalUnavailable")}</p>
      </Show>
      <Show when={state.error}>
        <p role="alert">{state.error}</p>
      </Show>
      <div class={columns.root()}>
        <Show when={state.inspecting}>
          <article
            ref={(element) => {
              inspectorElement = element
              queueMicrotask(focusInspector)
            }}
            tabIndex={-1}
            aria-label={language.t("harness.inspector")}
            aria-busy={detail.isPending}
            class={columns.main({
              class: columns.column({
                class: inspector.root({
                  class:
                    "order-2 max-h-[min(80dvh,calc(var(--agents-content-height,100dvh)-2rem))] rounded-lg border border-muted focus-visible:outline-2 focus-visible:outline-focus",
                }),
              }),
            })}
          >
            <header class={inspector.toolbar({ class: "flex-wrap" })}>
              <h3 class="min-w-0 flex-1 text-body font-medium">
                <Show
                  when={detail.data?.run.id === state.runID && detail.data}
                  fallback={language.t("harness.inspector")}
                >
                  {(result) => (
                    <>
                      {language.t(`harness.driver.${result().run.driver}`)} ·{" "}
                      {language.t(`harness.state.${result().run.state}`)}
                    </>
                  )}
                </Show>
              </h3>
              <Button
                variant="ghost"
                aria-label={language.t(navigation.mobile() ? "harness.backToSessions" : "common.close")}
                onClick={back}
              >
                {language.t(navigation.mobile() ? "harness.back" : "common.close")}
              </Button>
              <Show when={detail.data?.requests.length}>
                <Button
                  variant="outline"
                  aria-label={language.t("harness.reviewRequests")}
                  onClick={() => {
                    const body = requestsElement?.parentElement
                    if (!requestsElement || !body) return
                    requestsElement.focus({ preventScroll: true })
                    body.scrollTop += requestsElement.getBoundingClientRect().top - body.getBoundingClientRect().top
                  }}
                >
                  {language.t(navigation.mobile() ? "harness.requestsShort" : "harness.reviewRequests")}
                </Button>
              </Show>
            </header>
            <Show when={detail.isError}>
              <p role="alert" class="p-[var(--reddb-spatial-inset-sm)]">
                {language.t("harness.runUnavailable")}
              </p>
            </Show>
            <Show when={detail.isPending}>
              <p role="status" class="p-[var(--reddb-spatial-inset-sm)]">
                {language.t("agents.loading")}
              </p>
            </Show>
            <Show when={detail.data?.run.id === state.runID && detail.data}>
              {(result) => (
                <div
                  class={inspector.body({
                    class:
                      "flex flex-col gap-[var(--reddb-spatial-gap-md)] overflow-y-auto pt-[var(--reddb-spatial-inset-sm)]",
                  })}
                >
                  <HarnessExecution run={result().run} host={serverName(props.server)} />
                  <Show when={result().tasks?.some((task) => task.kind === "agent")}>
                    <section aria-label="Subagents" class="flex flex-col gap-2">
                      <h3 class="text-body font-medium">Subagents</h3>
                      <Key each={result().tasks?.filter((task) => task.kind === "agent")} by="id">
                        {(task) => (
                          <details>
                            <summary class="cursor-pointer break-words">
                              {task().title || task().id} · {task().status}
                              {task().wait?.state === "waiting" ? " · Waiting" : ""}
                            </summary>
                            <Show when={task().parentTaskID}>
                              <p class="text-ink-muted">Parent · {task().parentTaskID}</p>
                            </Show>
                            <pre class="max-h-60 overflow-auto whitespace-pre-wrap break-words">{task().output}</pre>
                            <Show when={task().truncated}>
                              <p>Showing the most recent output.</p>
                            </Show>
                          </details>
                        )}
                      </Key>
                    </section>
                  </Show>
                  <Show when={result().run.state === "unknown"}>
                    <section class="flex flex-col gap-2">
                      <p>{language.t("harness.reconcileNote")}</p>
                      <label class="flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={state.stopped}
                          onChange={(event) => setState("stopped", event.currentTarget.checked)}
                        />
                        {language.t("harness.originalStopped")}
                      </label>
                      <Button
                        variant="outline"
                        disabled={state.busy || !state.stopped}
                        onClick={() =>
                          void action(async () => {
                            await api().reconcile({ runID: state.runID })
                            if (lifetime.active) setState("stopped", false)
                          })
                        }
                      >
                        {language.t("harness.reconcile")}
                      </Button>
                    </section>
                  </Show>
                  <Show when={result().run.backgroundWait}>
                    <p class="text-ink-muted">{language.t("harness.backgroundWaitEnabled")}</p>
                  </Show>
                  <Show when={result().run.computerUse}>
                    {(binding) => (
                      <section class="rounded border border-v2-border-base p-3">
                        <h4 class="text-13-medium">{language.t("harness.computerUse.bound")}</h4>
                        <p class="text-ink-muted">
                          {binding().hostID} · {binding().capabilityID}
                        </p>
                        <Show when={binding().server}>
                          {(server) => <p class="truncate text-ink-muted">{server()}</p>}
                        </Show>
                        <div class="mt-2 flex flex-wrap gap-2">
                          <Button
                            variant="outline"
                            disabled={state.busy}
                            onClick={() =>
                              void action(() =>
                                global.ensureServerCtx(props.server).sdk.api.agentTools.probe({ id: "computer-use" }),
                              )
                            }
                          >
                            {language.t("harness.computerUse.diagnose")}
                          </Button>
                          <Button variant="outline" onClick={() => settings.open("extensions")}>
                            {language.t("harness.computerUse.open")}
                          </Button>
                          <Button
                            variant="outline"
                            disabled={state.busy}
                            onClick={() => void action(() => api().revokeComputerUse({ runID: state.runID }))}
                          >
                            {language.t("harness.computerUse.revoke")}
                          </Button>
                        </div>
                      </section>
                    )}
                  </Show>
                  <Show when={result().requests.length}>
                    <section
                      ref={requestsElement}
                      tabIndex={-1}
                      aria-label={language.t("harness.requests")}
                      class="flex flex-col gap-[var(--reddb-spatial-gap-md)] focus-visible:outline-2 focus-visible:outline-focus"
                    >
                      <Key each={result().requests} by="id">
                        {(request) => (
                          <section class="rounded border border-v2-border-base p-3">
                            <h4 class="text-13-medium">{language.t(`harness.request.${request().kind}`)}</h4>
                            <pre class="max-h-80 overflow-auto whitespace-pre-wrap break-words">{request().detail}</pre>
                            <Key each={request().questions} by="id">
                              {(question) => (
                                <label class="mt-2 block">
                                  {question().text}
                                  <input
                                    class={input({ size: "sm", class: "mt-1 w-full" })}
                                    list={`${state.runID}-${request().id}-${question().id}`}
                                    value={state.answers[`${request().id}:${question().id}`] ?? ""}
                                    onInput={(event) =>
                                      setState("answers", `${request().id}:${question().id}`, event.currentTarget.value)
                                    }
                                  />
                                  <datalist id={`${state.runID}-${request().id}-${question().id}`}>
                                    <For each={question().options}>{(option) => <option value={option} />}</For>
                                  </datalist>
                                </label>
                              )}
                            </Key>
                            <label class="mt-2 block">
                              {language.t("harness.declineMessage")}
                              <input
                                class={input({ size: "sm", class: "mt-1 w-full" })}
                                value={state.declineMessages[request().id] ?? ""}
                                onInput={(event) =>
                                  setState("declineMessages", request().id, event.currentTarget.value)
                                }
                              />
                            </label>
                            <div class="mt-3 flex gap-2">
                              <Show when={request().kind !== "unsupported"}>
                                <Button
                                  disabled={state.busy}
                                  onClick={() =>
                                    void action(() =>
                                      api().answer({
                                        runID: state.runID,
                                        request: request().id,
                                        allow: true,
                                        answers: Object.fromEntries(
                                          request().questions.map((question) => [
                                            question.id,
                                            state.answers[`${request().id}:${question.id}`] ?? "",
                                          ]),
                                        ),
                                      }),
                                    )
                                  }
                                >
                                  {language.t(
                                    request().kind === "question"
                                      ? "harness.answer"
                                      : request().kind === "plan"
                                        ? "harness.approvePlan"
                                        : "harness.allow",
                                  )}
                                </Button>
                              </Show>
                              <Show when={request().session}>
                                <Button
                                  variant="outline"
                                  disabled={state.busy}
                                  onClick={() =>
                                    void action(() =>
                                      api().answer({
                                        runID: state.runID,
                                        request: request().id,
                                        allow: true,
                                        answers: {},
                                        session: true,
                                      }),
                                    )
                                  }
                                >
                                  {language.t("harness.allowSession")}
                                </Button>
                              </Show>
                              <Button
                                variant="outline"
                                disabled={state.busy}
                                onClick={() =>
                                  void action(() =>
                                    api().answer({
                                      runID: state.runID,
                                      request: request().id,
                                      allow: false,
                                      answers: {},
                                      ...(state.declineMessages[request().id]?.trim()
                                        ? { message: state.declineMessages[request().id] }
                                        : {}),
                                    }),
                                  )
                                }
                              >
                                {language.t("harness.decline")}
                              </Button>
                            </div>
                          </section>
                        )}
                      </Key>
                    </section>
                  </Show>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault()
                      void action(async () => {
                        const { runID, promptID } = state
                        await api().prompt({
                          runID,
                          id: promptID,
                          text: state.prompt,
                          ...(state.images.length ? { images: state.images } : {}),
                          delivery:
                            result().run.capabilities.steer && result().run.state === "running"
                              ? state.delivery
                              : "queue",
                        })
                        if (!lifetime.active) return
                        if (drafts.get(runID)?.promptID === promptID) drafts.delete(runID)
                        if (!drafts.has(runID) && (state.runID !== runID || state.promptID === promptID))
                          positions.delete(runID)
                        if (state.runID === runID && state.promptID === promptID)
                          setState({ prompt: "", images: [], promptID: uuid() })
                      })
                    }}
                    class="flex flex-col gap-2"
                  >
                    <label>
                      {language.t("harness.instruction")}
                      <textarea
                        ref={restorePosition}
                        required={!state.images.length}
                        class={textarea({ class: "mt-1 w-full" })}
                        value={state.prompt}
                        onInput={(event) => setState({ prompt: event.currentTarget.value, promptID: uuid() })}
                        onPaste={(event) => {
                          const files = Array.from(event.clipboardData?.files ?? [])
                          // Text copied along with an image, such as spreadsheet cells, pastes as text.
                          if (
                            state.busy ||
                            !files.some((file) => file.type.startsWith("image/")) ||
                            event.clipboardData?.getData("text/plain")
                          )
                            return
                          event.preventDefault()
                          attach(files)
                        }}
                        onDragOver={(event) => {
                          if (event.dataTransfer?.types.includes("Files")) event.preventDefault()
                        }}
                        onDrop={(event) => {
                          const files = Array.from(event.dataTransfer?.files ?? [])
                          if (!files.length) return
                          event.preventDefault()
                          attach(files)
                        }}
                      />
                    </label>
                    <Show when={state.images.length}>
                      <ul aria-label={language.t("harness.images")} class="flex flex-wrap gap-2">
                        <For each={state.images}>
                          {(image, index) => (
                            <li class="flex items-start gap-1">
                              <img
                                src={`data:${image.mediaType};base64,${image.data}`}
                                alt={language.t("harness.image", { index: index() + 1 })}
                                class="size-16 rounded border border-v2-border-base object-cover"
                              />
                              <Button
                                size="small"
                                variant="ghost"
                                aria-label={language.t("harness.removeImage", { index: index() + 1 })}
                                onClick={() =>
                                  setState({
                                    images: state.images.filter((_, position) => position !== index()),
                                    promptID: uuid(),
                                  })
                                }
                              >
                                <Icon name="close" />
                              </Button>
                            </li>
                          )}
                        </For>
                      </ul>
                    </Show>
                    <Show when={state.images.length < MAX_IMAGES}>
                      <input
                        ref={imageInput}
                        type="file"
                        multiple
                        accept={IMAGE_TYPES.join(",")}
                        class="hidden"
                        onChange={(event) => {
                          attach(Array.from(event.currentTarget.files ?? []))
                          event.currentTarget.value = ""
                        }}
                      />
                      <Button
                        type="button"
                        variant="outline"
                        class="self-start"
                        disabled={state.busy}
                        onClick={() => imageInput?.click()}
                      >
                        {language.t("harness.attachImages")}
                      </Button>
                      <label class="flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={state.originalImages}
                          onChange={(event) => setState("originalImages", event.currentTarget.checked)}
                        />
                        Keep original resolution for new images (5 MiB encoded limit)
                      </label>
                    </Show>
                    <label>
                      {language.t("harness.delivery")}
                      <select
                        aria-label={language.t("harness.delivery")}
                        class={input({ size: "sm" })}
                        value={
                          result().run.capabilities.steer && result().run.state === "running" ? state.delivery : "queue"
                        }
                        onChange={(event) =>
                          setState({
                            delivery: event.currentTarget.value === "steer" ? "steer" : "queue",
                            promptID: uuid(),
                          })
                        }
                      >
                        <option value="queue">{language.t("harness.queue")}</option>
                        <Show when={result().run.capabilities.steer && result().run.state === "running"}>
                          <option value="steer">{language.t("harness.steer")}</option>
                        </Show>
                      </select>
                    </label>
                    <Button
                      type="submit"
                      disabled={
                        state.busy ||
                        (!state.prompt.trim() && !state.images.length) ||
                        !["ready", "running", "waiting", "interrupted"].includes(result().run.state)
                      }
                    >
                      {language.t("harness.send")}
                    </Button>
                  </form>
                  <details open={!navigation.mobile()}>
                    <summary class="cursor-pointer py-[var(--reddb-spatial-gap-sm)] text-body">
                      {language.t("harness.executionControls")}
                    </summary>
                    <p class="break-all text-ink-muted">{result().run.directory}</p>
                    <Show when={result().run.mcpServers?.length}>
                      <p class="break-all text-ink-muted">Workspace MCP · {result().run.mcpServers?.join(", ")}</p>
                    </Show>
                    <Show when={result().run.detail}>
                      <p role="status">{result().run.detail}</p>
                    </Show>
                    <p>{language.plural("harness.queued", result().run.queued, { count: result().run.queued })}</p>
                    <div class="flex flex-wrap gap-2">
                      <Button
                        variant="outline"
                        disabled={state.busy || !["running", "waiting"].includes(result().run.state)}
                        onClick={() => void action(() => api().interrupt({ runID: state.runID }))}
                      >
                        {language.t("harness.interrupt")}
                      </Button>
                      <Button
                        variant="outline"
                        disabled={
                          state.busy ||
                          !["interrupted", "failed"].includes(result().run.state) ||
                          !result().run.capabilities.resume ||
                          !result().run.nativeID
                        }
                        onClick={() => void action(() => api().resume({ runID: state.runID }))}
                      >
                        {language.t("harness.resume")}
                      </Button>
                      <Show when={Harness.supports(result().run.capabilities, Harness.Feature.fork)}>
                        <Button
                          variant="outline"
                          disabled={
                            state.busy ||
                            ["starting", "running", "waiting"].includes(result().run.state) ||
                            !result().run.nativeID
                          }
                          onClick={() =>
                            void action(async () => {
                              const run = await api().fork({ runID: state.runID })
                              if (lifetime.active) inspect(run.id)
                            })
                          }
                        >
                          {language.t("harness.fork")}
                        </Button>
                      </Show>
                      <Button
                        variant="outline"
                        disabled={state.busy || ["closed", "unknown"].includes(result().run.state)}
                        onClick={() => void action(() => api().close({ runID: state.runID }))}
                      >
                        {language.t("harness.close")}
                      </Button>
                    </div>
                  </details>
                  <Show when={result().todos?.length}>
                    <section aria-labelledby="harness-todos" class="space-y-1">
                      <h4 id="harness-todos" class="text-13-medium">
                        {language.t("harness.todos", {
                          done: result().todos?.filter((todo) => todo.status === "completed").length ?? 0,
                          total: result().todos?.length ?? 0,
                        })}
                      </h4>
                      <ol class="space-y-1">
                        <For each={result().todos}>
                          {(todo) => (
                            <li
                              class={
                                todo.status === "completed"
                                  ? "text-ink-muted line-through"
                                  : todo.status === "in_progress"
                                    ? "font-medium"
                                    : undefined
                              }
                            >
                              <span aria-hidden="true">
                                {todo.status === "completed" ? "☑ " : todo.status === "in_progress" ? "◐ " : "☐ "}
                              </span>
                              <span class="sr-only">{language.t(`harness.todo.${todo.status}`)} </span>
                              {todo.content}
                            </li>
                          )}
                        </For>
                      </ol>
                    </section>
                  </Show>
                  <details open={!navigation.mobile()}>
                    <summary class="cursor-pointer py-[var(--reddb-spatial-gap-sm)] text-body">
                      {language.t("harness.output")}
                    </summary>
                    <Show when={result().run.id} keyed>
                      {(id) => <HarnessOutput id={id} events={result().events} positions={outputPositions} />}
                    </Show>
                  </details>
                </div>
              )}
            </Show>
          </article>
        </Show>

        <div
          hidden={state.inspecting && navigation.mobile()}
          class={columns.start({ class: columns.column({ class: "@container/harness-workspace order-1" }) })}
        >
          <Tabs
            variant="line"
            value={state.view}
            onChange={(value) => setState("view", value)}
            class="!h-auto !overflow-visible"
          >
            <Tabs.List aria-label={language.t("harness.tabs.label")}>
              <Tabs.Trigger value="sessions">{language.t("executors.sessions")}</Tabs.Trigger>
              <Tabs.Trigger value="setup">{language.t("harness.tabs.setup")}</Tabs.Trigger>
            </Tabs.List>
            <Tabs.Content
              value="sessions"
              forceMount
              hidden={state.view !== "sessions"}
              class="!overflow-visible space-y-4 pt-4"
            >
              <p class="text-body text-ink-muted">{language.t("executors.description")}</p>
              <article class={appearance.root()}>
                <div class={appearance.body({ class: "flex flex-col gap-3 space-y-0" })}>
                  <h3 class="text-13-medium">Agent Command Center</h3>
                  <Show
                    when={query.data?.runs.length}
                    fallback={
                      <Show when={query.isPending || (!!query.data && !query.isError)}>
                        <p class="text-body text-ink-muted">
                          {language.t(query.isPending ? "agents.loading" : "executors.empty")}
                        </p>
                      </Show>
                    }
                  >
                    <Show
                      when={query.data?.activity?.length}
                      fallback={
                        <SearchSelect
                          label={language.t("executors.externalSessions")}
                          value={state.runID}
                          options={(query.data?.runs ?? []).map((run) => ({
                            value: run.id,
                            label: `${language.t(`harness.driver.${run.driver}`)} · ${run.directory}`,
                            description: language.t(`harness.state.${run.state}`),
                            keywords: [run.id, run.nativeID ?? ""],
                          }))}
                          onChange={inspect}
                        />
                      }
                    >
                      <CommandCenter
                        snapshot={query.data!}
                        current={state.inspecting ? state.runID : ""}
                        inspect={inspect}
                        queue={(runID, id, text) => api().prompt({ runID, id, text, delivery: "queue" })}
                        stale={query.isError || !connected()}
                        refresh={() => {
                          if (!lifetime.active) return
                          void query.refetch()
                          if (state.inspecting) void detail.refetch()
                        }}
                      />
                    </Show>
                  </Show>
                  <Show when={state.runID}>
                    <Button ref={openElement} variant="outline" onClick={() => inspect(state.runID)}>
                      {language.t("harness.showDetails")}
                    </Button>
                  </Show>
                </div>
              </article>

              <form
                class={appearance.root()}
                onSubmit={(event) => {
                  event.preventDefault()
                  void action(async () => {
                    if (state.driver === "redcode") {
                      const session = await global.ensureServerCtx(props.server).sdk.api.session.create({
                        location: { directory: directory() },
                      })
                      if (lifetime.active) navigation.session.open(session, { server: props.server })
                      return
                    }
                    const run = await api().open({
                      driver: state.driver,
                      providerInstanceID: selectedProviderID(),
                      ...(selectedMcp().length ? { mcpServers: selectedMcp() } : {}),
                      directory: directory(),
                      ...(state.model.trim() ? { model: state.model.trim() } : {}),
                      ...(state.effort ? { effort: state.effort } : {}),
                      ...(state.permissionMode !== "default" ? { permissionMode: state.permissionMode } : {}),
                      ...(state.backgroundWait ? { backgroundWait: true } : {}),
                      ...(state.delegation ? { delegation: true } : {}),
                      ...(state.computerUse && computerUseReady()
                        ? {
                            computerUse: {
                              hostID: tools.data!.host.name,
                              capabilityID: "agent-tool:computer-use" as const,
                              server: ServerConnection.key(props.server),
                            },
                          }
                        : {}),
                    })
                    if (lifetime.active) inspect(run.id)
                  })
                }}
              >
                <div class={appearance.body({ class: "grid gap-3 @md/harness-workspace:grid-cols-2 space-y-0" })}>
                  <h3 class="text-13-medium @md/harness-workspace:col-span-2">
                    {language.t(state.driver === "redcode" ? "harness.native.start" : "harness.start")}
                  </h3>
                  <label>
                    {language.t("harness.provider")}
                    <SearchSelect
                      label={language.t("harness.provider")}
                      class="mt-1 w-full"
                      value={state.driver === "redcode" ? "redcode" : selectedProviderID()}
                      options={[
                        { value: "redcode", label: language.t("harness.driver.redcode") },
                        ...(query.data?.providers ?? []).map((provider) => ({
                          value: providerID(provider),
                          label: `${language.t(`harness.executor.${provider.driver}`)} · ${provider.label ?? "Default"}`,
                          description: managedChatGPT(provider)
                            ? language.t("harness.chatgpt.managed")
                            : provider.home || provider.executable,
                        })),
                      ]}
                      onChange={(value) => {
                        if (value === "redcode") {
                          setState({ driver: value, providerInstanceID: "", model: "", customModel: false })
                          return
                        }
                        const provider = query.data?.providers.find((item) => providerID(item) === value)
                        if (provider) {
                          setState({
                            driver: provider.driver,
                            providerInstanceID: providerID(provider),
                            model: "",
                            customModel: false,
                            // Each agent offers its own permission modes.
                            permissionMode: PERMISSION_MODES[provider.driver].includes(state.permissionMode)
                              ? state.permissionMode
                              : "default",
                          })
                          if (managedChatGPT(provider) && !provider.models)
                            void action(() => api().probe({ providerInstanceID: providerID(provider) }))
                        }
                      }}
                    />
                  </label>
                  <Show when={state.driver !== "redcode"}>
                    <div>
                      <span>{language.t("harness.model")}</span>
                      <SearchSelect
                        label={language.t("harness.model")}
                        class="mt-1 w-full"
                        value={state.customModel ? "__custom_model__" : state.model}
                        options={[
                          { value: "", label: language.t("harness.model.default") },
                          ...(
                            query.data?.providers.find((provider) => providerID(provider) === selectedProviderID())
                              ?.models ?? []
                          ).map((model) => ({
                            value: model.id,
                            label: model.label,
                            description: model.recommended ? language.t("harness.model.recommended") : model.id,
                          })),
                          { value: "__custom_model__", label: language.t("harness.model.custom") },
                        ]}
                        onChange={(value) =>
                          setState({
                            customModel: value === "__custom_model__",
                            model: value === "__custom_model__" ? "" : value,
                          })
                        }
                      />
                      <Show when={state.customModel}>
                        <label class="mt-2 block">
                          {language.t("harness.model.customID")}
                          <input
                            class={input({ size: "sm", class: "mt-1 w-full" })}
                            value={state.model}
                            onInput={(event) => setState("model", event.currentTarget.value)}
                          />
                        </label>
                      </Show>
                    </div>
                  </Show>
                  <Show when={state.driver !== "redcode" && state.driver}>
                    {(driver) => (
                      <>
                        <div>
                          <span>{language.t("harness.effort")}</span>
                          <SearchSelect
                            label={language.t("harness.effort")}
                            class="mt-1 w-full"
                            value={state.effort}
                            options={[
                              { value: "", label: language.t("harness.effort.default") },
                              ...Harness.Effort.literals.map((effort) => ({
                                value: effort,
                                label: language.t(`harness.effort.${effort}`),
                              })),
                            ]}
                            onChange={(value) => setState("effort", value as Harness.Effort | "")}
                          />
                        </div>
                        <div>
                          <span>{language.t("harness.permissionMode")}</span>
                          <SearchSelect
                            label={language.t("harness.permissionMode")}
                            class="mt-1 w-full"
                            value={state.permissionMode}
                            options={PERMISSION_MODES[driver()].map((mode) => ({
                              value: mode,
                              label: language.t(
                                driver() === "codex" && (mode === "default" || mode === "auto")
                                  ? `harness.permissionMode.codex.${mode}`
                                  : `harness.permissionMode.${mode}`,
                              ),
                            }))}
                            onChange={(value) => setState("permissionMode", value as Harness.PermissionMode)}
                          />
                        </div>
                      </>
                    )}
                  </Show>
                  <Show when={state.driver === "redcode"}>
                    <p class="text-ink-muted">{language.t("harness.native.description")}</p>
                  </Show>
                  <Show when={state.driver !== "redcode"}>
                    <div class="@md/harness-workspace:col-span-2">
                      <label class="flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={state.backgroundWait}
                          disabled={state.busy}
                          onChange={(event) => setState("backgroundWait", event.currentTarget.checked)}
                        />
                        {language.t("harness.backgroundWait")}
                      </label>
                      <p class="mt-1 text-ink-muted">{language.t("harness.backgroundWaitNote")}</p>
                      <label class="mt-3 flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={state.delegation}
                          disabled={state.busy}
                          onChange={(event) => setState("delegation", event.currentTarget.checked)}
                        />
                        {language.t("harness.delegation")}
                      </label>
                      <p class="mt-1 text-ink-muted">{language.t("harness.delegationNote")}</p>
                      <label class="mt-3 flex items-center gap-2">
                        <input
                          type="checkbox"
                          checked={state.computerUse}
                          disabled={state.busy || !computerUseReady()}
                          onChange={(event) => setState("computerUse", event.currentTarget.checked)}
                        />
                        {language.t("harness.computerUse")}
                      </label>
                      <p class="mt-1 text-ink-muted">
                        {language.t(computerUseReady() ? "harness.computerUseNote" : "harness.computerUseUnavailable", {
                          host: tools.data?.host.name ?? language.t("common.unknown"),
                        })}
                      </p>
                    </div>
                  </Show>
                  <label class="@md/harness-workspace:col-span-2">
                    {language.t("harness.directory")}
                    <input
                      required
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={directory()}
                      onInput={(event) => {
                        setState("directory", event.currentTarget.value)
                        setParams({ directory: undefined })
                      }}
                    />
                  </label>
                  <Show when={acp() && directory().trim()}>
                    <div class="flex flex-col gap-2 @md/harness-workspace:col-span-2">
                      <Button
                        type="button"
                        variant="outline"
                        disabled={servers.isFetching || !connected()}
                        onClick={() => void servers.refetch()}
                      >
                        {servers.isFetching ? "Loading workspace tools…" : "Choose workspace MCP servers"}
                      </Button>
                      <Show when={servers.isError}>
                        <p role="alert">Could not load workspace MCP servers.</p>
                      </Show>
                      <Show when={servers.data}>
                        <p class="text-ink-muted">
                          The agent can start selected tools in this workspace. Private connections stay in the agent
                          profile.
                        </p>
                        <SearchSelect
                          label="Add an MCP server"
                          class="w-full"
                          value=""
                          options={[
                            { value: "", label: "Select a connected server" },
                            ...(servers.data?.data ?? [])
                              .filter(
                                (entry) =>
                                  ["connected", "pending"].includes(entry.status.status) &&
                                  !selectedMcp().includes(entry.name),
                              )
                              .map((entry) => ({
                                value: entry.name,
                                label: entry.name,
                                description: entry.status.status,
                              })),
                          ]}
                          onChange={(name) => {
                            if (name && !selectedMcp().includes(name))
                              setState({ mcpScope: scope(), mcpServers: [...selectedMcp(), name] })
                          }}
                        />
                      </Show>
                      <For each={selectedMcp()}>
                        {(name) => (
                          <Button
                            type="button"
                            variant="outline"
                            onClick={() =>
                              setState(
                                "mcpServers",
                                selectedMcp().filter((s) => s !== name),
                              )
                            }
                          >
                            Remove {name}
                          </Button>
                        )}
                      </For>
                    </div>
                  </Show>
                  <Button type="submit" disabled={state.busy || !connected() || !directory().trim()}>
                    {language.t(state.driver === "redcode" ? "harness.native.start" : "harness.start")}
                  </Button>
                </div>
              </form>
            </Tabs.Content>
            <Tabs.Content
              value="setup"
              forceMount
              hidden={state.view !== "setup"}
              class="!overflow-visible space-y-4 pt-4"
            >
              <p class="text-ink-muted">{language.t("harness.description")}</p>
              <details class={appearance.root()}>
                <summary class="cursor-pointer text-13-medium">{language.t("harness.instance.add")}</summary>
                <form
                  class="mt-3 grid gap-3 @md/harness-workspace:grid-cols-2"
                  onSubmit={(event) => {
                    event.preventDefault()
                    void action(async () => {
                      await api().configure({
                        id: state.newInstance.id.trim(),
                        driver: state.newInstance.driver,
                        label: state.newInstance.label.trim(),
                        executable: state.newInstance.executable.trim(),
                        ...(state.newInstance.home.trim() ? { home: state.newInstance.home.trim() } : {}),
                        idleTimeoutMs: Number(state.newInstance.idleTimeoutSeconds) * 1000,
                      })
                      if (lifetime.active)
                        setState("newInstance", {
                          driver: "codex",
                          id: "",
                          label: "",
                          executable: "codex",
                          home: "",
                          idleTimeoutSeconds: "60",
                        })
                    })
                  }}
                >
                  <label>
                    {language.t("harness.instance.driver")}
                    <select
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={state.newInstance.driver}
                      onChange={(event) => {
                        const raw = event.currentTarget.value
                        const driver: Harness.Driver =
                          raw === "claude"
                            ? "claude"
                            : raw === "antigravity"
                              ? "antigravity"
                              : raw === "acp"
                                ? "acp"
                                : "codex"
                        setState("newInstance", {
                          driver,
                          executable: driver === "acp" ? "" : driver === "antigravity" ? "agy" : driver,
                        })
                      }}
                    >
                      <option value="codex">{language.t("harness.executor.codex")}</option>
                      <option value="claude">{language.t("harness.executor.claude")}</option>
                      <option value="antigravity">{language.t("harness.executor.antigravity")}</option>
                      <option value="acp">{language.t("harness.executor.acp")}</option>
                    </select>
                  </label>
                  <label>
                    {language.t("harness.instance.label")}
                    <input
                      required
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={state.newInstance.label}
                      onInput={(event) => setState("newInstance", "label", event.currentTarget.value)}
                    />
                  </label>
                  <label>
                    {language.t("harness.instance.id")}
                    <input
                      required
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={state.newInstance.id}
                      placeholder="codex-work"
                      onInput={(event) => setState("newInstance", "id", event.currentTarget.value)}
                    />
                  </label>
                  <label>
                    {language.t("harness.executable")}
                    <input
                      required
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={state.newInstance.executable}
                      onInput={(event) => setState("newInstance", "executable", event.currentTarget.value)}
                    />
                  </label>
                  <label class="@md/harness-workspace:col-span-2">
                    {language.t("harness.instanceHome")}
                    <input
                      class={input({ size: "sm", class: "mt-1 w-full" })}
                      value={state.newInstance.home}
                      placeholder={language.t("harness.instanceHomeDefault")}
                      onInput={(event) => setState("newInstance", "home", event.currentTarget.value)}
                    />
                  </label>
                  <Show when={state.newInstance.driver === "codex"}>
                    <label>
                      {language.t("harness.instance.idleTimeout")}
                      <input
                        type="number"
                        min="0"
                        step="1"
                        class={input({ size: "sm", class: "mt-1 w-full" })}
                        value={state.newInstance.idleTimeoutSeconds}
                        onInput={(event) => setState("newInstance", "idleTimeoutSeconds", event.currentTarget.value)}
                      />
                      <span class="mt-1 block text-caption text-ink-muted">
                        {language.t("harness.instance.idleTimeoutNote")}
                      </span>
                    </label>
                  </Show>
                  <Button
                    type="submit"
                    disabled={
                      state.busy ||
                      !state.newInstance.id.trim() ||
                      !state.newInstance.label.trim() ||
                      !state.newInstance.executable.trim()
                    }
                  >
                    {language.t("harness.instance.create")}
                  </Button>
                </form>
              </details>
              <div class="grid gap-4 @2xl/harness-workspace:grid-cols-2">
                <Key each={query.data?.providers} by={(item) => providerID(item)}>
                  {(provider) => (
                    <article class={appearance.root()} aria-label={language.t(`harness.executor.${provider().driver}`)}>
                      <div class={appearance.body({ class: "flex flex-col gap-3 space-y-0" })}>
                        <h3 class="text-13-medium">
                          {language.t(`harness.executor.${provider().driver}`)} · {provider().label ?? "Default"}
                        </h3>
                        <Show
                          when={!managedChatGPT(provider())}
                          fallback={<p class="text-caption text-ink-muted">{language.t("harness.chatgpt.managed")}</p>}
                        >
                          <p class="text-caption text-ink-muted">
                            {providerID(provider())}
                            <Show when={provider().credentialRevision !== undefined}>
                              {" · "}
                              {language.t("harness.instance.credentialRevision", {
                                revision: provider().credentialRevision ?? 0,
                              })}
                            </Show>
                          </p>
                        </Show>
                        <div class="flex flex-wrap items-center gap-2">
                          <span class={badge({ tone: provider().installed ? "success" : "warning", variant: "tinted" })}>
                            {language.t(provider().installed ? "harness.installed" : "harness.notInstalled")}
                          </span>
                          <span class="text-caption text-ink-muted">
                            {provider().version || language.t("harness.notChecked")}
                          </span>
                        </div>
                        <Show when={provider().authenticated !== undefined}>
                          <p>{language.t(provider().authenticated ? "harness.signedIn" : "harness.signedOut")}</p>
                        </Show>
                        <Show when={!managedChatGPT(provider()) && provider().account}>
                          {(account) => (
                            <p class="text-ink-muted">
                              {account().method === "api_key"
                                ? language.t("harness.account.apiKey")
                                : account().method === "claude.ai"
                                  ? account().plan
                                    ? language.t("harness.account.subscriptionPlan", { plan: account().plan! })
                                    : language.t("harness.account.subscription")
                                  : language.t("harness.account.other", { method: account().method })}
                            </p>
                          )}
                        </Show>
                        <Key each={provider().limits ?? []} by={(item) => JSON.stringify([item.window, item.model])}>
                          {(limit) => (
                            <Button
                              variant="ghost"
                              class="!h-auto w-full min-w-0 !justify-between gap-2 !whitespace-normal py-2 text-start"
                              onClick={() => props.openLimit(limitTarget(provider(), limit()))}
                            >
                              <span class="flex min-w-0 flex-col items-start">
                                <span>{limitName(limit())} · {Math.round(Math.max(0, Math.min(limit().used, 100)))}% used</span>
                                <span class="text-caption text-ink-muted">{limitReset(limit().resetsAt)}</span>
                              </span>
                              <Icon name="chevron-right" />
                            </Button>
                          )}
                        </Key>
                        <Show when={provider().driver === "claude" && provider().installed}>
                          <Show when={!provider().authenticated}>
                            <p>
                              {language.t("harness.claudeSignIn", {
                                command: `${provider().executable} auth login`,
                              })}
                            </p>
                          </Show>
                          <Show when={provider().home}>
                            {(home) => (
                              <p class="text-ink-muted">{language.t("harness.claudeConfigDir", { path: home() })}</p>
                            )}
                          </Show>
                        </Show>
                        <Show when={provider().detail}>
                          <p role="status" class="text-ink-muted">
                            {provider().detail}
                          </p>
                        </Show>
                        <Show when={!managedChatGPT(provider())}>
                          <label>
                            {language.t("harness.executable")}
                            <input
                              class={input({ size: "sm", class: "mt-1 w-full" })}
                              value={state.executable[providerID(provider())] || provider().executable}
                              onInput={(event) =>
                                setState("executable", providerID(provider()), event.currentTarget.value)
                              }
                            />
                          </label>
                          <Show when={provider().driver === "codex"}>
                            <label>
                              {language.t("harness.instance.idleTimeout")}
                              <input
                                type="number"
                                min="0"
                                step="1"
                                class={input({ size: "sm", class: "mt-1 w-full" })}
                                value={
                                  state.idleTimeoutSeconds[providerID(provider())] ??
                                  String((provider().idleTimeoutMs ?? 60_000) / 1000)
                                }
                                onInput={(event) =>
                                  setState("idleTimeoutSeconds", providerID(provider()), event.currentTarget.value)
                                }
                              />
                              <span class="mt-1 block text-caption text-ink-muted">
                                {language.t("harness.instance.idleTimeoutNote")}
                              </span>
                            </label>
                          </Show>
                          <label>
                            {language.t("harness.instanceHome")}
                            <input
                              class={input({ size: "sm", class: "mt-1 w-full" })}
                              value={state.home[providerID(provider())] ?? provider().home ?? ""}
                              placeholder={language.t("harness.instanceHomeDefault")}
                              onInput={(event) => setState("home", providerID(provider()), event.currentTarget.value)}
                            />
                          </label>
                          <label>
                            {language.t("harness.instance.environment")}
                            <textarea
                              class={textarea({ class: "mt-1 w-full font-mono" })}
                              rows={3}
                              spellcheck={false}
                              placeholder="NAME=value"
                              value={state.environment[providerID(provider())] ?? environmentText(provider().environment)}
                              onInput={(event) =>
                                setState("environment", providerID(provider()), event.currentTarget.value)
                              }
                            />
                            <span class="mt-1 block text-caption text-ink-muted">
                              {language.t("harness.instance.environmentNote")}
                            </span>
                          </label>
                          <label>
                            {language.t("harness.instance.arguments")}
                            <textarea
                              class={textarea({ class: "mt-1 w-full font-mono" })}
                              rows={2}
                              spellcheck={false}
                              value={state.arguments[providerID(provider())] ?? (provider().arguments ?? []).join("\n")}
                              onInput={(event) =>
                                setState("arguments", providerID(provider()), event.currentTarget.value)
                              }
                            />
                            <span class="mt-1 block text-caption text-ink-muted">
                              {language.t("harness.instance.argumentsNote")}
                            </span>
                          </label>
                        </Show>
                        <div class="flex flex-wrap gap-2">
                          <Show when={!managedChatGPT(provider())}>
                            <Button
                              variant="outline"
                              disabled={state.busy}
                              onClick={() =>
                                void action(() =>
                                  api().configure({
                                    id: provider().id,
                                    driver: provider().driver,
                                    label: provider().label,
                                    executable: state.executable[providerID(provider())] || provider().executable,
                                    ...((state.home[providerID(provider())] ?? provider().home)?.trim()
                                      ? { home: (state.home[providerID(provider())] ?? provider().home)!.trim() }
                                      : {}),
                                    idleTimeoutMs:
                                      Number(
                                        state.idleTimeoutSeconds[providerID(provider())] ??
                                          (provider().idleTimeoutMs ?? 60_000) / 1000,
                                      ) * 1000,
                                    environment: parseEnvironment(
                                      state.environment[providerID(provider())] ?? environmentText(provider().environment),
                                    ),
                                    arguments: lines(
                                      state.arguments[providerID(provider())] ?? (provider().arguments ?? []).join("\n"),
                                    ),
                                  }),
                                )
                              }
                            >
                              {language.t("harness.saveAndCheck")}
                            </Button>
                          </Show>
                          <Button
                            variant="outline"
                            disabled={state.busy}
                            onClick={() => void action(() => api().probe({ providerInstanceID: providerID(provider()) }))}
                          >
                            {language.t("harness.check")}
                          </Button>
                          <Show when={!provider().installed && provider().driver !== "acp"}>
                            <Button
                              variant="outline"
                              disabled={state.busy}
                              onClick={() => void action(() => api().install({ driver: provider().driver }))}
                            >
                              {provider().driver === "antigravity"
                                ? language.t("harness.install.antigravity")
                                : language.t("harness.install")}
                            </Button>
                          </Show>
                          <Show
                            when={
                              provider().driver !== "claude" && provider().driver !== "acp" && !managedChatGPT(provider())
                            }
                          >
                            <Button
                              variant="outline"
                              disabled={state.busy || !provider().installed}
                              onClick={() =>
                                void action(async () => {
                                  await api().login({ providerInstanceID: providerID(provider()) })
                                  if (lifetime.active) {
                                    setState("login", providerID(provider()))
                                    void login.refetch()
                                  }
                                })
                              }
                            >
                              {language.t("harness.signIn")}
                            </Button>
                          </Show>
                        </div>
                      </div>
                    </article>
                  )}
                </Key>
              </div>
              <details class="text-body text-ink-muted">
                <summary class="cursor-pointer py-2">{language.t("harness.setupDetails")}</summary>
                <p>{language.t("harness.installNote")}</p>
              </details>
              <Show when={login.data}>
                {(result) => (
                  <article class={appearance.root()}>
                    <div class={appearance.body({ class: "flex flex-col gap-2 space-y-0" })}>
                      <p>{language.t(`harness.login.${result().state}`)}</p>
                      <Show when={result().code}>
                        <code>{result().code}</code>
                      </Show>
                      <Show when={result().url}>
                        {(url) => (
                          <a class="text-ink-link underline" href={url()} target="_blank" rel="noopener noreferrer">
                            {language.t("harness.openSignIn")}
                          </a>
                        )}
                      </Show>
                      <Show when={result().detail}>
                        <p role="status">{result().detail}</p>
                      </Show>
                      <p class="text-ink-muted">{language.t("harness.remoteLogin")}</p>
                      <Show when={result().state === "pending"}>
                        <Button
                          variant="outline"
                          disabled={state.busy}
                          onClick={() =>
                            void action(async () => {
                              await api().cancelLogin({
                                providerInstanceID: result().providerInstanceID || `${result().driver}-default`,
                              })
                              if (lifetime.active) void login.refetch()
                            })
                          }
                        >
                          {language.t("harness.cancelSignIn")}
                        </Button>
                      </Show>
                    </div>
                  </article>
                )}
              </Show>
            </Tabs.Content>
          </Tabs>
        </div>
      </div>
    </div>
  )
}

// A saved offset means the reader scrolled up. Otherwise keep following the end of the log.
function HarnessOutput(props: { events: readonly Harness.Event[]; positions: Map<string, number>; id: string }) {
  const language = useLanguage()
  let log!: HTMLDivElement
  let content!: HTMLDivElement
  const tree = createMemo(() => {
    // Build the tool ancestry once per update. Missing parents remain visible as roots.
    const ids = new Set(props.events.map((event) => event.tool?.id))
    const children = new Map<string, Harness.Event[]>()
    const roots: Harness.Event[] = []
    for (const event of props.events) {
      const parent = event.tool?.parent
      if (!parent || !ids.has(parent)) {
        roots.push(event)
        continue
      }
      const items = children.get(parent)
      if (items) items.push(event)
      else children.set(parent, [event])
    }
    return { roots, children }
  })
  onMount(() => {
    const restore = () => {
      if (!log.clientHeight) return
      log.scrollTop = props.positions.get(props.id) ?? log.scrollHeight
    }
    const resize = new ResizeObserver(restore)
    resize.observe(content)
    resize.observe(log)
    restore()
    onCleanup(() => resize.disconnect())
  })
  return (
    <div
      ref={log}
      role="log"
      tabIndex={0}
      aria-label={language.t("harness.output")}
      class="max-h-96 overflow-auto rounded border border-v2-border-base p-3"
      onScroll={() => {
        if (!log.clientHeight) return
        if (log.scrollHeight - log.scrollTop - log.clientHeight < 24) props.positions.delete(props.id)
        else props.positions.set(props.id, log.scrollTop)
      }}
    >
      <div ref={content}>
        <Key each={tree().roots} by="cursor">
          {(event) => (
            <Show
              when={event().tool}
              fallback={
                <span
                  class={
                    event().kind === "input"
                      ? "my-2 block whitespace-pre-wrap break-words border-l-2 border-v2-border-base pl-2 font-medium first:mt-0"
                      : event().kind === "text"
                        ? "whitespace-pre-wrap break-words"
                        : event().kind === "reasoning"
                          ? "block whitespace-pre-wrap break-words italic text-ink-muted"
                          : "block text-ink-muted"
                  }
                >
                  {event().kind === "input"
                    ? event()
                        .text.split("\n")
                        .map((line) => (line === "[image]" ? language.t("harness.imageMarker") : line))
                        .join("\n")
                    : event().text}
                </span>
              }
            >
              <ToolCall event={event()} childrenByID={tree().children} />
            </Show>
          )}
        </Key>
      </div>
    </div>
  )
}

function ToolCall(props: { event: Harness.Event; childrenByID: Map<string, Harness.Event[]> }) {
  const language = useLanguage()
  const status = () => props.event.tool?.status ?? "running"
  const calls = () => props.childrenByID.get(props.event.tool?.id ?? "") ?? []
  return (
    <details class="my-1 block">
      <summary class="flex cursor-pointer items-center gap-2 text-ink-muted">
        <span
          class={badge({
            tone:
              status() === "succeeded"
                ? "success"
                : status() === "failed"
                  ? "danger"
                  : status() === "stopped"
                    ? "warning"
                    : "neutral",
            variant: "tinted",
          })}
        >
          {language.t(`harness.tool.${status()}`)}
        </span>
        <span class="min-w-0 break-words">{props.event.text}</span>
      </summary>
      <Show when={calls().length}>
        <div class="ml-2 border-l border-v2-border-base pl-3">
          <Key each={calls()} by="cursor">
            {(call) => <ToolCall event={call()} childrenByID={props.childrenByID} />}
          </Key>
        </div>
      </Show>
      <Show when={props.event.tool?.output}>
        <pre class="mt-1 max-h-48 overflow-auto whitespace-pre-wrap break-words rounded border border-v2-border-base p-2 text-caption">
          {props.event.tool?.output}
        </pre>
      </Show>
      <Show when={props.event.tool?.diff}>
        {(diff) => (
          <pre class="mt-1 max-h-72 overflow-auto whitespace-pre-wrap break-words rounded border border-v2-border-base p-2 text-caption">
            <span class="sr-only">{language.t("harness.tool.diff")}</span>
            <For each={diff().split("\n")}>
              {(line) => (
                <span
                  class={
                    line.startsWith("@@")
                      ? "block text-ink-muted"
                      : line.startsWith("+") && !line.startsWith("+++")
                        ? "block text-text-diff-add-base"
                        : line.startsWith("-") && !line.startsWith("---")
                          ? "block text-text-diff-delete-base"
                          : "block"
                  }
                >
                  {line || " "}
                </span>
              )}
            </For>
          </pre>
        )}
      </Show>
    </details>
  )
}

// Codex has no plan mode, and its workspace sandbox already accepts edits.
const PERMISSION_MODES: Record<Harness.Driver, readonly Harness.PermissionMode[]> = {
  acp: ["default", "plan"],
  antigravity: ["default", "plan", "auto", "bypassPermissions"],
  claude: Harness.PermissionMode.literals,
  codex: ["default", "auto", "bypassPermissions"],
}

// An instance's variables edit as one NAME=value per line; the server rejects invalid or credential names.
function environmentText(environment: Readonly<Record<string, string>> | undefined) {
  return Object.entries(environment ?? {})
    .map(([name, value]) => `${name}=${value}`)
    .join("\n")
}

function parseEnvironment(text: string) {
  return Object.fromEntries(
    lines(text).map((line) => {
      const separator = line.indexOf("=")
      return separator < 0 ? [line, ""] : [line.slice(0, separator).trim(), line.slice(separator + 1)]
    }),
  )
}

function lines(text: string) {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
}

const IMAGE_TYPES = Harness.Image.fields.mediaType.literals
// The server accepts this many images per instruction, each within this much base64.
const MAX_IMAGES = 10
const MAX_IMAGE_BASE64 = 5 * 1024 * 1024
// Claude Code downsizes larger images before sending them, so a smaller copy loses nothing.
const MAX_IMAGE_EDGE = 2000

async function harnessImage(file: File, originalResolution: boolean) {
  const mediaType = IMAGE_TYPES.find((type) => type === file.type)
  if (!mediaType) return undefined
  const fits = Math.ceil(file.size / 3) * 4 <= MAX_IMAGE_BASE64
  if (originalResolution && !fits) return undefined
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(1, MAX_IMAGE_EDGE / Math.max(bitmap.width, bitmap.height))
  if ((originalResolution || scale === 1) && fits) {
    bitmap.close()
    return { mediaType, data: await base64(file) }
  }
  const canvas = document.createElement("canvas")
  canvas.width = Math.max(1, Math.round(bitmap.width * scale))
  canvas.height = Math.max(1, Math.round(bitmap.height * scale))
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  // A redrawn GIF keeps only its first frame, so it is stored as a PNG.
  const resized = mediaType === "image/gif" ? "image/png" : mediaType
  const copy = { mediaType: resized, data: await base64(await encode(canvas, resized)) }
  if (copy.data.length <= MAX_IMAGE_BASE64) return copy
  const jpeg = { mediaType: "image/jpeg" as const, data: await base64(await encode(canvas, "image/jpeg", 0.85)) }
  return jpeg.data.length <= MAX_IMAGE_BASE64 ? jpeg : undefined
}

function encode(canvas: HTMLCanvasElement, type: string, quality?: number) {
  return new Promise<Blob>((resolve, reject) =>
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error(type))), type, quality),
  )
}

function base64(blob: Blob) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.addEventListener("error", () => reject(reader.error))
    reader.addEventListener("load", () => {
      const value = typeof reader.result === "string" ? reader.result : ""
      resolve(value.slice(value.indexOf(",") + 1))
    })
    reader.readAsDataURL(blob)
  })
}
