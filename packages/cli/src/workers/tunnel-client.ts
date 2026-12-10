import {
  WORKER_TUNNEL_DIRECTORIES_HEADER,
  WORKER_TUNNEL_ID_HEADER,
  WORKER_TUNNEL_INVITATION_HEADER,
  WORKER_TUNNEL_PATH,
  WORKER_TUNNEL_TOKEN_HEADER,
} from "@opencode/protocol/groups/workers"
import { randomUUID } from "node:crypto"
import { mkdir, rename, rm } from "node:fs/promises"
import path from "node:path"

export type TunnelWelcome = {
  workerId: string
  token?: string
}

export type SavedTunnelCredentials = {
  coordinator: string
  workerId: string
  token: string
}

export type WorkerTunnelClientOptions = {
  coordinator: string
  invitationCode?: string
  workerId?: string
  token?: string
  directories?: readonly string[]
  localUrl: string
  localHeaders: Record<string, string>
  reconnect?: boolean
  signal?: AbortSignal
  onWelcome?: (info: TunnelWelcome) => void
  onDisconnect?: (detail: string) => void
}

type TunnelRequest = {
  type: "request"
  id: string
  method: string
  path: string
  headers?: Record<string, string>
  bodyBase64?: string
}

export async function readTunnelTokenFile(file: string): Promise<SavedTunnelCredentials | undefined> {
  const target = Bun.file(file)
  if (!(await target.exists())) return undefined
  const parsed = (await target.json().catch(() => undefined)) as Record<string, unknown> | undefined
  if (
    !parsed ||
    typeof parsed.coordinator !== "string" ||
    !parsed.coordinator ||
    typeof parsed.workerId !== "string" ||
    !parsed.workerId ||
    typeof parsed.token !== "string" ||
    !parsed.token
  )
    return undefined
  return { coordinator: parsed.coordinator, workerId: parsed.workerId, token: parsed.token }
}

export async function writeTunnelTokenFile(file: string, credentials: SavedTunnelCredentials) {
  const resolved = path.resolve(file)
  await mkdir(path.dirname(resolved), { recursive: true, mode: 0o700 })
  const temporary = `${resolved}.${randomUUID()}.tmp`
  await Bun.write(temporary, JSON.stringify(credentials, null, 2) + "\n", { mode: 0o600 })
  await rename(temporary, resolved).catch(async (error: unknown) => {
    await rm(temporary, { force: true })
    throw error
  })
}

export function startTunnelHealthServer(
  port: number,
  state: () => { connected: boolean; workerId?: string },
) {
  const server = Bun.serve({
    hostname: "0.0.0.0",
    port,
    fetch(request) {
      const pathname = new URL(request.url).pathname
      const current = state()
      if (pathname === "/healthz") {
        return Response.json({ ok: true, connected: current.connected, workerId: current.workerId ?? null })
      }
      if (pathname === "/readyz") {
        return Response.json(
          { ok: current.connected, connected: current.connected, workerId: current.workerId ?? null },
          { status: current.connected ? 200 : 503 },
        )
      }
      return new Response("Not Found", { status: 404 })
    },
  })
  return {
    port: server.port,
    stop: () => server.stop(true),
  }
}

function toWebSocketUrl(coordinator: string) {
  const url = new URL(WORKER_TUNNEL_PATH, coordinator)
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:"
  return url.toString()
}

async function handleProxyRequest(
  frame: TunnelRequest,
  localUrl: string,
  localHeaders: Record<string, string>,
  send: (payload: string) => void,
) {
  try {
    const target = new URL(frame.path, localUrl)
    const headers: Record<string, string> = {
      ...(frame.headers ?? {}),
      ...localHeaders,
    }
    const body =
      frame.method === "GET" || frame.method === "HEAD" || !frame.bodyBase64
        ? undefined
        : Buffer.from(frame.bodyBase64, "base64")
    const response = await fetch(target, {
      method: frame.method,
      headers,
      ...(body ? { body } : {}),
    })
    const responseHeaders: Record<string, string> = {}
    const contentType = response.headers.get("content-type")
    if (contentType) responseHeaders["content-type"] = contentType
    const buffer = response.status === 204 || response.status === 304 ? undefined : Buffer.from(await response.arrayBuffer())
    send(
      JSON.stringify({
        type: "response",
        id: frame.id,
        status: response.status,
        headers: responseHeaders,
        ...(buffer && buffer.byteLength > 0 ? { bodyBase64: buffer.toString("base64") } : {}),
      }),
    )
  } catch (error) {
    send(
      JSON.stringify({
        type: "error",
        id: frame.id,
        message: error instanceof Error ? error.message : String(error),
      }),
    )
  }
}

