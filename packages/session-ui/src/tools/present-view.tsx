import { createMemo, createSignal, onCleanup, onMount } from "solid-js"
import { readOnlyBridge, sandboxDocument } from "./mcp-app-bridge"

export type InlineWidget = {
  title: string
  summary?: string
  html: string
  height: number
  data?: unknown
}

export function PresentViewFrame(props: { widget: InlineWidget; input: Record<string, unknown>; output: string }) {
  const [height, setHeight] = createSignal(props.widget.height)
  const srcdoc = createMemo(() => sandboxDocument(props.widget.html))
  let frame: HTMLIFrameElement | undefined

  onMount(() => {
    const receive = readOnlyBridge(
      props.input,
      props.output,
      props.widget.data,
      (message) => {
        frame?.contentWindow?.postMessage(JSON.parse(JSON.stringify(message)), "*")
      },
      (nextHeight) => setHeight(nextHeight),
    )
    const listener = (event: MessageEvent) => {
      if (frame?.contentWindow && event.source === frame.contentWindow && event.origin === "null") receive(event.data)
    }
    window.addEventListener("message", listener)
    onCleanup(() => window.removeEventListener("message", listener))
  })

  return (
    <div data-component="present-view-frame">
      <iframe
        ref={frame}
        title={props.widget.title}
        srcdoc={srcdoc()}
        sandbox="allow-scripts"
        referrerPolicy="no-referrer"
        style={{ width: "100%", height: `${height()}px`, border: "0", display: "block" }}
      />
    </div>
  )
}
