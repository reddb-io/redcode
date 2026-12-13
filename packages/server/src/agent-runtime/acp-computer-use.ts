import { type ComputerUseBridge, computerUseMcpMessage } from "../harness-tools"

// The local agent gets a single run's MCP capability. Never forward the
// Redcode server address, a daemon credential or the user's host ticket.
export function bindComputerUse(bridge: ComputerUseBridge) {
  const revoked = new AbortController()
  let stop: (() => Promise<void>) | undefined
  return {
    get tools() {
      return revoked.signal.aborted ? [] : bridge.tools
    },
    async call(name: string, args: unknown, signal: AbortSignal) {
      if (revoked.signal.aborted) throw new Error("Computer Use was revoked")
      return bridge.call(name, args, AbortSignal.any([signal, revoked.signal]))
    },
    expose() {
      if (revoked.signal.aborted || stop) throw new Error("Computer Use binding is unavailable")
      const authorization = `Bearer ${crypto.randomUUID()}`
      const server = Bun.serve({
        development: false,
        hostname: "127.0.0.1",
        port: 0,
        maxRequestBodySize: 1024 * 1024,
        async fetch(request, listener) {
          if (
            revoked.signal.aborted ||
            request.headers.has("origin") ||
            request.headers.get("host") !== `127.0.0.1:${listener.port}` ||
            request.headers.get("authorization") !== authorization ||
            new URL(request.url).pathname !== "/mcp"
          )
            return new Response(null, { status: 403 })
          if (request.method !== "POST") return new Response(null, { status: 405, headers: { Allow: "POST" } })
          try {
            const body = await request.json()
            if (revoked.signal.aborted) return new Response(null, { status: 403 })
            const result = await computerUseMcpMessage(bridge, body, AbortSignal.any([request.signal, revoked.signal]))
            return result === null ? new Response(null, { status: 202 }) : Response.json(result)
          } catch {
            return new Response(null, { status: 400 })
          }
        },
      })
      stop = () => server.stop(true)
      return {
        type: "http",
        name: "redcode_computer_use",
        url: `http://127.0.0.1:${server.port}/mcp`,
        headers: [{ name: "Authorization", value: authorization }],
      }
    },
    async close() {
      if (revoked.signal.aborted) return
      revoked.abort()
      try {
        await stop?.()
      } finally {
        await bridge.close()
      }
    },
  }
}
