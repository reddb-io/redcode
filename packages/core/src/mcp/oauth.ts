export * as McpOAuth from "./oauth.js"

import {
  auth,
  LATEST_PROTOCOL_VERSION,
  checkResourceAllowed,
  discoverOAuthServerInfo,
  extractWWWAuthenticateParams,
  parseErrorResponse,
  resourceUrlFromServerUrl,
  UnauthorizedError,
  type FetchLike,
  type OAuthClientProvider,
  type OAuthDiscoveryState,
  type StoredOAuthClientInformation,
  type StoredOAuthTokens,
} from "@modelcontextprotocol/client"
import {
  OAuthClientInformationSchema,
  OAuthMetadataSchema,
  OpenIdProviderDiscoveryMetadataSchema,
} from "@modelcontextprotocol/core"
import { Cause, Clock, Deferred, Effect } from "effect"
import type { ServerResponse } from "node:http"
import { ConfigMCP } from "@opencode/schema/config/mcp"
import { Credential } from "../credential.js"
import { OauthCallbackPage } from "../oauth/page.js"
import type { Integration } from "../integration.js"
import { ErrorSummary } from "../util/error-summary.js"

/** Client ID Metadata Document: servers that support CIMD accept this URL as the client_id without registration. */
export const CLIENT_METADATA_URL = "https://opencode.ai/oauth/opencode/client.json"

// Refresh tokens rotate, so concurrent refreshes of the same token share one request or the second gets invalid_grant.
const refreshes = new Map<string, ReturnType<FetchLike>>()

/** A network URL with credentials rejected and non-request fragments removed. */
export const networkURL = (input: string | URL, label: string = "MCP URL") => {
  const url = new URL(input)
  if (url.protocol !== "http:" && url.protocol !== "https:")
    throw new Error(`${label} must use http or https, received ${url.protocol}`)
  if (url.username || url.password) throw new Error(`${label} must not contain username or password userinfo`)
  url.hash = ""
  return url
}

const refreshKey = (url: string | URL, init: RequestInit | undefined) => {
  if (!(init?.body instanceof URLSearchParams) || init.body.get("grant_type") !== "refresh_token") return undefined
  return [String(url), init.body.get("client_id") ?? "", init.body.get("refresh_token") ?? ""].join("\u0000")
}

// Bun's and Node's fetch types both apply here and the SDK's FetchLike wants Bun's Response, so the
// overload is picked by annotation and clone() is pinned to the type it was called on.
// OAuth exchanges may carry client secrets, authorization codes and refresh tokens. Refuse redirects
// so an untrusted MCP endpoint cannot move those credentials (or the request body) to another origin.
const base: FetchLike = (url, init) =>
  fetch(networkURL(url, "MCP OAuth request URL"), { ...init, redirect: "error", timeout: false })
const share = (pending: ReturnType<FetchLike>) => pending.then((response) => response.clone() as typeof response)

const send: FetchLike = (url, init) => {
  const key = refreshKey(url, init)
  if (key === undefined) return base(url, init)
  const current = refreshes.get(key)
  if (current) return share(current)
  const pending = base(url, init).finally(() => {
    if (refreshes.get(key) === pending) refreshes.delete(key)
  })
  refreshes.set(key, pending)
  return share(pending)
}

const refreshScopes = new WeakMap<OAuthClientProvider, { scope?: string }>()
const providerCredentials = new WeakMap<OAuthClientProvider, Credential.ID>()
export const boundCredential = (provider: OAuthClientProvider) => providerCredentials.get(provider)