export async function runWorkerTunnelClient(options: WorkerTunnelClientOptions) {
  let activeWorkerId = options.workerId
  let activeToken = options.token
  let pendingInvitation = options.invitationCode
  let attempt = 0

  while (!options.signal?.aborted) {
    const headers: Record<string, string> = {}
    if (activeWorkerId && activeToken) {
      headers[WORKER_TUNNEL_ID_HEADER] = activeWorkerId
      headers[WORKER_TUNNEL_TOKEN_HEADER] = activeToken
    } else if (pendingInvitation) {
      headers[WORKER_TUNNEL_INVITATION_HEADER] = pendingInvitation
      headers[WORKER_TUNNEL_DIRECTORIES_HEADER] = JSON.stringify(options.directories ?? [])
    } else {
      throw new Error("Worker tunnel requires an invitation code or worker ID and token")
    }

    const connected = await new Promise<boolean>((resolve) => {
      let opened = false
      const WebSocketCtor = WebSocket as unknown as new (
        url: string,
        init?: { headers?: Record<string, string> },
      ) => WebSocket
      const socket = new WebSocketCtor(toWebSocketUrl(options.coordinator), { headers })

      const onAbort = () => {
        try {
          socket.close(1000, "client shutting down")
        } catch {}
      }
      options.signal?.addEventListener("abort", onAbort, { once: true })

      socket.addEventListener("open", () => {
        opened = true
        attempt = 0
      })

      socket.addEventListener("message", (event) => {
        const text = typeof event.data === "string" ? event.data : Buffer.from(event.data as ArrayBuffer).toString("utf8")
        const parsed = (() => {
          try {
            return JSON.parse(text) as Record<string, unknown>
          } catch {
            return undefined
          }
        })()
        if (!parsed || typeof parsed.type !== "string") return
        if (parsed.type === "welcome" && typeof parsed.workerId === "string") {
          activeWorkerId = parsed.workerId
          if (typeof parsed.token === "string" && parsed.token) {
            activeToken = parsed.token
            pendingInvitation = undefined
          }
          options.onWelcome?.({ workerId: parsed.workerId, token: typeof parsed.token === "string" ? parsed.token : undefined })
          return
        }
        if (parsed.type === "request" && typeof parsed.id === "string" && typeof parsed.method === "string" && typeof parsed.path === "string") {
          void handleProxyRequest(
            parsed as unknown as TunnelRequest,
            options.localUrl,
            options.localHeaders,
            (payload) => {
              if (socket.readyState === WebSocket.OPEN) socket.send(payload)
            },
          )
        }
      })

      const finish = (detail: string) => {
        options.signal?.removeEventListener("abort", onAbort)
        options.onDisconnect?.(detail)
        resolve(opened)
      }
      socket.addEventListener("close", (event) => finish(`closed (${event.code}${event.reason ? `: ${event.reason}` : ""})`), {
        once: true,
      })
      socket.addEventListener("error", () => finish("connection error"), { once: true })
    })

    if (options.signal?.aborted || options.reconnect === false) return
    if (!connected && pendingInvitation && !activeToken) {
      throw new Error("Could not connect to coordinator tunnel with the provided invitation")
    }
    const delayMs = Math.min(30_000, 1_000 * 2 ** Math.min(attempt, 5))
    attempt += 1
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, delayMs)
      options.signal?.addEventListener(
        "abort",
        () => {
          clearTimeout(timer)
          resolve()
        },
        { once: true },
      )
    })
  }
}
