// A read-only MCP Apps host. The opaque sandbox receives only this tool's displayed input and result.
export const protocol = "2026-01-26"
export function sandboxDocument(html: string) {
  return (
    "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; form-action 'none'; base-uri 'none'; connect-src 'none'; frame-src 'none'\">" +
    html
  )
}

export function readOnlyBridge(
  input: Record<string, unknown>,
  output: string,
  structured: unknown,
  send: (message: object) => void,
  onResize?: (height: number) => void,
) {
  let state: "new" | "initializing" | "ready" = "new"
  return (value: unknown) => {
    if (!value || typeof value !== "object" || !("jsonrpc" in value) || value.jsonrpc !== "2.0" || !("method" in value))
      return
    if (!("id" in value)) {
      if (value.method === "ui/notifications/size-changed" && onResize && "params" in value) {
        const params = value.params
        if (params && typeof params === "object" && "height" in params && typeof params.height === "number") {
          const clamped = Math.max(120, Math.min(900, Math.round(params.height)))
          if (Number.isFinite(clamped)) onResize(clamped)
        }
        return
      }
      if (value.method !== "ui/notifications/initialized" || state !== "initializing") return
      state = "ready"
      send({ jsonrpc: "2.0", method: "ui/notifications/tool-input", params: { arguments: input } })
      const result = {
        content: output ? [{ type: "text", text: output }] : [],
        ...(structured === undefined ? {} : { structuredContent: structured }),
      }
      send({ jsonrpc: "2.0", method: "ui/notifications/tool-result", params: result })
      return
    }
    if (typeof value.id !== "string" && typeof value.id !== "number") return
    if (value.method === "ui/initialize" && state === "new") {
      state = "initializing"
      send({
        jsonrpc: "2.0",
        id: value.id,
        result: {
          protocolVersion: protocol,
          hostInfo: { name: "Redcode", version: "1" },
          hostCapabilities: { sandbox: { csp: {}, permissions: {} } },
          hostContext: { displayMode: "inline" },
        },
      })
      return
    }
    send({
      jsonrpc: "2.0",
      id: value.id,
      error: { code: -32601, message: "This read-only view does not support that method." },
    })
  }
}
