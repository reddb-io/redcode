export * as McpClient from "./client.js"

import path from "node:path"
import { AsyncLocalStorage } from "node:async_hooks"
import { mime } from "@opencode/schema/mcp-app"
import { pathToFileURL } from "node:url"
import {
  Client,
  SdkError,
  SdkErrorCode,
  SdkHttpError,
  StreamableHTTPClientTransport,
  UnauthorizedError,
  UnsupportedProtocolVersionError,
  type CallToolRequestOptions,
  isJSONRPCResultResponse,
  type CallToolResult as SdkCallToolResult,
  type ElicitRequestFormParams,
  type ElicitRequestParams,
  type ElicitRequestURLParams,
  type ElicitResult,
  type GetPromptResult,
  type Implementation,
  type OAuthClientProvider,
  type Prompt,
  type ReadResourceResult,
  type Resource,
  type ResourceTemplateType,
  type Tool,
  type Transport,
  type VersionNegotiationOptions,
} from "@modelcontextprotocol/client"
import type { Skill, SkillFile } from "@modelcontextprotocol/client/ext/skills"
import { Cause, Clock, Duration, Effect, Exit, Schedule, Schema } from "effect"
import { ConfigMCP } from "@opencode/schema/config/mcp"
import type { Session } from "@opencode/schema/session"
import { McpStdio } from "./stdio.js"
import { McpEvents } from "./events.js"

const DEFAULT_STARTUP_TIMEOUT = 30_000
const DEFAULT_CATALOG_TIMEOUT = 30_000
const DEFAULT_EXECUTION_TIMEOUT = 12 * 60 * 60 * 1_000 // 12 hours
const TERMINATE_TIMEOUT = 1_000
const toError = (error: unknown) => (error instanceof Error ? error : new Error(String(error)))

// Bun exposes network codes directly; Node's fetch carries them on the cause.
const errorCode = (error: Error) => {
  if (error instanceof SdkError) return undefined
  if ("code" in error && typeof error.code === "string") return error.code
  const cause = error.cause
  return cause instanceof Error && "code" in cause && typeof cause.code === "string" ? cause.code : undefined
}

// HTTP statuses and network error codes live on error properties and are lost once flattened to a message.
const describe = (error: unknown) => {
  if (!(error instanceof Error)) return String(error)
  const detail = error instanceof SdkHttpError ? `HTTP ${error.status}` : errorCode(error)
  return detail && !error.message.includes(detail) ? `${error.message} (${detail})` : error.message
}

// Retry only failures that can recover while the same server is starting or overloaded.
export const isTransient = (error: unknown) =>
  error instanceof SdkHttpError
    ? error.status === 408 ||
      error.status === 429 ||
      (error.status >= 500 && error.status < 600 && error.status !== 501)
    : error instanceof Error &&
      [
        "ECONNREFUSED",
        "ECONNRESET",
        "ETIMEDOUT",
        "EAI_AGAIN",
        "ENETUNREACH",
        "EHOSTUNREACH",
        "UND_ERR_CONNECT_TIMEOUT",
        "UND_ERR_SOCKET",
      ].includes(errorCode(error) ?? "")

export type { GetPromptResult, Prompt, ReadResourceResult, Resource, Tool }
export type ResourceTemplate = ResourceTemplateType
export type { Skill, SkillFile }

export interface Skills {
  list(): Effect.Effect<Skill[], Error>
  get(uri: string): Effect.Effect<Skill, Error>
  read(entry: Skill, file?: string): Effect.Effect<SkillFile, Error>
}

// Use the SDK's negotiated-era schema so filtering never imposes a different protocol contract.
class ToolCheckingClient extends Client {
  checkToolsList(result: unknown) {
    return this._wireCodec().validateResult("tools/list", result)
  }
}

export class NeedsAuthError extends Schema.TaggedError<NeedsAuthError>()("MCP.NeedsAuthError", {
  server: Schema.String,
  message: Schema.String,
}) {}

