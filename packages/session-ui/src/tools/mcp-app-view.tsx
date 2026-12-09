import { Button } from "@opencode/ui/button"
import { useI18n } from "@opencode/ui/context/i18n"
import { Schema } from "effect"
import { createMemo, createSignal, onCleanup, onMount, Show } from "solid-js"
import { useData, type ReadMcpApp } from "../context"
import { readOnlyBridge, sandboxDocument } from "./mcp-app-bridge"
import type { ToolProps } from "./tool-renderer"

const isView = Schema.is(Schema.Struct({ server: Schema.String, tool: Schema.String, uri: Schema.String }))

export function McpAppView(props: ToolProps) {
  const data = useData()
  const target = createMemo(() => {
    const view = props.metadata.mcpApp
    const sessionID = props.sessionID ?? data.sessionID
    if (props.status === "completed" && data.readMcpApp && sessionID && isView(view))
      return { view: { ...view, sessionID }, read: data.readMcpApp }
  })
  return (
    <Show when={target()} keyed>
      {(target) => (
        <ViewToggle
          view={target.view}
          read={target.read}
          input={props.input}
          output={props.output ?? ""}
          structured={props.metadata.mcpStructured}
        />
      )}
    </Show>
  )
}

type ViewProps = {
  view: Parameters<ReadMcpApp>[0]
  read: ReadMcpApp
  input: Record<string, unknown>
  output: string
  structured: unknown
}

function ViewToggle(props: ViewProps) {
  const i18n = useI18n()
  const [open, setOpen] = createSignal(false)
  return (
    <>
      <Button size="small" variant="ghost" aria-expanded={open()} onClick={() => setOpen(!open())}>
        {i18n.t(open() ? "ui.mcpApp.close" : "ui.mcpApp.open")}
      </Button>
      <Show when={open()}>
        <AppFrame {...props} />
      </Show>
    </>
  )
}

function AppFrame(props: ViewProps) {
  const i18n = useI18n()
  const [html, setHtml] = createSignal("")
  const [error, setError] = createSignal("")
  let frame: HTMLIFrameElement | undefined
  onMount(() => {
    const abort = new AbortController()
    const receive = readOnlyBridge(props.input, props.output, props.structured, (message) => {
      // Solid stores may be proxies. Only send a serializable copy to the frame that initialized.
      frame?.contentWindow?.postMessage(JSON.parse(JSON.stringify(message)), "*")
    })
    const listener = (event: MessageEvent) => {
      if (frame?.contentWindow && event.source === frame.contentWindow && event.origin === "null") receive(event.data)
    }
    window.addEventListener("message", listener)
    void props.read(props.view, abort.signal).then(
      (doc) => {
        if (!abort.signal.aborted) setHtml(sandboxDocument(doc))
      },
      (cause: unknown) => {
        if (!abort.signal.aborted) setError(cause instanceof Error ? cause.message : i18n.t("ui.mcpApp.unavailable"))
      },
    )
    onCleanup(() => {
      abort.abort()
      window.removeEventListener("message", listener)
    })
  })
  return (
    <Show when={html()} fallback={<span role="status">{error() || i18n.t("ui.mcpApp.loading")}</span>}>
      <iframe
        ref={frame}
        title={props.view.tool}
        srcdoc={html()}
        sandbox="allow-scripts"
        referrerPolicy="no-referrer"
        style={{ width: "100%", height: "18rem", border: "0" }}
      />
    </Show>
  )
}
