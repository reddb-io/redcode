import { createMemo, For, onCleanup, Show } from "solid-js"
import { createStore } from "solid-js/store"
import { card } from "@reddb-io/design-system/base/recipes"
import type {
  ServerCreatorPluginCreatorPluginCandidatesOutput,
  ServerCreatorPluginCreatorPluginInstallOutput,
  ServerCreatorPluginCreatorPluginReviewOutput,
} from "@opencode/client/promise"
import type { LocationRef } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { RemoveDialog } from "./remove-dialog"
import { PublishedSource } from "./source-picker"
import { ReactView } from "@opencode/ui/react-view"
import { CreatorInput } from "./input.react"
import { createKeyed, createLatest, useExtension, type ServerRef, type SessionRef } from "../sdk"
import type definition from "./index"
import { colors, PresentationSettings, usePresentation } from "./presentation"
import { Icon } from "@opencode/ui/icon"
import { IconButton } from "@opencode/ui/icon-button"
import { Tooltip } from "@opencode/ui/tooltip"
import TryPlugin from "./try-plugin"

type PluginInfo = ServerCreatorPluginCreatorPluginInstallOutput["data"]
export function OpenPlugin(props: {
  item: PluginInfo
  server: ServerRef
  location: LocationRef
  close?: () => void
  shortcut?: boolean
}) {
  const ctx = useExtension<typeof definition>()
  const prefs = usePresentation(
    () => props.server,
    () => props.item,
  ).value
  const current = () => {
    const session = ctx.sessions.current()
    if (
      session?.server.client === props.server.client &&
      session.location?.directory === props.location.directory &&
      session.location.workspaceID === props.location.workspaceID
    )
      return session
  }
  const label = () => ctx.t("plugins.panel.open", { title: props.item.panel?.title ?? props.item.name })
  const open = () => {
    const session = current()
    const panel = props.item.panel
    if (!session || !panel) return
    const key = ctx.id + ":" + props.item.id + "/" + encodeURIComponent(panel.title)
    const placement = prefs().placement
    const surface = ctx.stores.foreground(session)
    if (placement === "right" && !ctx.layout.narrow()) {
      surface.set({})
      ctx.layout.open(key, session)
    } else {
      if (ctx.layout.state(key, session) !== "closed") ctx.layout.close(key, session)
      surface.set({
        panel: { id: props.item.id, title: panel.title, placement: placement === "right" ? "center" : placement },
      })
    }
    props.close?.()
  }
  const mode = () => (props.shortcut ? prefs().shortcut : "text")
  const style = () => ({ color: props.shortcut ? colors[prefs().color] : undefined })
  return (
    <Show when={props.item.enabled && current() && props.item.panel && mode() !== "hidden"}>
      <Show
        when={mode() === "icon"}
        fallback={
          <Button
            variant="outline"
            size="small"
            style={style()}
            icon={mode() === "both" ? prefs().icon : undefined}
            onClick={open}
          >
            {label()}
          </Button>
        }
      >
        <Tooltip value={label()}>
          <IconButton
            variant="ghost"
            style={style()}
            aria-label={label()}
            onClick={open}
            icon={<Icon name={prefs().icon} size="small" />}
          />
        </Tooltip>
      </Show>
    </Show>
  )
}
export type PublishedPlugin = ServerCreatorPluginCreatorPluginCandidatesOutput["data"][number]

export default function Plugins(props: { server?: ServerRef; location?: LocationRef; session?: SessionRef }) {
  const ctx = useExtension<typeof definition>()
  const scope = createMemo(
    () =>
      props.server?.connected && props.location
        ? { server: props.server, client: props.server.client, location: props.location }
        : undefined,
    undefined,
    {
      equals: (a, b) =>
        a?.client === b?.client &&
        a?.location.directory === b?.location.directory &&
        a?.location.workspaceID === b?.location.workspaceID,
    },
  )
  return (
    <section data-slot="creator-plugins" class="my-3 rounded-lg border border-elevation-base-border">
      <div class="border-b border-elevation-base-border px-3 py-2">
        <h3 class="text-13-medium text-foreground">{ctx.t("plugins.title")}</h3>
        <p class="mt-1 text-12-regular text-ink-muted">{ctx.t("plugins.description")}</p>
      </div>
      <Show when={props.location} fallback={<p class="p-3 text-12-regular text-ink-muted">{ctx.t("plugins.scope")}</p>}>
        <Show
          when={scope()}
          keyed
          fallback={
            <p role="status" class="p-3 text-12-regular text-ink-muted">
              {ctx.t("server.unavailable")}
            </p>
          }
        >
          {(input) => <Library server={input.server} location={input.location} session={props.session} />}
        </Show>
      </Show>
    </section>
  )
}

