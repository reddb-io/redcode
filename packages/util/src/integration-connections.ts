export * as IntegrationConnections from "./integration-connections.js"

/** How clients list an integration's connect methods and saved connections; shared by the TUI and the desktop app. */

type Connection = { type: "credential"; id: string; label: string } | { type: "env"; name: string }

/** The methods a person can start, keys last; environment discovery is not one. */
export function connectMethods<M extends { type: string }>(integration: { methods: ReadonlyArray<M> }) {
  return integration.methods
    .filter((method): method is Exclude<M, { type: "env" }> => method.type !== "env")
    .toSorted((a, b) => Number(a.type === "key") - Number(b.type === "key"))
}

export function modelAuthRoute(integrationID: string, method?: { type: string; id?: string }) {
  if ((integrationID === "openai" || integrationID === "anthropic") && method?.type === "key") return "api"
  if (
    integrationID === "openai" &&
    method?.type === "oauth" &&
    (method.id === "chatgpt-token-sharing" || method.id === "chatgpt-browser" || method.id === "chatgpt-headless")
  )
    return "chatgpt"
}

export const modelAuthRouteDescription = {
  api: "Direct model API · billed to your API account",
  chatgpt: "ChatGPT subscription · Redcode session",
} as const

export function modelAccountLabel(
  connections: ReadonlyArray<Connection> | undefined,
  ref?: { type: "credential"; id: string } | { type: "env"; name: string },
) {
  if (ref?.type === "env") return `$${ref.name}`
  if (!ref) return
  return connections?.find(
    (item): item is Extract<Connection, { type: "credential" }> => item.type === "credential" && item.id === ref.id,
  )?.label
}

export function executorAccountLabel(account?: { label?: string; method?: string; plan?: string }) {
  if (!account) return
  const method =
    account.method === "chatgpt"
      ? "ChatGPT"
      : account.method === "claude.ai"
        ? "Claude"
        : account.method === "api_key"
          ? "API key"
          : account.method
  const identity = [method, account.plan].filter(Boolean).join(" ")
  if (!account.label) return identity || undefined
  return identity ? `${account.label} (${identity})` : account.label
}

/** Saved credentials, the active one first. */
export function credentialConnections<C extends Connection>(integration: { connections: ReadonlyArray<C> }) {
  return integration.connections.filter(
    (connection): connection is Extract<C, { type: "credential" }> => connection.type === "credential",
  )
}

/** Every connection in words: credential labels and `$VARIABLE` names. */
export function connectionSummary(integration: { connections: ReadonlyArray<Connection> }) {
  return integration.connections
    .map((connection) => (connection.type === "credential" ? connection.label : `$${connection.name}`))
    .join(", ")
}
