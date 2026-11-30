import { createEffect, createMemo, createSignal, lazy, on, onCleanup, Show, Suspense } from "solid-js"
import { createMediaQuery } from "@solid-primitives/media"
import { Button } from "@opencode/ui/button"
import { Icon } from "@opencode/ui/icon"
import { Command, createKeyed, onIdle, Panel, Slot, type PanelTab, type SessionRef, type Setup } from "../sdk"
import type definition from "./index"
import { createDesignReview } from "./model"
import { latestDesignPreview } from "./state"

const setup: Setup<typeof definition> = (ctx) => {
  const SessionDesignPanel = lazy(() => import("./panel"))
  // Compile the panel while the app idles, so the first open renders at once.
  onCleanup(onIdle(() => void SessionDesignPanel.preload()))
  const layout = ctx.layout
  const sessions = ctx.sessions
  const key = `${ctx.id}:main`
  const Workspace = lazy(() => import("./workspace"))
  const [workspace, setWorkspace] = createSignal<{ key: string; split: boolean }>()
  const wide = createMediaQuery("(min-width: 1024px)")
  const browserFor = (session: SessionRef) => {
    const browser = ctx.uses.browser()
    if (!ctx.desktop || layout.narrow() || browser.status !== "active" || !browser.value.attached(session)) return
    return browser.value.design
  }
  const openWorkspace = (session: SessionRef) => {
    const browser = browserFor(session)
    if (!browser) return false
    browser.open(session)
    setWorkspace({ key: session.key, split: false })
    return true
  }
  const review = createDesignReview(ctx, { waiting: (session) => layout.open(key, session), workspace: openWorkspace })
  createEffect(
    on(
      () => {
        const session = sessions.current()
        return [session?.key, session?.server.data.session.get(session.id)?.agent] as const
      },
      ([key, agent], previous) => {
        if (key && previous?.[0] === key && previous[1] === "design" && agent === "plan" && workspace()?.key === key)
          setWorkspace(undefined)
      },
    ),
  )
  ctx.add(Slot, {
    at: "session.header",
    render: (input) => (
      <Show
        when={
          input.active &&
          browserFor(input.session) &&
          (input.session.server.data.session.get(input.session.id)?.agent === "design" ||
            layout.stored(input.session).includes("main") ||
            latestDesignPreview(input.session.server.data.session.message.list(input.session.id)))
        }
      >
        <Button size="small" variant="ghost" onClick={() => openWorkspace(input.session)}>
          {ctx.t("tab.title")}
        </Button>
      </Show>
    ),
  })
  ctx.add(Slot, {
    at: "session.workspace",
    layout: (input) => {
      const state = workspace()
      if (!state || state.key !== input.session.key || !browserFor(input.session)) return
      return state.split && wide() ? "split" : "focus"
    },
    render: (input) => (
      <Suspense>
        <Workspace
          session={input.session}
          browser={() => browserFor(input.session)}
          split={() => !!workspace()?.split && wide()}
          canSplit={wide}
          onSplit={() => setWorkspace({ key: input.session.key, split: !workspace()?.split })}
          onClose={() => setWorkspace(undefined)}
          onExternal={() => void review.external(input.session)}
        />
      </Suspense>
    ),
  })
  // Changes when a session mounts or unmounts, not on every switch between sessions.
  const mounted = createMemo(() => !!sessions.current())

  // One open action everywhere: the review beside the session when the pane can show it, held for the
  // pane while it loads, a system browser when there is no pane.
  const open = () => {
    const session = sessions.current()
    if (session) void review.open(session)
  }

  // A published preview makes Design discoverable without changing the current view.
  createKeyed(
    () => sessions.current()?.key,
    () => {
      const state: { last?: string } = {}
      createKeyed(
        () => {
          const session = sessions.current()
          if (!session) return undefined
          return latestDesignPreview(session.server.data.session.message.list(session.id)) ?? "none"
        },
        (preview) => {
          const previous = state.last
          state.last = preview
          if (previous === undefined || previous === preview || preview === "none") return
          const session = sessions.current()
          if (!session) return
          // The canvas follows publications while open. The conversation keeps focus when it is closed.
          if (workspace()?.key === session.key) return
          layout.open(key, session, { tab: "append" })
        },
      )
    },
  )

  ctx.add(
    Command,
    (): Command => ({
      id: "open",
      title: ctx.t("command.title"),
      description: ctx.t("command.description"),
      group: ctx.t("command.category.session"),
      section: "session",
      slash: { name: "design-review" },
      // Offered only while a session is open in a desktop-width window.
      enabled: !layout.narrow() && mounted(),
      run: open,
    }),
  )

  // One tab object for every session, so neither strip updates nor a session switch remount its trigger.
  const tab: PanelTab = {
    id: "main",
    get title() {
      return ctx.t("tab.title")
    },
    label: () => (
      <div class="flex items-center gap-1.5">
        <Icon name="window-cursor" size="small" />
        <span>{ctx.t("tab.title")}</span>
      </div>
    ),
  }

  ctx.add(Panel, {
    id: "main",
    region: "side",
    // Layouts saved before extensions store the tab as "design".
    legacy: { design: "main" },
    list: (input) => (input.open.includes("main") ? [tab] : []),
    render: (props) => (
      <Suspense fallback={<div class="h-full" data-slot="session-design-panel-suspense" />}>
        <SessionDesignPanel session={props.session} review={review} />
      </Suspense>
    ),
  })
}

export default setup