export const loggedFetch = (
  fields: { readonly server: string; readonly directory?: string },
  provider?: OAuthClientProvider,
) =>
  Effect.gen(function* () {
    const run = Effect.runPromiseWith(yield* Effect.context())
    const request: FetchLike = (url, init) => {
      const grant = init?.body instanceof URLSearchParams ? init.body.get("grant_type") : undefined
      const operation = grant === "refresh_token" ? "refresh" : grant === "authorization_code" ? "exchange" : undefined
      const started = Date.now()
      return run(
        Effect.gen(function* () {
          if (operation) yield* Effect.logInfo("mcp oauth request started")
          const response = yield* Effect.tryPromise({
            try: () => {
              if (operation !== "refresh" || !(init?.body instanceof URLSearchParams) || init.body.has("scope"))
                return send(url, init)
              const scope = provider && refreshScopes.get(provider)?.scope
              if (!scope) return send(url, init)
              const body = new URLSearchParams(init.body)
              body.set("scope", scope)
              return send(url, { ...init, body })
            },
            catch: (error) => error,
          })
          const result = { status: response.status, durationMs: Date.now() - started }
          if (operation && !response.ok) {
            const error = yield* Effect.tryPromise(async () => parseErrorResponse(await response.clone().text())).pipe(
              Effect.orElseSucceed(() => undefined),
            )
            yield* Effect.logWarning("mcp oauth request rejected", {
              ...result,
              error: error?.code,
              message: error?.message,
            })
          }
          if (operation && response.ok) {
            yield* Effect.logInfo("mcp oauth request succeeded", result)
          }
          if (!operation && (response.status === 401 || response.status === 403)) {
            yield* Effect.logWarning("mcp http authentication rejected", result)
          }
          return response
        }).pipe(
          Effect.onError((cause) => {
            if (init?.signal?.aborted) return Effect.logDebug("mcp http request aborted")
            return Effect.logWarning("mcp http request failed", {
              errors: ErrorSummary.from(Cause.squash(cause)),
              durationMs: Date.now() - started,
            })
          }),
          Effect.annotateLogs({
            ...fields,
            requestID: crypto.randomUUID(),
            origin: networkURL(url, "MCP request URL").origin,
            method: init?.method ?? "GET",
            ...(operation ? { operation } : {}),
          }),
        ),
      )
    }
    return request
  })

// A configured authorization server document stands in for RFC 9728 discovery: the SDK reuses this
// state instead of probing the resource server, whose well-known path may not exist.
export const configuredDiscovery = async (input: {
  readonly config: typeof ConfigMCP.Remote.Type
  readonly fetchFn: FetchLike
}): Promise<OAuthDiscoveryState | undefined> => {
  const configured = input.config.oauth ? input.config.oauth.auth_server_metadata_url : undefined
  const url = configured ? networkURL(configured, "MCP authorization metadata URL") : undefined
  if (!url) return undefined
  const response = await input.fetchFn(url, { headers: { accept: "application/json" } })
  if (!response.ok) throw new Error(`HTTP ${response.status} trying to load OAuth authorization server metadata`)
  const body = await response.json()
  const metadata = OAuthMetadataSchema.safeParse(body).data ?? OpenIdProviderDiscoveryMetadataSchema.parse(body)
  return {
    authorizationServerUrl: metadata.issuer,
    authorizationServerMetadata: metadata,
    resourceMetadata: { resource: resourceUrlFromServerUrl(input.config.url).toString() },
  }
}

export interface Store {
  readonly tokens: () => Promise<StoredOAuthTokens | undefined>
  readonly saveTokens: (tokens: StoredOAuthTokens) => Promise<void>
  readonly clientInformation: () => Promise<StoredOAuthClientInformation | undefined>
  readonly saveClientInformation: (info: StoredOAuthClientInformation) => Promise<void>
  readonly codeVerifier: () => Promise<string | undefined>
  readonly saveCodeVerifier: (verifier: string) => Promise<void>
}

export interface Options {
  readonly config: typeof ConfigMCP.Remote.Type
  readonly store: Store
  /** Absent on connect: the provider then refuses to register a client or redirect, ending in needs_auth. */
  readonly redirect?: {
    readonly url: string
    readonly state: string
    readonly open: (url: URL) => void | Promise<void>
  }
  readonly clientMetadataUrl?: string
  readonly discovery?: OAuthDiscoveryState
  readonly invalidate?: OAuthClientProvider["invalidateCredentials"]
}