function Library(props: { server: ServerRef; location: LocationRef; session?: SessionRef }) {
  const ctx = useExtension<typeof definition>()
  const api = () => props.server.client["server.creatorPlugin"].creator.plugin
  const controller = new AbortController()
  onCleanup(() => controller.abort())
  const [state, setState] = createStore({
    refresh: 0,
    search: "",
    pending: "",
    checking: false,
    error: "",
    installing: false,
  })
  const refresh = () => setState("refresh", (value) => value + 1)
  const inventory = createLatest(
    () => state.refresh,
    (_, signal) => api().list({ location: props.location }, { signal }),
  )
  const filtered = createMemo(() =>
    (inventory.latest?.data ?? []).filter((item) =>
      `${item.name} ${item.packageName}`.toLocaleLowerCase().includes(state.search.toLocaleLowerCase()),
    ),
  )
  createKeyed(
    () => props.server.data,
    (data) => {
      const update = (event: { location?: LocationRef }) => {
        if (
          event.location?.directory === props.location.directory &&
          event.location.workspaceID === props.location.workspaceID
        )
          refresh()
      }
      onCleanup(data.on("creator.plugin.updated", update))
      onCleanup(data.on("plugin.updated", update))
    },
  )
  const perform = (id: string, task: (signal: AbortSignal) => Promise<unknown>, checking = false) => {
    if (state.pending || controller.signal.aborted) return
    setState({ pending: id, checking, error: "" })
    void task(controller.signal)
      .then(() => {
        if (!controller.signal.aborted) refresh()
      })
      .catch((error: unknown) => {
        if (!controller.signal.aborted) {
          setState("error", message(error))
          refresh()
        }
      })
      .finally(() => {
        if (!controller.signal.aborted) setState({ pending: "", checking: false })
      })
  }
  const remove = (item: PluginInfo) =>
    ctx.dialogs.open((dialog) => (
      <RemoveDialog
        title={ctx.t("plugins.remove.title", { name: item.name })}
        description={ctx.t("plugins.remove.description")}
        confirmLabel={ctx.t("plugins.remove")}
        close={dialog.close}
        confirm={() =>
          perform(item.id, (signal) =>
            api().remove({ pluginID: item.id, expectedVersion: item.version, location: props.location }, { signal }),
          )
        }
      />
    ))
  return (
    <div class="space-y-3 p-3">
      <div class="flex items-center justify-between gap-2">
        <span class="min-w-0 truncate text-11-regular text-ink-muted" title={props.location.directory}>
          {ctx.t("plugins.host", { server: props.server.name, directory: props.location.directory })}
        </span>
        <div class="flex shrink-0 gap-1">
          <Button variant="ghost" onClick={refresh} disabled={inventory.loading}>
            {ctx.t("plugins.refresh")}
          </Button>
          <Button
            variant="outline"
            disabled={state.installing || !!state.pending || !!inventory.error}
            onClick={() => setState("installing", true)}
          >
            {ctx.t("plugins.install")}
          </Button>
        </div>
      </div>
      <Show when={state.error || inventory.error}>
        <p role="alert" class="break-words text-12-regular text-text-danger-base">
          {state.error || `${ctx.t("plugins.unavailable")} ${message(inventory.error)}`}
        </p>
      </Show>
      <Show when={state.installing}>
        <Installer
          server={props.server}
          location={props.location}
          close={() => {
            setState("installing", false)
            refresh()
          }}
        />
      </Show>
      <Show when={inventory.loading && !inventory.latest}>
        <p role="status" class="text-12-regular text-ink-muted">
          {ctx.t("plugins.loading")}
        </p>
      </Show>
      <Show
        when={inventory.latest?.data.length}
        fallback={
          <Show when={!inventory.loading && !inventory.error}>
            <p class="text-12-regular text-ink-muted">{ctx.t("plugins.empty")}</p>
          </Show>
        }
      >
        <ReactView
          component={CreatorInput}
          props={{
            label: ctx.t("plugins.search"),
            type: "search",
            hideLabel: true,
            placeholder: ctx.t("plugins.search"),
            value: state.search,
            onChange: (value) => setState("search", value),
          }}
        />
        <Show when={!filtered().length}>
          <p class="text-12-regular text-ink-muted">{ctx.t("search.empty")}</p>
        </Show>
        <For each={filtered()}>
          {(item) => (
            <article class={`${card({ padding: "sm" }).root()} px-3 py-2`}>
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="min-w-0 flex-1">
                  <p class="truncate text-13-medium text-foreground">{item.name}</p>
                  <p class="truncate font-mono text-11-regular text-ink-muted">
                    {item.packageName}@{item.packageVersion}
                  </p>
                </div>
                <span role="status" class="rounded bg-elevation-raised-surface px-2 py-1 text-11-medium text-ink-muted">
                  {ctx.t(`plugins.state.${item.runtime}`)}
                </span>
                <Button
                  variant="ghost"
                  disabled={!!state.pending || item.enabled}
                  onClick={() =>
                    perform(
                      item.id,
                      (signal) =>
                        api().test(
                          { pluginID: item.id, expectedVersion: item.version, location: props.location },
                          { signal },
                        ),
                      true,
                    )
                  }
                >
                  {ctx.t(state.pending === item.id && state.checking ? "plugins.working" : "plugins.test")}
                </Button>
                <Button
                  variant="outline"
                  disabled={!!state.pending || (!item.enabled && !item.report?.passed)}
                  onClick={() =>
                    perform(item.id, (signal) =>
                      api().control(
                        {
                          pluginID: item.id,
                          expectedVersion: item.version,
                          enabled: !item.enabled,
                          location: props.location,
                        },
                        { signal },
                      ),
                    )
                  }
                >
                  {ctx.t(item.enabled ? "plugins.disable" : "plugins.activate")}
                </Button>
                <Button variant="ghost" disabled={!!state.pending} onClick={() => remove(item)}>
                  {ctx.t("plugins.remove")}
                </Button>
                <Show when={item.runtime === "active"}>
                  <OpenPlugin item={item} server={props.server} location={props.location} />
                </Show>
                <span class="text-11-regular text-ink-muted">
                  {ctx.t(item.scope === "server" ? "plugins.scope.server" : "plugins.scope.project")}
                </span>
                <Show when={props.session && item.runtime === "active" && item.report?.tools.length}>
                  <Button
                    variant="ghost"
                    disabled={!!state.pending}
                    onClick={() => {
                      const session = props.session
                      if (!session) return
                      ctx.dialogs.open((dialog) => (
                        <TryPlugin
                          session={session}
                          name={item.name}
                          tools={item.report?.tools ?? []}
                          close={() => dialog.close()}
                        />
                      ))
                    }}
                  >
                    {ctx.t("plugins.try")}
                  </Button>
                </Show>
              </div>
              <Show when={item.panel}>
                <PresentationSettings server={props.server} item={item} />
              </Show>
              <p class="mt-1 truncate font-mono text-11-regular text-ink-muted" title={item.revision}>
                {ctx.t("plugins.origin", { revision: item.revision, entry: item.entry })}
              </p>
              <Show when={item.error}>
                <p role="alert" class="mt-2 break-words text-12-regular text-text-danger-base">
                  {item.error}
                </p>
              </Show>
              <Show when={state.checking && state.pending === item.id}>
                <p role="status" class="mt-2 text-12-regular text-ink-muted">
                  {ctx.t("plugins.checking", { server: props.server.name })}
                </p>
              </Show>
              <Show when={!(state.checking && state.pending === item.id) && item.report}>
                {(report) => (
                  <details open={!report().passed} class="mt-2 text-12-regular text-ink-muted">
                    <summary class="cursor-pointer">
                      {ctx.t(report().passed ? "plugins.test.passed" : "plugins.test.failed")}
                    </summary>
                    <pre class="mt-1 whitespace-pre-wrap break-words font-mono text-11-regular">{report().message}</pre>
                    <Show when={report().tools.length}>
                      <p class="mt-1">{ctx.t("plugins.tools", { tools: report().tools.join(", ") })}</p>
                    </Show>
                  </details>
                )}
              </Show>
            </article>
          )}
        </For>
      </Show>
    </div>
  )
}

