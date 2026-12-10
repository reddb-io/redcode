import { randomUUID } from "node:crypto"
import { z } from "zod"

const ResponseFrame = z.object({
  type: z.literal("response"),
  id: z.string().min(1),
  status: z.number().int().min(100).max(599),
  headers: z.record(z.string(), z.string()).optional(),
  bodyBase64: z.string().optional(),
})

const ErrorFrame = z.object({
  type: z.literal("error"),
  id: z.string().min(1),
  message: z.string(),
})

const IncomingFrame = z.union([ResponseFrame, ErrorFrame])

export type WorkerTunnelRequestFrame = {
  type: "request"
  id: string
  method: string
  path: string
  headers: Record<string, string>
  bodyBase64?: string
}

export type WorkerTunnelWelcomeFrame = {
  type: "welcome"
  workerId: string
  token?: string
}

export type WorkerTunnelFetch = (workerID: string) => typeof globalThis.fetch

type PendingRequest = {
  resolve: (response: Response) => void
  reject: (error: Error) => void
  timer: ReturnType<typeof setTimeout>
  cleanupAbort?: () => void
}

type ActiveTunnel = {
  connectionID: string
  send: (payload: string) => void
  close: () => void
  pending: Map<string, PendingRequest>
}

const FORWARDED_HEADERS = new Set([
  "accept",
  "content-type",
  "x-redcode-worker-fence",
  "x-redcode-surface",
  "x-redcode-client-id",
])

const MAX_TUNNEL_BODY_BYTES = 32 * 1024 * 1024

export function createWorkerTunnelHub() {
  const active = new Map<string, ActiveTunnel>()

  const failAll = (tunnel: ActiveTunnel, detail: string) => {
    for (const item of tunnel.pending.values()) {
      clearTimeout(item.timer)
      item.cleanupAbort?.()
      item.reject(new Error(detail))
    }
    tunnel.pending.clear()
  }

  return {
    attach(workerID: string, send: (payload: string) => void, close: () => void) {
      const previous = active.get(workerID)
      if (previous) {
        active.delete(workerID)
        failAll(previous, "Tunnel worker reconnected on a newer session")
        previous.close()
      }
      const connectionID = randomUUID()
      active.set(workerID, { connectionID, send, close, pending: new Map() })
      return connectionID
    },
    detach(workerID: string, connectionID: string) {
      const current = active.get(workerID)
      if (!current || current.connectionID !== connectionID) return
      active.delete(workerID)
      failAll(current, "Tunnel worker disconnected")
    },
    disconnect(workerID: string) {
      const current = active.get(workerID)
      if (!current) return
      active.delete(workerID)
      failAll(current, "Tunnel worker was removed")
      current.close()
    },
    isConnected(workerID: string) {
      return active.has(workerID)
    },
    handleMessage(workerID: string, connectionID: string, raw: string | Uint8Array) {
      const current = active.get(workerID)
      if (!current || current.connectionID !== connectionID) return
      const text = typeof raw === "string" ? raw : Buffer.from(raw).toString("utf8")
      const parsed = IncomingFrame.safeParse(
        (() => {
          try {
            return JSON.parse(text)
          } catch {
            return null
          }
        })(),
      )
      if (!parsed.success) return
      const item = current.pending.get(parsed.data.id)
      if (!item) return
      current.pending.delete(parsed.data.id)
      clearTimeout(item.timer)
      item.cleanupAbort?.()
      if (parsed.data.type === "error") {
        item.reject(new Error(parsed.data.message || "Tunnel worker request failed"))
        return
      }
      const body =
        parsed.data.status === 204 || parsed.data.status === 304 || !parsed.data.bodyBase64
          ? null
          : Buffer.from(parsed.data.bodyBase64, "base64")
      item.resolve(new Response(body, { status: parsed.data.status, headers: parsed.data.headers }))
    },
    fetch(workerID: string): typeof globalThis.fetch {
      return Object.assign(
        async (input: RequestInfo | URL, init?: RequestInit) => {
          const current = active.get(workerID)
          if (!current) throw new Error(`Tunnel worker ${workerID} is offline`)
          const request = new Request(input, init)
          if (request.signal.aborted) throw request.signal.reason ?? new Error("Request aborted")
          const url = new URL(request.url)
          const headers: Record<string, string> = {}
          request.headers.forEach((value, key) => {
            if (FORWARDED_HEADERS.has(key.toLowerCase())) headers[key.toLowerCase()] = value
          })
          const bodyBuffer =
            request.method === "GET" || request.method === "HEAD" ? undefined : Buffer.from(await request.arrayBuffer())
          if (bodyBuffer && bodyBuffer.byteLength > MAX_TUNNEL_BODY_BYTES)
            throw new Error("Tunnel request body exceeds maximum size")
          const id = randomUUID()
          const frame: WorkerTunnelRequestFrame = {
            type: "request",
            id,
            method: request.method,
            path: url.pathname + url.search,
            headers,
            ...(bodyBuffer && bodyBuffer.byteLength > 0 ? { bodyBase64: bodyBuffer.toString("base64") } : {}),
          }
          return new Promise<Response>((resolve, reject) => {
            const cleanup = () => {
              current.pending.delete(id)
              clearTimeout(timer)
              onAbortCleanup()
            }
            const onAbort = () => {
              cleanup()
              reject(request.signal.reason instanceof Error ? request.signal.reason : new Error("Request aborted"))
            }
            const onAbortCleanup = () => request.signal.removeEventListener("abort", onAbort)
            const timer = setTimeout(() => {
              cleanup()
              reject(new Error(`Tunnel request timed out: ${request.method} ${frame.path}`))
            }, 60_000)
            request.signal.addEventListener("abort", onAbort, { once: true })
            current.pending.set(id, { resolve, reject, timer, cleanupAbort: onAbortCleanup })
            try {
              current.send(JSON.stringify(frame))
            } catch (error) {
              cleanup()
              reject(error instanceof Error ? error : new Error(String(error)))
            }
          })
        },
        { preconnect: fetch.preconnect },
      )
    },
    closeAll() {
      const tunnels = [...active.values()]
      active.clear()
      for (const tunnel of tunnels) {
        failAll(tunnel, "Coordinator shutting down")
        tunnel.close()
      }
    },
  }
}

export type WorkerTunnelHub = ReturnType<typeof createWorkerTunnelHub>