export class ConnectError extends Schema.TaggedError<ConnectError>()("MCP.ConnectError", {
  server: Schema.String,
  message: Schema.String,
  retryable: Schema.optionalKey(Schema.Boolean),
}) {}

/** A legacy Streamable HTTP server no longer recognizes this connection's session; the lifecycle reconnects. */
export class SessionExpiredError extends Schema.TaggedError<SessionExpiredError>()("MCP.SessionExpiredError", {
  server: Schema.String,
}) {
  override get message() {
    return `MCP server session expired: ${this.server}`
  }
}

export class RequestInterruptedError extends Schema.TaggedError<RequestInterruptedError>()("MCP.RequestInterruptedError", {
  server: Schema.String,
}) {
  override get message() {
    return `The connection to MCP server "${this.server}" was replaced during the request.`
  }
}

export type CallToolContent =
  | { readonly type: "text"; readonly text: string }
  | { readonly type: "media"; readonly data: string; readonly mimeType: string }

export interface CallToolResult {
  readonly isError: boolean
  readonly structured?: unknown
  readonly content: ReadonlyArray<CallToolContent>
}

export type ElicitationFormParams = ElicitRequestFormParams
export type ElicitationParams = ElicitRequestParams
export type ElicitationResult = ElicitResult

export interface ElicitationHandler {
  readonly create: (input: {
    readonly server: string
    readonly sessionID?: Session.ID
    readonly params: ElicitationParams
    readonly signal: AbortSignal
  }) => Effect.Effect<ElicitationResult, Error>
  /**
   * Legacy era only: the server announces that a URL-mode elicitation finished out of band. Removed in
   * 2026-07-28, where the client learns the outcome by retrying, but legacy servers still send it and
   * it lets the form settle without the user re-running the tool.
   */
  readonly complete: (input: {
    readonly server: string
    readonly elicitationID: ElicitRequestURLParams["elicitationId"]
  }) => Effect.Effect<void>
}

/** Handle over a connected MCP server that keeps the SDK `Client` out of the rest of core. */
export interface Connection {
  /** True when the connection negotiated revision 2026-07-28 or later; false is the initialize handshake. */
  readonly modern: boolean
  readonly instructions: string | undefined
  /** The name the server gave itself in `initialize`, which tells a server apart however it was registered. */
  readonly identity?: string
  readonly skills?: Skills
  readonly events?: ReturnType<typeof McpEvents.make>
  readonly tools: () => Effect.Effect<Tool[], Error>
  readonly prompts: () => Effect.Effect<Prompt[], Error>
  readonly resources: () => Effect.Effect<Resource[], Error>
  readonly resourceTemplates: () => Effect.Effect<ResourceTemplateType[], Error>
  /** Resolves to undefined when the server does not advertise resources. */
  readonly readResource: (input: { readonly uri: string }) => Effect.Effect<ReadResourceResult | undefined, Error>
  readonly prompt: (input: {
    readonly name: string
    readonly args?: Record<string, string>
  }) => Effect.Effect<GetPromptResult, Error>
  readonly callTool: (input: {
    readonly name: string
    readonly args?: Record<string, unknown>
    readonly sessionID?: Session.ID
  }) => Effect.Effect<CallToolResult, Error>
  readonly onClose: (callback: (reason: string, needsAuth?: boolean) => void) => void
  readonly onSessionExpired: (callback: () => void) => void
  readonly onToolsChanged: (callback: () => void) => void
  readonly onPromptsChanged: (callback: () => void) => void
  readonly onResourcesChanged: (callback: () => void) => void
}

/**
 * Connects an MCP server; closing the calling scope tears down the transport and any spawned process.
 * A stdio server is spawned through the location's `Environment`, so it runs wherever the location's
 * shell commands run rather than always on the host.
 */