export function Installer(props: {
  openPlugins?: () => void
  server: ServerRef
  location: LocationRef
  close: () => void
  source?: PublishedPlugin
}) {
  const ctx = useExtension<typeof definition>()
  const api = () => props.server.client["server.creatorPlugin"].creator.plugin
  const controller = new AbortController()
  onCleanup(() => controller.abort())
  const [state, setState] = createStore({
    selected: "",
    scope: "project" as "project" | "server",
    refresh: 0,
    pending: false,
    checking: false,
    error: "",
    review: undefined as ServerCreatorPluginCreatorPluginReviewOutput["data"] | undefined,
    installed: undefined as PluginInfo | undefined,
  })
  const candidates = createLatest(
    () => (props.source ? undefined : state.refresh),
    (_, signal) => api().candidates({ location: props.location }, { signal }),
  )
  const direct = createLatest(
    () => props.source && { source: props.source, refresh: state.refresh },
    async ({ source }, signal) => {
      const request = { sessionID: source.sessionID, designID: source.designID, revision: source.revision }
      const [review, inventory] = await Promise.all([
        api().review({ ...request, location: props.location }, { signal }),
        api().list({ location: props.location }, { signal }),
      ])
      return {
        review: review.data,
        installed: inventory.data.find(
          (item) =>
            item.sessionID === request.sessionID &&
            item.designID === request.designID &&
            item.revision === request.revision,
        ),
      }
    },
  )
  const reviewed = () => (props.source ? direct.latest?.review : state.review)
  const installed = () => state.installed ?? direct.latest?.installed
  // A completed generation can publish a package while this installer is already open.
  createKeyed(
    () => (props.source ? undefined : props.server.data),
    (data) =>
      onCleanup(
        data.on("session.execution.succeeded", (event) => {
          if (
            !event.location ||
            (event.location.directory === props.location.directory &&
              event.location.workspaceID === props.location.workspaceID)
          )
            setState("refresh", (value) => value + 1)
        }),
      ),
  )
  const selected = () => candidates.latest?.data.find((item) => item.designID === state.selected)
  const perform = (task: () => Promise<void>) => {
    if (state.pending || controller.signal.aborted) return
    setState({ pending: true, error: "" })
    void task()
      .catch((error: unknown) => {
        if (!controller.signal.aborted) setState("error", message(error))
      })
      .finally(() => {
        if (!controller.signal.aborted) setState({ pending: false, checking: false })
      })
  }
  const review = () =>
    perform(async () => {
      const item = selected()
      if (!item) return
      const result = await api().review({ ...item, location: props.location }, { signal: controller.signal })
      if (!controller.signal.aborted) setState("review", result.data)
    })
  const install = (runTest = false) =>
    perform(async () => {
      const item = reviewed()
      if (!item) return
      const { sessionID, designID, revision } = item
      const result = await api().install(
        {
          sessionID,
          designID,
          revision,
          ...(state.scope === "server" ? { scope: state.scope } : {}),
          location: props.location,
        },
        { signal: controller.signal },
      )
      if (controller.signal.aborted) return
      setState("installed", result.data)
      if (!runTest || result.data.enabled) return
      await check(result.data)
    })
  const check = async (item: PluginInfo) => {
    setState("checking", true)
    const result = await api().test(
      { pluginID: item.id, expectedVersion: item.version, location: props.location },
      { signal: controller.signal },
    )
    if (!controller.signal.aborted) setState("installed", result.data)
  }
  const test = () => {
    const item = installed()
    if (item) perform(() => check(item))
  }
  const activate = () =>
    perform(async () => {
      const item = installed()
      if (!item?.report?.passed || item.enabled) return
      const result = await api().control(
        { pluginID: item.id, expectedVersion: item.version, enabled: true, location: props.location },
        { signal: controller.signal },
      )
      if (controller.signal.aborted) return
      if (props.source || result.data.panel) setState("installed", result.data)
      else props.close()
    })
  return (
    <div
      data-slot="creator-plugin-installer"
      class={`${card({ padding: "sm" }).root()} space-y-3 p-3`}
    >
      <p class="text-13-medium text-foreground">
        {ctx.t(
          installed()?.enabled
            ? "plugins.delivery.enabled"
            : installed()
              ? "plugins.step.test"
              : props.source || reviewed()
                ? "plugins.step.review"
                : "plugins.step.choose",
        )}
      </p>
      <Show when={!props.source && !reviewed()}>
        <PublishedSource
          label={ctx.t("plugins.source")}
          options={(candidates.latest?.data ?? []).map((item) => ({
            value: item.designID,
            label: item.name,
            description: item.revision,
          }))}
          value={state.selected}
          onChange={(value) => setState("selected", value)}
          disabled={state.pending}
        />
        <Show when={!candidates.loading && !candidates.error && !candidates.latest?.data.length}>
          <p class="text-12-regular text-ink-muted">{ctx.t("plugins.source.empty")}</p>
        </Show>
        <Button
          variant="ghost"
          disabled={candidates.loading || state.pending}
          onClick={() => setState("refresh", (value) => value + 1)}
        >
          {ctx.t("plugins.sources.refresh")}
        </Button>
      </Show>
      <Show when={props.source && direct.loading}>
        <p role="status" class="text-12-regular text-ink-muted">
          {ctx.t("plugins.delivery.loading")}
        </p>
      </Show>
      <Show when={props.source && direct.error}>
        <Button variant="outline" onClick={() => setState("refresh", (value) => value + 1)}>
          {ctx.t("plugins.review")}
        </Button>
      </Show>
      <Show when={reviewed()}>
        {(item) => (
          <div class="space-y-1 text-12-regular text-ink-muted">
            <p class="font-mono text-foreground">
              {item().packageName}@{item().packageVersion}
            </p>
            <p>{ctx.t("plugins.origin", { revision: item().revision, entry: item().entry })}</p>
            <p>
              {ctx.t("plugins.capabilities", { capabilities: item().capabilities.join(", ") || ctx.t("plugins.none") })}
            </p>
            <details>
              <summary class="cursor-pointer">
                {ctx.t("plugins.package", { count: item().files.length, bytes: item().bytes.toLocaleString() })}
              </summary>
              <pre class="mt-1 max-h-32 overflow-auto whitespace-pre-wrap font-mono text-11-regular">
                {item().files.join("\n")}
              </pre>
            </details>
            <Show when={item().dependencies.length}>
              <p>{ctx.t("plugins.dependencies", { dependencies: item().dependencies.join(", ") })}</p>
            </Show>
            <p>{ctx.t("plugins.trust", { server: props.server.name })}</p>
          </div>
        )}
      </Show>
      <Show when={reviewed()?.supportsServerScope && !installed()}>
        <fieldset disabled={state.pending} class="flex flex-wrap gap-x-4 text-12-regular">
          <legend class="text-ink-muted">{ctx.t("plugins.scope.choose")}</legend>
          <For each={["project", "server"] as const}>
            {(scope) => (
              <label class="inline-flex items-center gap-1">
                <input type="radio" checked={state.scope === scope} onChange={() => setState("scope", scope)} />
                {ctx.t("plugins.scope." + scope)}
              </label>
            )}
          </For>
        </fieldset>
      </Show>
      <Show when={installed()?.panel && installed()}>
        {(item) => <PresentationSettings server={props.server} item={item()} />}
      </Show>
      <Show when={state.checking}>
        <p role="status" class="text-12-regular text-ink-muted">
          {ctx.t("plugins.checking", { server: props.server.name })}
        </p>
      </Show>
      <Show when={!state.checking && installed()?.report}>
        {(report) => (
          <div role="status" class="text-12-regular text-ink-muted">
            <p class="text-12-medium">{ctx.t(report().passed ? "plugins.test.passed" : "plugins.test.failed")}</p>
            <pre class="mt-1 whitespace-pre-wrap break-words font-mono text-11-regular">{report().message}</pre>
            <Show when={report().tools.length}>
              <p>{ctx.t("plugins.tools", { tools: report().tools.join(", ") })}</p>
            </Show>
          </div>
        )}
      </Show>
      <Show when={state.error || direct.error || candidates.error}>
        <p role="alert" class="break-words text-12-regular text-text-danger-base">
          {state.error || message(direct.error ?? candidates.error)}
        </p>
      </Show>
      <div class="flex flex-wrap items-center justify-end gap-2">
        <Button variant="ghost" disabled={state.pending} onClick={() => props.close()}>
          {ctx.t(installed() ? "plugins.close" : "common.cancel")}
        </Button>
        <Show when={installed()}>
          {(item) => <OpenPlugin item={item()} server={props.server} location={props.location} close={props.close} />}
        </Show>
        <Show when={installed() && props.openPlugins}>
          {(open) => (
            <Button
              variant="outline"
              disabled={state.pending}
              onClick={() => {
                const openPanel = open()
                props.close()
                openPanel()
              }}
            >
              {ctx.t("plugins.open.project")}
            </Button>
          )}
        </Show>
        <Show when={!props.source && !reviewed()}>
          <Button variant="outline" disabled={!selected() || state.pending} onClick={review}>
            {ctx.t("plugins.review")}
          </Button>
        </Show>
        <Show when={reviewed() && !installed()}>
          <Button variant="ghost" disabled={state.pending} onClick={() => install()}>
            {ctx.t("plugins.install.disabled")}
          </Button>
          <Button variant="submit" disabled={state.pending} onClick={() => install(true)}>
            {ctx.t(state.pending ? "plugins.working" : "plugins.install.test")}
          </Button>
        </Show>
        <Show when={installed() && !installed()?.enabled}>
          <Button variant="outline" disabled={state.pending} onClick={test}>
            {ctx.t(state.pending ? "plugins.working" : "plugins.test")}
          </Button>
          <Button variant="submit" disabled={state.pending || !installed()?.report?.passed} onClick={activate}>
            {ctx.t("plugins.activate")}
          </Button>
        </Show>
      </div>
    </div>
  )
}

function message(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}