export const provider = (options: Options): OAuthClientProvider => {
  const oauth = options.config.oauth || undefined
  const client = oauth?.client_id ? { client_id: oauth.client_id, client_secret: oauth.client_secret } : undefined
  const redirect = options.redirect
  // A missing redirectUrl selects the client-credentials grant in the SDK, so connect still names one.
  const redirectUrl = networkURL(
    redirect?.url ?? oauth?.redirect_uri ?? "http://127.0.0.1/callback",
    "MCP OAuth redirect URL",
  ).toString()
  const refuse = (what: string) => new UnauthorizedError(`MCP server "${options.config.url}" requires ${what}`)
  const identity = networkURL(options.config.url, "MCP server URL")
  let discovery: OAuthDiscoveryState | undefined = options.discovery
  const grant = { scope: oauth?.scope }
  const result: OAuthClientProvider = {
    redirectUrl,
    discoveryState: async () => {
      discovery ??= await configuredDiscovery({ config: options.config, fetchFn: send })
      return discovery
    },
    saveDiscoveryState: (state) => {
      discovery = state
    },
    // The SDK sends no RFC 8707 resource when the server publishes no resource metadata; some
    // authorization servers require one, so fall back to the configured URL.
    validateResourceURL: async (_serverUrl, resource) => {
      if (!resource) return identity
      if (!checkResourceAllowed({ requestedResource: identity, configuredResource: resource }))
        throw new Error(`Protected resource ${resource} does not cover ${identity}`)
      const canonical = networkURL(resource, "MCP protected resource URL")
      // The transport dials the configured URL with extra query parameters and some servers echo
      // that back as the resource. Query is transport detail, not identity: the token stays bound
      // to the configured URL so a later refresh names the same resource the login did.
      if (canonical.origin === identity.origin && canonical.pathname === identity.pathname) return identity
      return canonical
    },
    ...(options.clientMetadataUrl ? { clientMetadataUrl: options.clientMetadataUrl } : {}),
    ...(redirect ? { state: () => redirect.state } : {}),
    clientMetadata: {
      redirect_uris: [redirectUrl],
      client_name: "opencode",
      client_uri: "https://opencode.ai",
      grant_types: ["authorization_code", "refresh_token"],
      response_types: ["code"],
      token_endpoint_auth_method: client?.client_secret ? "client_secret_post" : "none",
      ...(oauth?.scope ? { scope: oauth.scope } : {}),
    },
    clientInformation: async () => {
      if (client) return client
      const stored = await options.store.clientInformation()
      if (!stored && !redirect) throw refuse("a login before it can register a client")
      return stored
    },
    saveClientInformation: (info) => options.store.saveClientInformation(info),
    tokens: async () => {
      const tokens = await options.store.tokens()
      grant.scope = tokens?.scope ?? oauth?.scope
      return tokens
    },
    saveTokens: (tokens) => options.store.saveTokens(tokens),
    redirectToAuthorization: (url) => {
      if (!redirect) throw refuse("user authorization")
      const target = networkURL(url, `MCP server "${options.config.url}" authorization URL`)
      const approved = discovery?.authorizationServerMetadata?.authorization_endpoint
      if (approved && target.origin !== networkURL(approved, "MCP authorization endpoint").origin)
        throw new Error(
          `MCP authorization redirect changed host from ${networkURL(approved).origin} to ${target.origin}`,
        )
      return redirect.open(target)
    },
    ...(options.invalidate ? { invalidateCredentials: options.invalidate } : {}),
    saveCodeVerifier: (verifier) => options.store.saveCodeVerifier(verifier),
    codeVerifier: async () => {
      const verifier = await options.store.codeVerifier()
      if (!verifier) throw new Error("Missing PKCE code verifier for MCP OAuth flow")
      return verifier
    },
  }
  refreshScopes.set(result, grant)
  return result
}

