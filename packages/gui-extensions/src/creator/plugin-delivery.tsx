import { createMemo, createSignal, For, onCleanup, Show, untrack } from "solid-js"
import { createStore } from "solid-js/store"
import type { LocationRef } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { Dialog, DialogBody, DialogHeader, DialogTitleGroup } from "@opencode/ui/dialog"
import { createKeyed, createLatest, useExtension, type MountedSession, type ServerRef } from "../sdk"
import { Installer, OpenPlugin, type PublishedPlugin } from "./plugins"
import type definition from "./index"

export default function PluginDelivery(props: { session: MountedSession; openPlugins: () => void }) {
  const scope = createMemo(
    () => {
      const session = props.session
      if (!session.location || !session.server.connected) return
      return {
        server: session.server,
        client: session.server.client,
        location: session.location,
        sessionID: session.id,
      }
    },
    undefined,
    {
      equals: (a, b) =>
        a?.client === b?.client &&
        a?.sessionID === b?.sessionID &&
        a?.location.directory === b?.location.directory &&
        a?.location.workspaceID === b?.location.workspaceID,
    },
  )
  return (
    <Show when={scope()} keyed>
      {(input) => <Published {...input} openPlugins={props.openPlugins} />}
    </Show>
  )
}

function Published(props: { server: ServerRef; location: LocationRef; sessionID: string; openPlugins: () => void }) {
  const ctx = useExtension<typeof definition>()
  const [state, setState] = createStore({ refresh: 0 })
  const sessions = () => props.server.data.session
  const messages = () => sessions().message.list(props.sessionID)
  const count = createMemo(() => messages().length)
  const available = createMemo(() => {
    if (sessions().get(props.sessionID)?.agent === "creator") return true
    // Recheck restored history when messages arrive, not on every streamed token in other modes.
    count()
    return untrack(() =>
      messages().some(
        (message) => (message.type === "agent-switched" || message.type === "assistant") && message.agent === "creator",
      ),
    )
  })
  const activity = createMemo(() => {
    if (!available()) return
    const history = messages()
    for (let index = history.length - 1; index >= 0; index--) {
      const message = history[index]
      if (message.type !== "assistant" || message.agent !== "creator") continue
      const publish = message.content.findLast(
        (item) =>
          item.type === "tool" &&
          (item.name === "design_preview" || item.name === "design_history") &&
          item.state.status === "completed" &&
          typeof item.state.metadata?.revision === "string",
      )
      if (publish?.type === "tool") return publish.id
    }
    return "creator"
  })
  const candidates = createLatest(
    () => (available() ? `${activity()}:${state.refresh}` : undefined),
    async (_, signal) => {
      const result = await props.server.client["server.creatorPlugin"].creator.plugin.candidates(
        { location: props.location },
        { signal },
      )
      return result.data.filter((item) => item.sessionID === props.sessionID)
    },
  )
  createKeyed(
    () => (available() ? props.server.data : undefined),
    (data) =>
      onCleanup(
        data.on("session.execution.succeeded", (event) => {
          if (event.data.sessionID === props.sessionID) setState("refresh", (value) => value + 1)
        }),
      ),
  )
  const items = () => (candidates.error ? undefined : candidates.latest)
  const [inventory, refreshInventory] = createSignal(0)
  const installed = createLatest(
    () => items()?.length === 1 && { candidate: items()![0]!, refresh: inventory() },
    async ({ candidate }, signal) => {
      const result = await props.server.client["server.creatorPlugin"].creator.plugin.list(
        { location: props.location },
        { signal },
      )
      return result.data.find(
        (item) =>
          item.sessionID === candidate.sessionID &&
          item.designID === candidate.designID &&
          item.revision === candidate.revision &&
          item.runtime === "active" &&
          item.panel,
      )
    },
  )
  createKeyed(
    () => items()?.length === 1 && props.server.data,
    (data) => {
      const refresh = () => refreshInventory((n) => n + 1)
      onCleanup(data.on("creator.plugin.updated", refresh))
      onCleanup(data.on("plugin.updated", refresh))
    },
  )
  let opened: ReturnType<typeof ctx.dialogs.open> | undefined
  onCleanup(() => opened?.close())
  const open = () => {
    const plugins = items()
    if (!plugins?.length) return
    opened = ctx.dialogs.open((dialog) => (
      <DeliveryDialog
        plugins={plugins}
        server={props.server}
        location={props.location}
        close={() => {
          dialog.close()
          refreshInventory((n) => n + 1)
        }}
        openPlugins={props.openPlugins}
      />
    ))
  }
  return (
    <Show when={items()?.length}>
      <Show
        when={
          !installed.error && installed.latest && items()?.[0]?.revision === installed.latest.revision
            ? installed.latest
            : undefined
        }
        fallback={
          <Button
            size="small"
            variant="outline"
            icon="grid-plus"
            title={items()
              ?.map((item) => item.name)
              .join("\n")}
            onClick={open}
          >
            {ctx.t(items()?.length === 1 ? "plugins.delivery.open" : "plugins.delivery.title")}
          </Button>
        }
      >
        {(item) => <OpenPlugin shortcut server={props.server} location={props.location} item={item()} />}
      </Show>
    </Show>
  )
}

function DeliveryDialog(props: {
  openPlugins: () => void
  plugins: readonly PublishedPlugin[]
  server: ServerRef
  location: LocationRef
  close: () => void
}) {
  const ctx = useExtension<typeof definition>()
  const [state, setState] = createStore({ selected: props.plugins.length === 1 ? props.plugins[0] : undefined })
  return (
    <Dialog fit>
      <DialogHeader>
        <DialogTitleGroup
          title={state.selected?.name ?? ctx.t("plugins.delivery.title")}
          description={ctx.t("plugins.host", { server: props.server.name, directory: props.location.directory })}
        />
      </DialogHeader>
      <DialogBody class="pb-3">
        <Show
          when={state.selected}
          keyed
          fallback={
            <div class="space-y-2">
              <For each={props.plugins}>
                {(plugin) => (
                  <article class="flex items-center justify-between gap-2 rounded-md border border-elevation-base-border p-2">
                    <div class="min-w-0">
                      <p class="truncate text-13-medium">{plugin.name}</p>
                      <p class="truncate text-12-regular text-ink-muted">
                        {ctx.t("plugins.origin", { entry: plugin.entry, revision: plugin.revision })}
                      </p>
                    </div>
                    <Button size="small" variant="outline" onClick={() => setState("selected", plugin)}>
                      {ctx.t("plugins.review")}
                    </Button>
                  </article>
                )}
              </For>
            </div>
          }
        >
          {(source) => (
            <Installer
              source={source}
              server={props.server}
              location={props.location}
              close={props.close}
              openPlugins={props.openPlugins}
            />
          )}
        </Show>
      </DialogBody>
    </Dialog>
  )
}
