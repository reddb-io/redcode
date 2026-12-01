import { lazy, onCleanup, Show, Suspense } from "solid-js"
import { createStore } from "solid-js/store"
import { Button } from "@opencode/ui/button"
import { Icon } from "@opencode/ui/icon"
import { IconButton } from "@opencode/ui/icon-button"
import { Tooltip } from "@opencode/ui/tooltip"
import {
  Command,
  MenuItem,
  onIdle,
  Panel,
  SettingsPage,
  Slot,
  usePanel,
  type MountedSession,
  type PanelTab,
  type Setup,
} from "../sdk"
import type definition from "./index"

const setup: Setup<typeof definition> = (ctx) => {
  const PluginPanel = lazy(() => import("./plugin-panel"))
  ctx.add(Slot, {
    at: "session.surface",
    placement: (session) => ctx.stores.foreground(session).value?.panel?.placement,
    render: (input) => {
      const store = () => ctx.stores.foreground(input.session)
      const selected = () => store().value?.panel
      const close = () => store().set({})
      return (
        <Show when={selected()?.placement === input.placement && selected()} keyed>
          {(item) => (
            <section
              class="flex size-full flex-col bg-elevation-base-surface"
              aria-label={item.title}
              onKeyDown={(event) => {
                if (event.key === "Escape" && !event.defaultPrevented) {
                  event.stopPropagation()
                  close()
                }
              }}
            >
              <header class="flex h-9 shrink-0 items-center gap-2 border-b border-elevation-base-border px-2">
                <Button
                  size="small"
                  variant="ghost"
                  icon="outline-arrow-left"
                  ref={(el: HTMLButtonElement) => queueMicrotask(() => el.isConnected && el.focus())}
                  onClick={close}
                >
                  {ctx.t("presentation.back")}
                </Button>
                <span class="truncate text-12-medium">{item.title}</span>
              </header>
              <Show when={input.session.location} keyed>
                {(location) => (
                  <div class="min-h-0 flex-1">
                    <Suspense>
                      <PluginPanel server={input.session.server} location={location} id={item.id} />
                    </Suspense>
                  </div>
                )}
              </Show>
            </section>
          )}
        </Show>
      )
    },
  })
  const panelTabs = new WeakMap<object, Map<string, PanelTab>>()
  ctx.add(Panel, {
    id: "plugin",
    region: "side",
    list: (input) => {
      const tabs = panelTabs.get(input.session.visit) ?? new Map<string, PanelTab>()
      panelTabs.set(input.session.visit, tabs)
      for (const id of tabs.keys()) if (!input.open.includes(id)) tabs.delete(id)
      return input.open.flatMap((id) => {
        const match = /^(cplugin_[a-f0-9-]{36})\/(.{1,960})$/.exec(id)
        if (!match) return []
        const previous = tabs.get(id)
        if (previous) return [previous]
        let title: string
        try {
          title = decodeURIComponent(match[2]!)
        } catch {
          return []
        }
        const tab: PanelTab = { id, title, closable: "compact" }
        tabs.set(id, tab)
        return [tab]
      })
    },
    render: (props) => {
      const panel = usePanel()
      return (
        <Show when={panel.visible() && props.session.location} keyed>
          {(location) => (
            <Suspense>
              <PluginPanel server={props.session.server} location={location} id={props.tab.id.split("/")[0]!} />
            </Suspense>
          )}
        </Show>
      )
    },
  })
  const Components = lazy(() => import("./components"))
  const Studio = lazy(() => import("./studio"))
  const Plugins = lazy(() => import("./plugins"))
  const PluginDelivery = lazy(() => import("./plugin-delivery"))
  onCleanup(onIdle(() => void Components.preload()))
  onCleanup(onIdle(() => void Plugins.preload()))
  onCleanup(onIdle(() => void Studio.preload()))
  // The drawer and side panel mount separately while sharing the same routing visit.
  const workspaces = new WeakMap<object, ReturnType<typeof createWorkspace>>()
  const workspace = (session: MountedSession) => {
    const current = workspaces.get(session.visit)
    if (current && current.directory === session.directory) return current
    const next = createWorkspace(session.directory)
    workspaces.set(session.visit, next)
    return next
  }
  const key = `${ctx.id}:main`
  const open = () => {
    const session = ctx.sessions.current()
    if (session) ctx.layout.open(key, session)
  }
  const tab: PanelTab = {
    id: "main",
    get title() {
      return ctx.t("title")
    },
    closable: "compact",
  }
  ctx.add(Slot, {
    at: "session.header",
    order: 15,
    render: (input) => (
      <Show when={input.active}>
        <Suspense>
          <PluginDelivery
            session={input.session}
            openPlugins={() => {
              workspace(input.session).setState("tab", "server")
              ctx.layout.open(key, input.session)
            }}
          />
        </Suspense>
      </Show>
    ),
  })
  ctx.add(Slot, {
    at: "session.header",
    order: 16,
    render: (input) => (
      <Tooltip value={ctx.t("open")}>
        <IconButton
          icon={<Icon name="grid-plus" size="small" />}
          variant="ghost"
          aria-label={ctx.t("open")}
          aria-pressed={ctx.layout.state(key, input.session) === "visible"}
          onClick={() => ctx.layout.toggle(key, input.session)}
        />
      </Tooltip>
    ),
  })
  ctx.add(Panel, {
    id: "main",
    region: "side",
    mobile: { title: ctx.t("title"), order: 16, kind: "drawer", icon: "grid-plus" },
    list: (input) => (input.open.includes("main") ? [tab] : []),
    render: (props) => {
      const panel = usePanel()
      return (
        <Suspense>
          <Studio session={props.session} visible={panel.visible()} workspace={workspace(props.session)} />
        </Suspense>
      )
    },
  })
  ctx.add(Command, {
    id: "open",
    title: ctx.t("open"),
    description: ctx.t("command.description"),
    section: "session",
    slash: { name: "creator-components" },
    get enabled() {
      return !!ctx.sessions.current()
    },
    run: open,
  })
  ctx.add(MenuItem, {
    id: "open",
    menu: "session.panel",
    title: ctx.t("title"),
    icon: "grid-plus",
    keybind: `${ctx.id}.open`,
    order: 38,
    run: open,
  })
  ctx.add(SettingsPage, {
    id: "plugins",
    page: "extensions",
    section: "plugins",
    title: ctx.t("plugins.title"),
    entries: [
      { id: "plugins", title: ctx.t("plugins.title"), keywords: "creator plugin install test activate disable remove" },
    ],
    render: (input) => (
      <Suspense>
        <Plugins
          server={input.server ? ctx.servers.get(input.server) : undefined}
          location={input.directory ? { directory: input.directory } : undefined}
        />
      </Suspense>
    ),
  })
  ctx.add(SettingsPage, {
    id: "components",
    page: "extensions",
    section: "plugins",
    title: ctx.t("title"),
    entries: [{ id: "components", title: ctx.t("title"), keywords: "creator interactive component install panel" }],
    render: (input) => (
      <Suspense>
        <Components
          server={input.server ? ctx.servers.get(input.server) : undefined}
          location={input.directory ? { directory: input.directory } : undefined}
          visible
        />
      </Suspense>
    ),
  })
}

function createWorkspace(directory: MountedSession["directory"]) {
  const [state, setState] = createStore({ tab: "visual", notice: "" })
  return { directory, state, setState }
}

export type StudioWorkspace = ReturnType<typeof createWorkspace>

export default setup