export const memoryStore = (): Store => {
  let tokens: StoredOAuthTokens | undefined
  let client: StoredOAuthClientInformation | undefined
  let verifier: string | undefined
  return {
    tokens: async () => tokens,
    saveTokens: async (value) => {
      tokens = value
    },
    clientInformation: async () => client,
    saveClientInformation: async (value) => {
      client = value
    },
    codeVerifier: async () => verifier,
    saveCodeVerifier: async (value) => {
      verifier = value
    },
  }
}

const storedClient = OAuthClientInformationSchema.passthrough()
export const clientFromCredential = (credential: Credential.OAuth): StoredOAuthClientInformation | undefined =>
  storedClient.safeParse(credential.metadata?.client).data

export const toCredential = (
  input: {
    readonly methodID: Integration.MethodID
    readonly serverUrl: string
    readonly tokens: StoredOAuthTokens
    readonly scope?: string
    readonly client: StoredOAuthClientInformation | undefined
  },
  now = Date.now(),
) =>
  Credential.OAuth.make({
    type: "oauth",
    methodID: input.methodID,
    access: input.tokens.access_token,
    refresh: input.tokens.refresh_token ?? "",
    // 0 is non-expiring; toTokens then omits expires_in so the SDK does not force a refresh.
    expires: input.tokens.expires_in ? now + input.tokens.expires_in * 1000 : 0,
    metadata: {
      serverUrl: input.serverUrl,
      tokenType: input.tokens.token_type,
      ...(input.tokens.scope || input.scope ? { scope: input.tokens.scope || input.scope } : {}),
      ...(input.tokens.issuer ? { issuer: input.tokens.issuer } : {}),
      ...(input.client ? { client: input.client } : {}),
    },
  })

export const toTokens = (credential: Credential.OAuth, now = Date.now()): StoredOAuthTokens => {
  const metadata = credential.metadata ?? {}
  return {
    access_token: credential.access,
    token_type: typeof metadata.tokenType === "string" ? metadata.tokenType : "Bearer",
    ...(credential.refresh ? { refresh_token: credential.refresh } : {}),
    ...(credential.expires ? { expires_in: Math.max(0, Math.floor((credential.expires - now) / 1000)) } : {}),
    ...(typeof metadata.scope === "string" ? { scope: metadata.scope } : {}),
    ...(typeof metadata.issuer === "string" ? { issuer: metadata.issuer } : {}),
  }
}