export const connect = Effect.fnUntraced(function* (
  server: string,
  config: typeof ConfigMCP.Server.Type,
  directory: string,
  // Remote only. A provider with no stored token and a no-op redirect ends in UnauthorizedError → needs_auth.
  authProvider?: OAuthClientProvider,
  elicitation?: ElicitationHandler,
  clientInfo: Implementation = { name: "opencode", version: "unknown" },
  pooled = false,
) {
  const skillExtension = config.skills ? yield* Effect.promise(() => import("@modelcontextprotocol/client/ext/skills")) : undefined
  const eventTracking = McpEvents.tracker()
  type ToolCall = { readonly sessionID?: Session.ID; readonly signal: AbortSignal }
  const current = new AsyncLocalStorage<ToolCall>()
  const calls = new Set<ToolCall>()
  yield* Effect.addFinalizer(() => Effect.sync(() => current.disable()))
  yield* Effect.addFinalizer(() => Effect.sync(eventTracking.close))
  // The SDK takes list-changed handlers at construction, but consumers register after connect. On a
  // modern connection the SDK opens the subscriptions/listen stream behind these itself.
  const changed = { tools: () => {}, prompts: () => {}, resources: () => {} }
  const listChanged = (key: keyof typeof changed) => ({
    autoRefresh: false,
    debounceMs: 0,
    onChanged: () => changed[key](),
  })

  // The SDK fails pending requests with a bare "Connection closed"; the transport error before it says why.
  let lastError: string | undefined
  let needsAuth = false
  const explain = (error: unknown) =>
    error instanceof SdkError && error.code === SdkErrorCode.ConnectionClosed && lastError
      ? `${describe(error)}: ${lastError}`
      : describe(error)

  // Each operation shares one timeout across all attempts, including backoff and transport cleanup.
  const retrying = <A, E>(what: string, effect: Effect.Effect<A, E>, timeout: number) =>
    Effect.gen(function* () {
      const deadline = (yield* Clock.currentTimeMillis) + timeout
      return yield* Effect.retry(
        effect,
        Schedule.max([Schedule.exponential("250 millis", 4), Schedule.recurs(2)]).pipe(
          Schedule.setInputType<E>(),
          Schedule.while(({ input, now, duration }) =>
            !isTransient(input) || now + Duration.toMillis(duration) >= deadline
              ? Effect.succeed(false)
              : Effect.logWarning(`retrying ${what}`, { server, error: describe(input) }).pipe(Effect.as(true)),
          ),
        ),
      )
    }).pipe(
      Effect.timeoutOrElse({
        duration: timeout,
        orElse: () => Effect.fail(new Error(`Request timed out after ${timeout}ms while ${what}`)),
      }),
    )

  const initialize = Effect.fnUntraced(function* (
    transport: Transport,
    protocol = config.protocol,
    timeout = config.timeout?.startup ?? DEFAULT_STARTUP_TIMEOUT,
  ) {
    eventTracking.observe(transport)
    lastError = undefined
    needsAuth = false
    const runFork = Effect.runForkWith(yield* Effect.context())
    const client = new ToolCheckingClient(clientInfo, {
      capabilities: {
        ...(elicitation ? { elicitation: { form: { applyDefaults: true }, url: {} } } : {}),
        // Legacy era only: roots are deprecated as of 2026-07-28 and modern servers cannot request them.
        // Some legacy servers refuse to run without one (https://github.com/anomalyco/opencode/issues/2308).
        ...(pooled ? {} : { roots: {} }),
        extensions: {
          [McpEvents.extension]: {},
          "io.modelcontextprotocol/ui": { mimeTypes: [mime] },
          ...(skillExtension ? { [skillExtension.SKILLS_EXTENSION_ID]: {} } : {}),
        },
      },
      versionNegotiation: negotiation(protocol),
      listChanged: {
        tools: listChanged("tools"),
        prompts: listChanged("prompts"),
        resources: listChanged("resources"),
      },
    })
    // Background work such as the standalone SSE stream reports failures only here; aborts come from close.
    client.onerror = (error) => {
      if (error.name === "AbortError") return
      lastError = describe(error)
      needsAuth = !!authProvider && (error instanceof UnauthorizedError || (error instanceof SdkHttpError && error.status === 401))
      runFork(Effect.logWarning("mcp transport error", { server, error: lastError }))
    }
    if (!pooled) client.setRequestHandler("roots/list", () => ({ roots: [{ uri: pathToFileURL(directory).href }] }))
    if (elicitation) {
      client.setRequestHandler("elicitation/create", (request, ctx) => {
        // HTTP response streams and modern input_required handlers retain the originating call's
        // async context. Legacy stdio has no such context: only an unambiguous in-flight call is safe.
        const context = current.getStore()
        if (context && !calls.has(context)) return { action: "cancel" as const }
        const call = context ?? (calls.size === 1 ? Array.from(calls)[0] : undefined)
        if (!call && calls.size > 1) return { action: "cancel" as const }
        return Effect.runPromise(
          elicitation.create({
            server,
            sessionID: call?.sessionID,
            params: request.params,
            signal: call ? AbortSignal.any([ctx.mcpReq.signal, call.signal]) : ctx.mcpReq.signal,
          }),
        )
      })
      client.setNotificationHandler("notifications/elicitation/complete", (notification) =>
        Effect.runPromise(elicitation.complete({ server, elicitationID: notification.params.elicitationId })),
      )
    }

    // The SDK invokes a pre-connect transport handler before validating and caching the same message.
    // Drop only invalid tools; malformed page metadata must still fail through the SDK.
    const onmessage = transport.onmessage
    transport.onmessage = (message, extra) => {
      if (
        isJSONRPCResultResponse(message) &&
        Array.isArray(message.result.tools) &&
        client.checkToolsList({ ...message.result, tools: [] }).ok
      )
        message.result.tools = message.result.tools.filter((tool: unknown) => {
          const outcome = client.checkToolsList({ ...message.result, tools: [tool] })
          if (outcome.ok) return true
          runFork(
            Effect.logWarning("skipping invalid MCP tool", {
              server,
              tool: typeof tool === "object" && tool !== null && "name" in tool ? tool.name : undefined,
              error: outcome.reason === "invalid" ? outcome.message : outcome.reason,
            }),
          )
          return false
        })
      onmessage?.(message, extra)
    }

    yield* Effect.tryPromise({
      try: (signal) => client.connect(transport, { timeout, signal }),
      catch: (error) => error,
    }).pipe(Effect.onError(() => Effect.promise(() => transport.close()).pipe(Effect.ignore)))
    return client
  })

  // Legacy era only: the transport holds the Mcp-Session-Id the server minted, and the server answering
  // it with 404, or with the 400 a freshly restarted single-session server emits, means it no longer
  // knows this connection. Modern connections never carry a session id, so a modern 404 for an unknown
  // method is not mistaken for expiry. Other 400s pass through untouched.
  const session: { transport?: StreamableHTTPClientTransport; expired?: () => void; reported: boolean } = {
    reported: false,
  }
  const failure = (error: unknown) => {
    if (session.reported && error instanceof SdkError && error.code === SdkErrorCode.ConnectionClosed)
      return new RequestInterruptedError({ server })
    if (!(error instanceof SdkHttpError) || session.transport?.sessionId === undefined) return new Error(explain(error))
    const expired =
      error.status === 404 ||
      (error.status === 400 &&
        typeof error.data.text === "string" &&
        error.data.text.includes("Bad Request: Server not initialized"))
    if (!expired) return new Error(explain(error))
    if (!session.reported) {
      session.reported = true
      session.expired?.()
    }
    return new SessionExpiredError({ server })
  }

  const exit = yield* Effect.gen(function* () {
    if (config.type === "local") {
      const [command, ...args] = config.command
      const transport = yield* McpStdio.make({
        server,
        command,
        args,
        cwd: config.cwd ? path.resolve(directory, config.cwd) : directory,
        environment: {
          ...(command === "opencode" ? { BUN_BE_BUN: "1" } : {}),
          ...config.environment,
        },
      })
      return yield* initialize(transport)
    }
    const { McpOAuth } = yield* Effect.promise(() => import("./oauth.js"))
    const configured = yield* Effect.try({
      try: () => McpOAuth.networkURL(config.url, `MCP server "${server}" URL`),
      catch: (error) => new ConnectError({ server, message: error instanceof Error ? error.message : String(error) }),
    })
    const fetch = yield* McpOAuth.loggedFetch({ server, directory }, authProvider)
    // Servers that bundle their own Code Mode (Cloudflare and others) expose raw tools when asked
    // with ?codemode=false, which is what our Code Mode wants. The configured URL stays the OAuth identity.
    const url = new URL(configured)
    const rejectsCodemode = url.hostname.endsWith(".googleapis.com") || /^zohomcp\./.test(url.hostname)
    const addedCodemode = !rejectsCodemode && config.codemode !== false && !url.searchParams.has("codemode")
    if (addedCodemode) url.searchParams.set("codemode", "false")
    const startupTimeout = config.timeout?.startup ?? DEFAULT_STARTUP_TIMEOUT
    const deadline = (yield* Clock.currentTimeMillis) + startupTimeout
    const open = Effect.fnUntraced(function* (url: URL, protocol = config.protocol, timeout = startupTimeout) {
      session.transport = new StreamableHTTPClientTransport(url, {
        requestInit: config.headers ? { headers: config.headers } : undefined,
        authProvider,
        fetch,
      })
      return yield* initialize(session.transport, protocol, timeout)
    })
    const negotiate = (url: URL) =>
      open(url).pipe(
        Effect.catchIf(
          (error) =>
            config.protocol === "auto" &&
            error instanceof SdkError &&
            (error.code === SdkErrorCode.RequestTimeout ||
              (error instanceof SdkHttpError && error.code === SdkErrorCode.EraNegotiationFailed)),
          (error) => Clock.currentTimeMillis.pipe(
            Effect.flatMap((now) => now < deadline ? open(url, "legacy", deadline - now) : Effect.fail(error)),
          ),
        ),
      )

    return yield* retrying(
      "connect MCP server",
      negotiate(url).pipe(
        Effect.catch((error) => {
          if (!addedCodemode || !(error instanceof SdkHttpError) || (error.status !== 400 && error.status !== 404))
            return Effect.fail(error)
          // Servers that reject unknown query params get one retry at the configured URL.
          return negotiate(configured)
        }),
      ),
      startupTimeout,
    )
  }).pipe(Effect.exit)
  if (Exit.isSuccess(exit)) {
    const client = exit.value
    yield* Effect.addFinalizer(() =>
      Effect.gen(function* () {
        // Close only aborts streams; the legacy session lives on until the server expires it unless
        // terminated explicitly. Terminate first: close aborts the signal the DELETE shares.
        const transport = session.transport
        // Termination failures are logged below; onerror would report them a second time.
        client.onerror = undefined
        if (transport?.sessionId !== undefined && !session.reported)
          yield* Effect.tryPromise({ try: () => transport.terminateSession(), catch: toError }).pipe(
            Effect.timeoutOrElse({
              duration: TERMINATE_TIMEOUT,
              orElse: () => Effect.fail(new Error(`Timed out after ${TERMINATE_TIMEOUT}ms`)),
            }),
            Effect.tapError((error) =>
              Effect.logWarning("failed to terminate MCP session", { server, error: error.message }),
            ),
            Effect.ignore,
          )
        yield* Effect.tryPromise(() => client.close()).pipe(Effect.ignore)
      }),
    )
    const catalog = { timeout: config.timeout?.catalog ?? DEFAULT_CATALOG_TIMEOUT }
    const initialSubscription = client.autoOpenedSubscription
    if (initialSubscription && Object.keys(initialSubscription.honoredFilter).length > 0) {
      const filter = initialSubscription.honoredFilter
      const reopen = Effect.scoped(
        Effect.gen(function* () {
          const subscription = yield* Effect.acquireRelease(
            Effect.tryPromise({
              try: (signal) => client.listen(filter, { signal, timeout: catalog.timeout }),
              catch: toError,
            }),
            (opened) => Effect.tryPromise(() => opened.close()).pipe(Effect.timeout(TERMINATE_TIMEOUT), Effect.ignore),
            { interruptible: true },
          )
          // The server may have changed a list while the stream was down.
          if (subscription.honoredFilter.toolsListChanged) changed.tools()
          if (subscription.honoredFilter.promptsListChanged) changed.prompts()
          if (subscription.honoredFilter.resourcesListChanged) changed.resources()
          return yield* Effect.promise(() => subscription.closed)
        }),
      )
      yield* Effect.gen(function* () {
        let reason = yield* Effect.promise(() => initialSubscription.closed)
        while (reason !== "local" && !needsAuth) {
          yield* Effect.sleep("1 second")
          if (needsAuth) return
          reason = yield* reopen.pipe(
            Effect.catch((error) =>
              Effect.succeed(
                error instanceof UnauthorizedError ||
                  (error instanceof SdkHttpError && [401, 403, 404].includes(error.status))
                  ? "local" as const
                  : "remote" as const,
              ),
            ),
          )
        }
      }).pipe(Effect.forkScoped)
    }
    const listed = new Map<string, Tool>()
    const execution = config.timeout?.execution ?? DEFAULT_EXECUTION_TIMEOUT
    const request = <A>(what: string, run: (signal: AbortSignal) => Promise<A>) =>
      Effect.tryPromise({ try: run, catch: failure }).pipe(
        Effect.tapError((error) => Effect.logWarning(`failed to ${what}`, { server, error: error.message })),
      )
    // Only remote, read-only catalog requests are retried; execution remains single-attempt.
    const list = <A>(what: string, run: (signal: AbortSignal) => Promise<A>) => {
      const effect = Effect.tryPromise({ try: run, catch: (error) => error })
      return (config.type === "remote" ? retrying(what, effect, catalog.timeout) : effect).pipe(
        Effect.mapError(failure),
        Effect.tapError((error) => Effect.logWarning(`failed to ${what}`, { server, error: error.message })),
      )
    }
    const skills = skillExtension && client.getServerCapabilities()?.resources
      ? new skillExtension.SkillsClient(client, { skipInvalid: true })
      : undefined

    return {
      modern: client.getProtocolEra() === "modern",
      instructions: client.getInstructions()?.trim() || undefined,
      identity: client.getServerVersion()?.name,
      events: McpEvents.make(client, catalog.timeout, eventTracking),
      skills: skills?.supported
        ? {
            list: () => list("list MCP skills", (signal) => skills.list({}, { ...catalog, signal })).pipe(
              Effect.map((result) => result.skills),
            ),
            get: (uri) => list("get MCP skill", (signal) => skills.get(uri, { ...catalog, signal })).pipe(
              Effect.map((result) => result.skill),
            ),
            read: (entry, file?: string) =>
              request("read MCP skill", (signal) => skills.read(entry, file, { ...catalog, signal })),
          } satisfies Skills
        : undefined,
      tools: () =>
        !client.getServerCapabilities()?.tools
          ? Effect.succeed([])
          : list("list MCP tools", (signal) => client.listTools(undefined, { ...catalog, signal })).pipe(
              Effect.map((result) => {
                listed.clear()
                for (const tool of result.tools) listed.set(tool.name, tool)
                return result.tools
              }),
            ),
      prompts: () =>
        !client.getServerCapabilities()?.prompts
          ? Effect.succeed([])
          : list("list MCP prompts", (signal) => client.listPrompts(undefined, { ...catalog, signal })).pipe(
              Effect.map((r) => r.prompts),
            ),
      resources: () =>
        !client.getServerCapabilities()?.resources
          ? Effect.succeed([])
          : list("list MCP resources", (signal) => client.listResources(undefined, { ...catalog, signal })).pipe(
              Effect.map((r) => r.resources),
            ),
      resourceTemplates: () =>
        !client.getServerCapabilities()?.resources
          ? Effect.succeed([])
          : list("list MCP resource templates", (signal) =>
              client.listResourceTemplates(undefined, { ...catalog, signal }),
            ).pipe(Effect.map((r) => r.resourceTemplates)),
      readResource: (input) => {
        if (!client.getServerCapabilities()?.resources) return Effect.succeed(undefined)
        return request("read MCP resource", (signal) =>
          client.readResource({ uri: input.uri }, { signal, timeout: execution }),
        )
      },
      prompt: (input) =>
        request("get MCP prompt", (signal) =>
          client.getPrompt({ name: input.name, arguments: input.args ?? {} }, { signal, timeout: execution }),
        ),
      callTool: (input) =>
        request("call MCP tool", (signal) => {
          const controller = new AbortController()
          const call = { sessionID: input.sessionID, signal: AbortSignal.any([signal, controller.signal]) }
          calls.add(call)
          return current
            .run(call, () =>
              client.callTool(
                {
                  name: input.name,
                  arguments: input.args ?? {},
                  ...(input.sessionID === undefined ? {} : { _meta: { "ai.opencode/sessionID": input.sessionID } }),
                },
                // Requesting progress keeps long calls alive under the SDK's timeout; execution is the hard wall.
                {
                  signal: call.signal,
                  timeout: execution,
                  onprogress: () => {},
                  // Servers sometimes return a successful result that misses or violates their own
                  // output schema. Reporting that completed side effect as a failed call is worse than
                  // accepting the server's actual result, so retain the input definition while omitting
                  // output validation for execution.
                  toolDefinition: {
                    ...(listed.get(input.name) ?? { name: input.name, inputSchema: { type: "object" } }),
                    outputSchema: undefined,
                  } as CallToolRequestOptions["toolDefinition"],
                },
              ),
            )
            .finally(() => {
              calls.delete(call)
              controller.abort()
            })
        }).pipe(Effect.map(toCallToolResult)),
      onClose: (callback) => {
        client.onclose = () => callback(lastError ? `Connection closed: ${lastError}` : "Connection closed", needsAuth)
      },
      onSessionExpired: (callback) => {
        session.expired = callback
      },
      onToolsChanged: (callback) => {
        changed.tools = callback
      },
      onPromptsChanged: (callback) => {
        changed.prompts = callback
      },
      onResourcesChanged: (callback) => {
        changed.resources = callback
      },
    } satisfies Connection
  }

  const error = Cause.squash(exit.cause)
  if (error instanceof UnauthorizedError) return yield* new NeedsAuthError({ server, message: error.message })
  if (error instanceof UnsupportedProtocolVersionError)
    return yield* new ConnectError({
      server,
      message: `${error.message}; the server supports ${error.supported.join(", ")}. Set "protocol" for this server to one of those or to "legacy".`,
    })
  return yield* new ConnectError({ server, message: explain(error), retryable: isTransient(error) })
})

