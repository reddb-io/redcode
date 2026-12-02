import { createEffect, createMemo, createSignal, onCleanup, onMount, Show, type Accessor } from "solid-js"
import type { SessionMessageInfo } from "@opencode/client/promise"
import type { MountedSession } from "@opencode/gui-extensions/sdk"
import { useData } from "@opencode/session-ui/context"
import type { Harness } from "@opencode/schema/harness"
import { ServerCapabilities } from "@opencode/schema/server-capabilities"
import { useLanguage } from "@/runtime/i18n/language"
import { liveChildState, terminal } from "@opencode/util/delegation-activity"
import { sessionOutputCounts, sessionOutputs } from "@opencode/session-ui/timeline/outputs"
import { SessionOutputsCard } from "@opencode/session-ui/timeline/outputs-card"
import { useExtensionHost } from "@/runtime/extension/host"
import { usePlatform } from "@/runtime/platform/platform"
import { useServer } from "@/runtime/server/current"
import { useCommand } from "@/shell/commands/command"

// Below this transcript width the card starts collapsed, so its list does not cover the conversation.
const openWidth = 1100

/**
 * The session's Outputs / Subagents / Sources card, anchored at the top-right of the transcript. It starts open where
 * the transcript leaves room beside the conversation and collapsed elsewhere; a toggle holds for the session view.
 */
export function SessionOutputsOverlay(props: {
  messages: Accessor<readonly SessionMessageInfo[]>
  view: MountedSession
  /** Leaves room for the sticky session header above the transcript. */
  header: boolean
}) {
  const data = useData()
  const host = useExtensionHost()
  const platform = usePlatform()
  const server = useServer()
  const command = useCommand()
  const language = useLanguage()
  const transcript = createMemo(() => sessionOutputs(props.messages()))
  const observing = createMemo(() => transcript().subagents.some((child) => child.taskID && !child.sessionID && !child.delivered && !terminal(child.status)))
  const [activity, setActivity] = createSignal<Harness.DelegationActivity>()
  createEffect(() => {
    const sessionID = props.view.id
    setActivity(undefined)
    if (!observing() || server.ctx.sdk.connection.status() !== "connected" ||
      !ServerCapabilities.supports(server.health?.capabilities, ServerCapabilities.Feature.delegationActivity)) return
    const controller = new AbortController()
    let retry: ReturnType<typeof setTimeout> | undefined
    onCleanup(() => { controller.abort(); clearTimeout(retry) })
    const watch = async () => {
      let cursor: string | undefined
      while (!controller.signal.aborted) {
        try {
          const next = await server.ctx.sdk.api.harness.delegationActivity({ sessionID, cursor }, { signal: controller.signal })
          if (controller.signal.aborted) return
          cursor = next.cursor
          setActivity(next)
        } catch (error) {
          if (controller.signal.aborted) return
          setActivity(undefined)
          if (error instanceof Error && /forbidden|unauthorized|403|401/i.test(error.message)) return
          retry = setTimeout(() => void watch(), 3000)
          return
        }
      }
    }
    void watch()
  })
  const outputs = createMemo(() => {
    const history = transcript()
    const live = new Map(activity()?.children.map((child) => [child.taskID, child] as const))
    if (!live.size) return history
    return { ...history, subagents: history.subagents.map((item) => {
      const child = item.taskID && live.get(item.taskID)
      if (!child || item.delivered || terminal(item.status)) return item
      const request = child.requests[0]
      const waitLabel = request ? language.t(`harness.request.${request.kind}`) + " · " + request.title
        : child.wait ? language.t(`harness.execution.wait.${child.wait.kind}`) : undefined
      const status = waitLabel ? "waiting" : child.state === "running" ? "running" : item.status
      return { ...item, status, waitLabel } as typeof item
    }) }
  })
  const counts = createMemo(() => sessionOutputCounts(outputs()))
  const visible = () => counts().outputs + counts().subagents + counts().sources > 0
  const [chosen, setChosen] = createSignal<boolean>()
  const [wide, setWide] = createSignal(false)
  const [element, setElement] = createSignal<HTMLDivElement>()

  onMount(() => {
    const container = element()?.parentElement

    if (!container) return

    const observer = new ResizeObserver(() => setWide(container.clientWidth >= openWidth))
    observer.observe(container)
    onCleanup(() => observer.disconnect())
  })

  const openUrl = (url: string) => {
    if (host.links.open({ href: url, origin: "browser", session: props.view })) return
    platform.openExternal(url)
  }

  return (
    <div
      ref={setElement}
      data-component="session-outputs-anchor"
      class="pointer-events-none absolute end-5 z-20 flex max-w-[calc(100%-2.5rem)] flex-col items-end"
      style={{
        top: props.header ? "calc(48px + 12px)" : "12px",
        "max-height": props.header ? "calc(100% - 48px - 96px)" : "calc(100% - 96px)",
      }}
    >
      <Show when={visible()}>
        <SessionOutputsCard
          outputs={outputs()}
          open={chosen() ?? wide()}
          onOpenChange={setChosen}
          liveStatus={(sessionID) => {
            const sessions = server.ctx.data.session
            return liveChildState(Boolean(sessions.permission.list(sessionID)?.length || sessions.form.list(sessionID)?.length || sessions.waits(sessionID)?.length),
              sessions.status(sessionID) === "running", sessions.get(sessionID)?.outcome)
          }}
          onOpenFile={(path) => host.links.open({ href: path, exact: true, session: props.view })}
          onOpenDesign={() => void command.trigger("design.open")}
          onOpenSession={data.navigateToSession}
          onOpenUrl={openUrl}
        />
      </Show>
    </div>
  )
}