export const connectProvider = Effect.fnUntraced(function* (input: {
  readonly config: typeof ConfigMCP.Remote.Type
  readonly integrationID: Integration.ID
}) {
  const credentials = yield* Credential.Service
  const run = Effect.runPromiseWith(yield* Effect.context())
  const found = (yield* credentials.list(input.integrationID)).at(-1)
  if (!found || found.value.type !== "oauth") return provider({ config: input.config, store: memoryStore() })
  const id = found.id
  const issuer = found.value.metadata?.issuer
  const serverUrl = found.value.metadata?.serverUrl
  if (typeof issuer !== "string" || serverUrl !== input.config.url) {
    yield* Effect.logWarning("mcp oauth legacy credential requires a new login", {
      credentialID: id,
      reason: typeof issuer !== "string" ? "missing_issuer" : "server_changed",
    })
    yield* credentials.remove(id)
    return provider({ config: input.config, store: memoryStore() })
  }
  const methodID = found.value.methodID
  const read = async () => {
    const stored = await run(credentials.get(id))
    return stored?.value.type === "oauth" ? stored.value : undefined
  }
  // Refresh tokens rotate and the row is shared across connections. The SDK splits a refresh across
  // tokens()/network/saveTokens(), so keep the credential flock lease for that whole transaction.
  // The timeout is only a crash/net-error backstop; normal success and confirmed invalidation release immediately.
  let lease: { readonly release: Effect.Effect<void> } | undefined
  let leaseTimer: ReturnType<typeof setTimeout> | undefined
  const release = async () => {
    if (leaseTimer) clearTimeout(leaseTimer)
    leaseTimer = undefined
    const current = lease
    lease = undefined
    if (current) await run(current.release)
  }
  const acquire = async () => {
    if (lease || !credentials.lease) return
    lease = await run(credentials.lease(id))
    leaseTimer = setTimeout(() => void release(), 45_000)
    leaseTimer.unref?.()
  }
  const expiring = (value: Credential.OAuth, now: number) => value.expires !== 0 && value.expires <= now + 5 * 60_000
  // Only drop or replace the row while it still holds the token this provider presented.
  let presented = found.value.refresh
  const bound = provider({
    config: input.config,
    invalidate: async (scope) => {
      if (scope === "verifier" || scope === "discovery") return
      try {
        await acquire()
        const oauth = await read()
        if (!oauth || oauth.refresh !== presented) return
        await run(Effect.logWarning("mcp oauth credential invalidated", { credentialID: id, scope }))
        await run(credentials.remove(id))
      } finally {
        await release()
      }
    },
    store: {
      tokens: async () => {
        let oauth = await read()
        if (!oauth) return undefined
        let now = await run(Clock.currentTimeMillis)
        if (expiring(oauth, now)) {
          await acquire()
          oauth = await read()
          if (!oauth) {
            await release()
            return undefined
          }
          now = await run(Clock.currentTimeMillis)
        }
        presented = oauth.refresh
        return toTokens(oauth, now)
      },
      saveTokens: async (tokens) => {
        try {
          await acquire()
          const previous = await read()
          if (!previous || previous.refresh !== presented) return
          const value = toCredential(
            {
              methodID,
              serverUrl: networkURL(input.config.url).toString(),
              tokens:
                tokens.refresh_token || !previous.refresh ? tokens : { ...tokens, refresh_token: previous.refresh },
              scope: typeof previous.metadata?.scope === "string" ? previous.metadata.scope : undefined,
              client: clientFromCredential(previous),
            },
            await run(Clock.currentTimeMillis),
          )
          presented = value.refresh
          await run(credentials.update(id, { value }))
        } finally {
          await release()
        }
      },
      clientInformation: async () => {
        const oauth = await read()
        return oauth ? clientFromCredential(oauth) : undefined
      },
      saveClientInformation: async (client) => {
        try {
          await acquire()
          const oauth = await read()
          if (!oauth) return
          await run(credentials.update(id, { value: { ...oauth, metadata: { ...oauth.metadata, client } } }))
        } finally {
          await release()
        }
      },
      codeVerifier: async () => undefined,
      saveCodeVerifier: async () => {},
    },
  })
  providerCredentials.set(bound, id)
  return bound
})