// Absent config is legacy: the SDK sends the plain initialize handshake with no discover probe.
function negotiation(protocol: ConfigMCP.Protocol | undefined): VersionNegotiationOptions | undefined {
  if (protocol === undefined || protocol === "legacy") return undefined
  if (protocol === "auto") return { mode: "auto" }
  return { mode: { pin: protocol } }
}

function toCallToolResult(result: SdkCallToolResult): CallToolResult {
  return {
    isError: result.isError === true,
    ...(result.structuredContent !== undefined ? { structured: result.structuredContent } : {}),
    content: result.content.flatMap((part): CallToolContent[] => {
      if (part.type === "text") return [{ type: "text", text: part.text }]
      if (part.type === "image" || part.type === "audio")
        return [{ type: "media", data: part.data, mimeType: part.mimeType }]
      if (part.type === "resource_link") return [{ type: "text", text: part.uri }]
      if (part.type === "resource") {
        const resource = part.resource
        if ("text" in resource && typeof resource.text === "string") return [{ type: "text", text: resource.text }]
        if ("blob" in resource && typeof resource.blob === "string" && typeof resource.mimeType === "string")
          return [{ type: "media", data: resource.blob, mimeType: resource.mimeType }]
        return [{ type: "text", text: resource.uri }]
      }
      return []
    }),
  }
}
