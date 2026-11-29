import { createHash } from "node:crypto"
import { Schema } from "effect"
import type { ServerEndpoint, Storage } from "../sdk/main"

/** Account and conversation on this desktop. The managed server's loopback port may change across boots. */
export function profileKey(server: Pick<ServerEndpoint, "id" | "url" | "username" | "password">, sessionID: string) {
  const identity =
    server.id === "sidecar"
      ? [server.id]
      : [server.id, new URL(server.url).origin, server.username ?? (server.password ? "opencode" : null)]
  return createHash("sha256")
    .update(JSON.stringify([identity, sessionID]))
    .digest("hex")
}

const Profile = Schema.NullOr(Schema.String.check(Schema.isUUID()))

export function browserProfile(storage: Storage, key: string) {
  const stored = storage.store(`profile:${key}`, { schema: Profile, initial: null })
  return {
    get partition() {
      const id = stored.value
      return id ? `persist:redcode-browser-${id}` : undefined
    },
    enable: () => stored.set(crypto.randomUUID()),
    remove: () => storage.remove(`profile:${key}`),
  }
}