export const authorize = (input: {
  readonly name: string
  readonly config: typeof ConfigMCP.Remote.Type
  readonly integrationID: Integration.ID
  readonly methodID: Integration.MethodID
}) =>
  Effect.gen(function* () {
    const fields = { server: input.name, methodID: input.methodID, oauthAttemptID: crypto.randomUUID() }
    const context = yield* Effect.context()
    const run = Effect.runPromiseWith(context)
    const runFork = Effect.runForkWith(context)
    const credentials = yield* Credential.Service
    const fetchFn = yield* loggedFetch({ server: input.name }).pipe(Effect.annotateLogs(fields))
    yield* Effect.logInfo("mcp oauth authorization started", fields)
    const oauth = input.config.oauth || undefined
    const store = memoryStore()
    // Reuse the client registered by an earlier login; the SDK discards it if the issuer changed.
    const previous = (yield* credentials.list(input.integrationID)).at(-1)?.value
    if (previous?.type === "oauth") {
      const client = clientFromCredential(previous)
      if (client) yield* Effect.promise(() => store.saveClientInformation(client))
    }
    const code = yield* Deferred.make<{ code: string; iss: string | undefined; response: ServerResponse }, Error>()
    const redirect = oauth?.redirect_uri ? networkURL(oauth.redirect_uri, "MCP OAuth redirect URL") : undefined
    const redirectPath = redirect?.pathname ?? "/callback"
    const state = Buffer.from(crypto.getRandomValues(new Uint8Array(32))).toString("base64url")

    // Lazy so runtimes without a loopback listener (workerd) never evaluate node:http.
    const { createServer } = yield* Effect.promise(() => import("node:http"))
    const server = createServer((request, response) => {
      const url = new URL(request.url ?? "/", "http://127.0.0.1")
      if (url.pathname !== redirectPath) {
        response.writeHead(404).end("Not found")
        return
      }
      const fail = (reason: string, failure: string) => {
        runFork(Effect.logWarning("mcp oauth callback rejected", { ...fields, reason: failure }))
        Effect.runSync(Deferred.fail(code, new Error(reason)))
        response
          .writeHead(400, { "Content-Type": "text/html" })
          .end(OauthCallbackPage.error(reason, { provider: input.name }))
      }
      const error = url.searchParams.get("error_description") ?? url.searchParams.get("error")
      if (error) return fail(error, "authorization_error")
      const returned = url.searchParams.get("state")
      const value = url.searchParams.get("code")
      // Browsers may probe the callback before an authorization redirect. Keep waiting for that redirect.
      if (returned === null && !value) {
        response
          .writeHead(400, { "Content-Type": "text/html" })
          .end(OauthCallbackPage.error("Missing authorization code", { provider: input.name }))
        return
      }
      if (returned !== state) return fail("OAuth state mismatch", "state_mismatch")
      if (!value) return fail("Missing authorization code", "missing_code")
      // The page waits for the token exchange so the browser never reports success for a rejected code.
      if (
        !Effect.runSync(
          Deferred.succeed(code, { code: value, iss: url.searchParams.get("iss") ?? undefined, response }),
        )
      )
        response.writeHead(409).end("OAuth callback already received")
    })

    // callback_port, else the port pinned by redirect_uri, else ephemeral; a mismatch strands the browser.
    const redirectPort = Number(redirect?.port) || undefined
    const port = yield* Effect.callback<number, Error>((resume) => {
      server.once("error", (error) => resume(Effect.fail(error)))
      server.listen(oauth?.callback_port ?? redirectPort ?? 0, "127.0.0.1", () => {
        const address = server.address()
        resume(
          address && typeof address === "object"
            ? Effect.succeed(address.port)
            : Effect.fail(new Error("Could not determine MCP OAuth callback port")),
        )
      })
    })
    yield* Effect.addFinalizer(() => Effect.sync(() => server.close()))

    // The server's 401 names where its resource metadata lives and which scopes it wants; without it
    // discovery can only guess the well-known path, which not every server layout answers.
    const challenge = yield* Effect.tryPromise((signal) =>
      fetchFn(input.config.url, {
        method: "POST",
        headers: {
          ...input.config.headers,
          "content-type": "application/json",
          accept: "application/json, text/event-stream",
        },
        body: JSON.stringify({
          jsonrpc: "2.0",
          id: 0,
          method: "initialize",
          params: { protocolVersion: LATEST_PROTOCOL_VERSION, capabilities: {}, clientInfo: { name: "opencode" } },
        }),
        signal,
      }),
    ).pipe(
      Effect.map((response) => extractWWWAuthenticateParams(response)),
      Effect.timeout("5 seconds"),
      Effect.orElseSucceed(() => ({ resourceMetadataUrl: undefined, scope: undefined })),
    )
    const resourceMetadataUrl = challenge.resourceMetadataUrl
    // CIMD needs the server to advertise it and accept public clients, and our published document only
    // lists the loopback redirect; a configured client_id always wins.
    const discovery = yield* Effect.tryPromise({
      try: async () =>
        (await configuredDiscovery({ config: input.config, fetchFn })) ??
        discoverOAuthServerInfo(input.config.url, { resourceMetadataUrl, fetchFn }),
      catch: (error) => (error instanceof Error ? error : new Error(String(error))),
    })
    const cimd =
      !oauth?.client_id &&
      !oauth?.redirect_uri &&
      discovery.authorizationServerMetadata?.client_id_metadata_document_supported === true &&
      (discovery.authorizationServerMetadata.token_endpoint_auth_methods_supported?.includes("none") ?? false)
    yield* Effect.logInfo("mcp oauth client registration selected", {
      ...fields,
      registration: oauth?.client_id ? "static" : cimd ? "cimd" : "dcr",
    })

    let authorizationUrl: URL | undefined
    const oauthProvider = provider({
      config: input.config,
      store,
      clientMetadataUrl: cimd ? CLIENT_METADATA_URL : undefined,
      discovery: { ...discovery, resourceMetadataUrl: resourceMetadataUrl?.toString() },
      redirect: {
        url: oauth?.redirect_uri ?? `http://127.0.0.1:${port}${redirectPath}`,
        state,
        open: (url) => {
          authorizationUrl = url
          return run(Effect.logInfo("mcp oauth awaiting authorization", fields))
        },
      },
    })

    const finalize = Effect.gen(function* () {
      const tokens = yield* Effect.promise(() => store.tokens())
      if (!tokens) return yield* Effect.fail(new Error(`MCP server "${input.name}" did not return OAuth tokens`))
      const client = yield* Effect.promise(() => store.clientInformation())
      yield* Effect.logInfo("mcp oauth authorization completed", {
        ...fields,
        hasRefreshToken: Boolean(tokens.refresh_token),
        expiresIn: tokens.expires_in,
      })
      return toCredential(
        {
          methodID: input.methodID,
          serverUrl: input.config.url,
          tokens,
          scope: authorizationUrl?.searchParams.get("scope") ?? oauth?.scope ?? challenge.scope,
          client,
        },
        yield* Clock.currentTimeMillis,
      )
    })

    yield* Effect.tryPromise({
      try: () => auth(oauthProvider, { serverUrl: input.config.url, scope: oauth?.scope ?? challenge.scope, fetchFn }),
      catch: (error) => (error instanceof Error ? error : new Error(String(error))),
    })

    if (!authorizationUrl)
      return yield* Effect.fail(new Error(`MCP server "${input.name}" did not provide an authorization URL`))

    const completed = yield* Deferred.make<Credential.OAuth, Error>()
    yield* Deferred.await(code).pipe(
      Effect.flatMap((value) => {
        const respond = (error?: string) =>
          Effect.sync(() =>
            value.response
              .writeHead(error ? 400 : 200, { "Content-Type": "text/html" })
              .end(
                error
                  ? OauthCallbackPage.error(error, { provider: input.name })
                  : OauthCallbackPage.success({ provider: input.name }),
              ),
          )
        return Effect.tryPromise({
          try: () =>
            auth(oauthProvider, {
              serverUrl: input.config.url,
              authorizationCode: value.code,
              iss: value.iss,
              scope: oauth?.scope ?? challenge.scope,
              fetchFn,
            }),
          catch: (error) => (error instanceof Error ? error : new Error(String(error))),
        }).pipe(
          Effect.flatMap(() => finalize),
          Effect.tap(() => respond()),
          Effect.tapError((error) => respond(error.message)),
          Effect.onInterrupt(() => Effect.sync(() => value.response.destroy())),
        )
      }),
      Effect.onErrorIf(
        (cause) => !Cause.hasInterruptsOnly(cause),
        (cause) =>
          Effect.logWarning("mcp oauth authorization failed", { errors: ErrorSummary.from(Cause.squash(cause)) }),
      ),
      Effect.annotateLogs(fields),
      Effect.exit,
      Effect.flatMap((exit) => Deferred.done(completed, exit)),
      Effect.forkScoped({ startImmediately: true }),
    )

    return {
      url: authorizationUrl.toString(),
      instructions: `Authorize ${input.name} in your browser. This window will close automatically.`,
      mode: "auto" as const,
      callback: Deferred.await(completed),
    }
  }).pipe(
    Effect.onError((cause) =>
      Effect.logWarning("mcp oauth authorization setup failed", {
        server: input.name,
        methodID: input.methodID,
        errors: ErrorSummary.from(Cause.squash(cause)),
      }),
    ),
  )
