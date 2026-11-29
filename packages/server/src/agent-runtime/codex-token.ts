import { randomBytes } from "node:crypto"
import { connect, createServer, type Socket } from "node:net"
import { mkdtemp, open, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"

export const command = "--internal-codex-token"
const host = "127.0.0.1"
const requestLimit = 65
const responseLimit = 64 * 1024
const timeout = 70_000
const capability = /^[0-9a-f]{64}$/

export function createCodexTokenBroker(resolve: (profile: string) => Promise<string>) {
  const tickets = new Map<string, Promise<string>>()
  const profiles = new Map<string, string>()
  const peers = new Set<Socket>()
  let closed = false
  let opening: Promise<number> | undefined
  let privateDirectory: Promise<string> | undefined
  const server = createServer((socket) => {
    if (closed || peers.size >= 32) return socket.destroy()
    peers.add(socket)
    socket.on("error", () => socket.destroy())
    socket.once("close", () => peers.delete(socket))
    socket.setTimeout(3000, () => socket.destroy())
    let input = ""
    const read = (chunk: Buffer) => {
      if (input.length + chunk.length > requestLimit) return socket.destroy()
      input += chunk.toString("ascii")
      const end = input.indexOf("\n")
      if (end === -1) return
      const profile = end === input.length - 1 && profiles.get(input.slice(0, end))
      if (!profile) return socket.end()
      socket.off("data", read)
      socket.pause()
      socket.setTimeout(timeout)
      void resolve(profile).then(
        (token) => {
          if (closed || Buffer.byteLength(token) > responseLimit || !token || /\s/.test(token)) return socket.destroy()
          socket.end(token)
        },
        // The launch and turn checks report the account error to Redcode. The command exports only a token.
        () => socket.end(),
      )
    }
    socket.on("data", read)
  })

  return {
    async arguments(profile: string) {
      if (closed) throw new Error("The Codex token broker is shutting down")
      opening ??= new Promise<number>((resolve, reject) => {
        server.once("error", reject)
        server.listen({ host, port: 0 }, () => {
          server.removeListener("error", reject)
          const address = server.address()
          if (typeof address === "object" && address) resolve(address.port)
          else reject(new Error("Could not bind the local Codex token broker"))
        })
      }).catch((error) => {
        opening = undefined
        throw error
      })
      const port = await opening
      if (closed) throw new Error("The Codex token broker is shutting down")
      let file = tickets.get(profile)
      if (!file) {
        file = (async () => {
          privateDirectory ??= mkdtemp(path.join(tmpdir(), "redcode-codex-auth-"))
          const directory = await privateDirectory
          const ticket = randomBytes(32).toString("hex")
          const filename = path.join(directory, profile)
          await writeFile(filename, ticket, { mode: 0o600, flag: "wx" })
          profiles.set(ticket, profile)
          return filename
        })()
        tickets.set(profile, file)
      }
      return [command, String(port), await file]
    },
    async close() {
      closed = true
      for (const peer of peers) peer.destroy()
      await opening?.catch(() => {})
      if (server.listening) await new Promise<void>((resolve) => server.close(() => resolve()))
      await Promise.allSettled(tickets.values())
      tickets.clear()
      profiles.clear()
      if (privateDirectory) {
        const directory = await privateDirectory.catch(() => undefined)
        if (directory) await rm(directory, { recursive: true, force: true })
      }
    },
  }
}

export async function readCodexToken(port: number, file: string) {
  if (!path.isAbsolute(file)) throw new Error("Invalid Codex token ticket path")
  const handle = await open(file, "r")
  const buffer = Buffer.alloc(requestLimit)
  const ticket = await handle
    .read(buffer)
    .then(({ bytesRead }) => buffer.toString("ascii", 0, bytesRead))
    .finally(() => handle.close())
  return new Promise<string>((resolve, reject) => {
    const unavailable = () => new Error("The selected Redcode ChatGPT connection could not supply a Codex token")
    if (!Number.isInteger(port) || port <= 0 || port > 65535 || !capability.test(ticket)) return reject(unavailable())
    const socket = connect({ host, port }, () => socket.write(`${ticket}\n`))
    const chunks: Buffer[] = []
    let bytes = 0
    socket.setTimeout(timeout, () => socket.destroy(unavailable()))
    socket.on("data", (chunk: Buffer) => {
      bytes += chunk.length
      if (bytes > responseLimit) return socket.destroy(unavailable())
      chunks.push(chunk)
    })
    socket.once("error", () => reject(unavailable()))
    socket.once("close", () => {
      const token = Buffer.concat(chunks).toString("utf8")
      if (!token || /\s/.test(token)) reject(unavailable())
      else resolve(token)
    })
  })
}
