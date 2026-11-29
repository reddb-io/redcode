import type { IntegrationOAuthMethodRegistration } from "@opencode/plugin/effect/integration"
import type { Context } from "@opencode/plugin/effect/plugin"
import { define } from "@opencode/plugin/effect/plugin"
import { Clock, Deferred, Effect, Fiber, Option, Result, Schedule, Schema, Stream } from "effect"
import { HttpClient, HttpClientRequest, HttpClientResponse } from "effect/unstable/http"
import type { Server, ServerResponse } from "node:http"
import { createHash } from "node:crypto"
import { decodeJwt } from "jose"
import { App } from "../../app.js"
import { Credential } from "../../credential.js"
import { Bus } from "../../bus.js"
import { Integration } from "../../integration.js"
import { IntegrationConnection } from "../../integration/connection.js"
import { Model } from "../../model.js"
import { OauthCallbackPage } from "../../oauth/page.js"
import { Provider } from "../../provider.js"
import { SessionStore } from "../../session/store.js"
import type { PluginInternal } from "../internal.js"

// First-time sign-in registers a user-owned client; OpenAI returns its issued client ID on the callback.
const registrationClientID = "dynamic_agent_client"
const agentName = "Redcode"
const issuer = "https://auth.openai.com"
const tokenURL = `${issuer}/api/accounts/oauth/token`
const resource = "https://api.openai.com/v1"
const tokenSharingScope = "chatgpt.tokens.use.direct"
const providerID = Provider.ID.openai
const integrationID = Integration.ID.make("openai")
const methodID = Integration.MethodID.make("chatgpt-token-sharing")

export function chatGPTProfile(value: Credential.Value) {
  if (value.type !== "oauth" || value.methodID !== methodID) return
  const metadata = Option.getOrUndefined(decodeMetadata(value.metadata))
  if (!metadata?.clientID) return
  try {
    // Stored access tokens came from the token endpoint. Read the stable identity, including for expired tokens.
    const { sub } = decodeJwt(value.access)
    if (sub) return createHash("sha256").update(JSON.stringify([metadata.clientID, sub])).digest("hex")
  } catch {
    return
  }
}

export const resolveChatGPTAccess = Effect.fnUntraced(function* (
  credentials: Credential.Interface,
  saved: Credential.Info,
  profile: string,
  app: App.Info,
  http: HttpClient.HttpClient,
) {
  const changed = () => new Error("This ChatGPT account changed or was disconnected. Reconnect the original account to resume.")
  if (saved.integrationID !== integrationID || chatGPTProfile(saved.value) !== profile) return yield* Effect.fail(changed())
  const value = yield* Integration.resolveOAuthCredential(credentials, saved, (current) =>
    Effect.gen(function* () {
      if (chatGPTProfile(current) !== profile) return yield* Effect.fail(changed())
      const next = yield* refresh(current, app, http)
      if (chatGPTProfile(next) !== profile) return yield* Effect.fail(changed())
      return next
    }),
  )
  if (!value || chatGPTProfile(value) !== profile) return yield* Effect.fail(changed())
  return value.access
})
const modelCacheKey = (connection: Parameters<typeof IntegrationConnection.key>[0], clientID: string) =>
  `models:v2:${IntegrationConnection.key(connection)}:${clientID}`
const catalogMaxAge = 5 * 60_000
const nonRetryableSharingCodes = [
  "subscription_sharing_usage_limit_exceeded",
  "subscription_sharing_user_not_eligible",
  "subscription_sharing_unsupported_capability",
  "subscription_sharing_route_not_supported",
  "subscription_sharing_invalid_user",
  "chatpass_v2_scope_not_authorized",
  "chatpass_v2_invalid_authorization_context",
]
type Pkce = {
  verifier: string
  challenge: string
}

const TokenResponse = Schema.Struct({
  access_token: Schema.NonEmptyString,
  refresh_token: Schema.NonEmptyString,
  id_token: Schema.optional(Schema.String),
  expires_in: Schema.optional(Schema.Finite),
  scope: Schema.optional(Schema.String),
  earliest_refresh_at: Schema.optional(Schema.Union([Schema.Finite, Schema.String])),
})
type TokenResponse = typeof TokenResponse.Type

const invalidRefreshCodes = new Set([
  "invalid_grant",
  "invalid_refresh_token",
  "token_expired",
  "refresh_token_expired",
  "refresh_token_invalidated",
  "refresh_token_reused",
])
const TokenErrorResponse = Schema.Struct({
  error: Schema.optional(Schema.Union([Schema.String, Schema.Struct({ code: Schema.optional(Schema.String) })])),
})

const RemoteModel = Schema.Struct({
  slug: Schema.String,
  display_name: Schema.String,
  visibility: Schema.String,
  supported_in_api: Schema.optional(Schema.Boolean),
  context_window: Schema.optional(Schema.Int.check(Schema.isGreaterThan(1))),
  input_modalities: Schema.optional(Schema.Array(Schema.String)),
  supported_reasoning_levels: Schema.optional(Schema.Array(Schema.Struct({ effort: Schema.String }))),
})
type RemoteModel = typeof RemoteModel.Type
const RemoteModels = Schema.Struct({ models: Schema.Array(RemoteModel) })
const decodeModelCache = Schema.decodeUnknownOption(
  Schema.Struct({
    updatedAt: Schema.Number,
    models: Schema.Array(RemoteModel),
  }),
)

class CatalogError extends Schema.TaggedError<CatalogError>()("ChatGPT.CatalogError", {
  message: Schema.String,
  httpStatus: Schema.optional(Schema.Number),
  code: Schema.optional(Schema.String),
  requestID: Schema.optional(Schema.String),
}) {}

class TokenError extends Schema.TaggedError<TokenError>()("ChatGPT.TokenError", {
  message: Schema.String,
  httpStatus: Schema.Number,
  code: Schema.optional(Schema.String),
  requestID: Schema.optional(Schema.String),
}) {}

// Credential metadata is merged into provider settings; these keys are not OpenAI request options.
const decodeMetadata = Schema.decodeUnknownOption(
  Schema.Struct({
    clientID: Schema.String,
    scopes: Schema.optional(Schema.Array(Schema.String)),
    models: Schema.optional(Schema.Array(RemoteModel)),
    earliestRefreshAt: Schema.optional(Schema.Finite),
  }),
)

const signIn = (
  app: App.Info,
  savedClientID: () => string | undefined,
  storage: Context["storage"],
  http: HttpClient.HttpClient,
) =>
  ({
    integrationID,
    method: {
      id: methodID,
      type: "oauth",
      label: "Sign in with ChatGPT",
    },
    authorize: () =>
      Effect.gen(function* () {
        const storedHostID = yield* storage.get("chatgpt-agent-host-id")
        const hostID = typeof storedHostID === "string" ? storedHostID : `urn:uuid:${crypto.randomUUID()}`
        if (typeof storedHostID !== "string") yield* storage.set("chatgpt-agent-host-id", hostID)
        const pkce = yield* Effect.promise(generatePKCE)
        const state = randomValue()
        const nonce = randomValue()
        const savedID = savedClientID()
        const received = yield* Deferred.make<{ code: string; clientID?: string; response: ServerResponse }, Error>()
        // Lazy so runtimes without a loopback listener (workerd) never evaluate node:http.
        const { createServer } = yield* Effect.promise(() => import("node:http"))
        const server = createServer((request, response) => {
          const url = new URL(request.url ?? "/", "http://127.0.0.1")
          if (url.pathname !== "/auth/callback") {
            response.writeHead(404).end("Not found")
            return
          }
          const error = url.searchParams.get("error_description") ?? url.searchParams.get("error")
          const authorizationCode = url.searchParams.get("code")
          if (error) {
            Effect.runFork(respond(response, error).pipe(Effect.andThen(Deferred.fail(received, new Error(error)))))
            return
          }
          if (!authorizationCode || url.searchParams.get("state") !== state) {
            const message = authorizationCode ? "Invalid OAuth state" : "Missing authorization code"
            Effect.runFork(respond(response, message).pipe(Effect.andThen(Deferred.fail(received, new Error(message)))))
            return
          }
          if (
            !Effect.runSync(
              Deferred.succeed(received, {
                code: authorizationCode,
                clientID: url.searchParams.get("client_id") ?? undefined,
                response,
              }),
            )
          )
            response.writeHead(409).end("OAuth callback already received")
        })
        const port = yield* listen(server)
        yield* Effect.addFinalizer(() => Effect.sync(() => server.close()))
        const redirect = `http://127.0.0.1:${port}/auth/callback`
        return {
          mode: "auto" as const,
          url: authorizeURL(redirect, pkce, state, nonce, savedID, hostID),
          instructions: "Complete authorization in your browser. This window will close automatically.",
          callback: Effect.gen(function* () {
            const result = yield* Deferred.await(received)
            return yield* Effect.gen(function* () {
              // Reauthorization callbacks may omit the client ID; reuse the one this attempt started with.
              if (savedID && result.clientID && result.clientID !== savedID)
                return yield* Effect.fail(
                  new Error("ChatGPT returned a different client than this connection. Connect again."),
                )
              const clientID = savedID ?? result.clientID
              if (!clientID)
                return yield* Effect.fail(new Error("ChatGPT sign-in did not return a client ID. Connect again."))
              const tokens = yield* exchange(result.code, clientID, redirect, pkce, app, http)
              if (!tokens.scope?.split(" ").includes(tokenSharingScope))
                return yield* Effect.fail(
                  new Error(
                    "ChatGPT sign-in finished without token sharing. Sign in again and allow token sharing, or connect OpenAI with an API key.",
                  ),
                )
              if (!tokens.id_token) return yield* Effect.fail(new Error("ChatGPT sign-in did not return an ID token."))
              yield* verifyIDToken(tokens.id_token, clientID, nonce)
              return credential(tokens, clientID)
            }).pipe(
              Effect.tap(() => respond(result.response)),
              Effect.tapError((error) =>
                respond(result.response, error instanceof Error ? error.message : "ChatGPT sign-in failed"),
              ),
              Effect.onInterrupt(() => Effect.sync(() => result.response.destroy())),
            )
          }),
        }
      }),
    refresh: (value) => refresh(value, app, http),
  }) satisfies IntegrationOAuthMethodRegistration

function respond(response: ServerResponse, error?: string) {
  return Effect.callback<void>((resume) => {
    // Bun can close an idle connection before the browser receives a finished response.
    const socket = response.socket
    if (!socket || socket.destroyed) return resume(Effect.void)
    const done = () => {
      socket.off("close", done)
      response.off("error", done)
      resume(Effect.void)
    }
    socket.once("close", done)
    response.once("error", done)
    response
      .writeHead(error ? 400 : 200, { "Content-Type": "text/html", Connection: "close" })
      .end(
        error
          ? OauthCallbackPage.error(error, { provider: "ChatGPT" })
          : OauthCallbackPage.success({ provider: "ChatGPT" }),
      )
    return Effect.sync(() => {
      socket.off("close", done)
      response.off("error", done)
      response.destroy()
    })
  })
}

function listen(server: Server) {
  return Effect.callback<number, Error>((resume) => {
    const onError = (error: Error) => resume(Effect.fail(error))
    server.once("error", onError)
    server.listen(0, "127.0.0.1", () => {
      server.off("error", onError)
      const address = server.address()
      if (!address || typeof address === "string") return resume(Effect.fail(new Error("Missing OAuth callback port")))
      resume(Effect.succeed(address.port))
    })
  })
}

export const ChatGPTPlugin = define({
  id: "opencode.provider.chatgpt",
  effect: Effect.fn(function* (ctx) {
    const bus = yield* Bus.Service
    const credentials = yield* Credential.Service
    const sessions = yield* SessionStore.Service
    const http = yield* HttpClient.HttpClient
    const scope = yield* Effect.scope
    const refreshes = new Map<string, Fiber.Fiber<void, CatalogError>>()
    let chatgpt: Credential.OAuth | undefined
    let source: Effect.Success<ReturnType<typeof ctx.integration.connection.active>>
    let available: ReadonlyArray<RemoteModel> | undefined
    let catalog: Provider.Catalog | undefined

    const load = Effect.fn("ChatGPTPlugin.load")(function* () {
      const connection = yield* ctx.integration.connection.active(integrationID)
      const saved =
        connection?.type === "credential" ? yield* credentials.get(Credential.ID.make(connection.id)) : undefined
      const credential = saved?.value
      if (
        IntegrationConnection.key(connection) !==
        IntegrationConnection.key(yield* ctx.integration.connection.active(integrationID))
      )
        return
      chatgpt = credential?.type === "oauth" && credential.methodID === methodID ? credential : undefined
      source = chatgpt ? connection : undefined
      available = undefined
      catalog = undefined
      if (!chatgpt || !source) return
      const metadata = Option.getOrUndefined(decodeMetadata(chatgpt.metadata))
      if (!metadata) {
        catalog = {
          status: "error",
          message: "This ChatGPT connection has no registered client ID. Sign in again.",
        }
        return
      }
      const cache = Option.getOrUndefined(
        decodeModelCache(yield* ctx.storage.get(modelCacheKey(source, metadata.clientID))),
      )
      if (IntegrationConnection.key(connection) !== IntegrationConnection.key(source)) return
      available = cache?.models
      catalog = cache ? { status: "ready", updatedAt: cache.updatedAt } : { status: "loading" }
    })

    yield* ctx.integration.transform((editor) => {
      editor.method.update(
        signIn(ctx.app, () => Option.getOrUndefined(decodeMetadata(chatgpt?.metadata))?.clientID, ctx.storage, http),
      )
    })
    yield* Effect.forEach(
      yield* credentials.list(Integration.ID.make("openai")),
      (entry) => {
        const value = entry.value
        if (value.type !== "oauth" || value.methodID !== Integration.MethodID.make("chatgpt-browser"))
          return Effect.void
        const metadata = Option.getOrUndefined(decodeMetadata(value.metadata))
        if (!metadata) return Effect.void
        return Effect.gen(function* () {
          if (metadata.models) {
            const connection = {
              type: "credential" as const,
              id: entry.id,
              label: entry.label,
              method: "oauth" as const,
            }
            yield* ctx.storage.set(modelCacheKey(connection, metadata.clientID), {
              updatedAt: 0,
              models: metadata.models,
            })
          }
          const { models: _, ...rest } = value.metadata ?? {}
          yield* credentials.update(entry.id, {
            value: Credential.OAuth.make({ ...value, methodID, metadata: rest }),
          })
        })
      },
      { discard: true },
    )
    yield* load()
    yield* ctx.session.hook(
      "retry",
      (event) =>
        Effect.sync(() => {
          if (!chatgpt || !nonRetryableSharingCodes.some((code) => event.error.response?.body.includes(code))) return
          event.decision = { retry: false }
        }),
      { providerID },
    )
    yield* ctx.session.hook(
      "model.request",
      (evt) =>
        Effect.gen(function* () {
          if (!chatgpt) return
          // Mirror the Codex client's session headers: ChatGPT derives prompt-cache affinity from session-id.
          // Core already scopes this opaque affinity to provider, credential and
          // root delegation. Reusing it here avoids cross-account cache affinity.
          evt.headers["session-id"] = evt.headers["x-session-affinity"] ?? (yield* sessions.cacheRoot(evt.sessionID)) ?? evt.sessionID
          evt.headers["thread-id"] = evt.sessionID
          evt.headers["x-client-request-id"] = evt.sessionID
        }),
      { providerID },
    )
    yield* ctx.provider.transform((providers) => {
      const item = providers.get(providerID)
      if (!item) return
      if (!chatgpt || !source) return
      providers.update(providerID, (provider) => {
        provider.settings = Provider.mergeOverlay(provider.settings, {
          baseURL: resource,
          transport: "http",
          compaction: { type: "summary" },
        })
        provider.catalog = catalog
      })
      const updated = providers.get(providerID)
      if (!updated) return
      providers.add({
        info: updated.provider,
        models: deriveModels(available ?? [], Array.from(item.models.values())),
        sourceConnection: source,
      })
    })
    yield* ctx.model.transform((models) => {
      for (const model of models.list(providerID)) {
        models.update(model.providerID, model.id, (draft) => {
          if (!chatgpt) return
          draft.compatibility = { ...draft.compatibility, supportsEffortUpdates: false }
          // Token sharing does not support native /responses/compact.
          draft.settings = { ...draft.settings, compaction: { type: "summary" } }
          if (Schema.is(Schema.Struct({ mode: Schema.Literal("pro") }))(draft.body?.reasoning)) {
            draft.enabled = false
            return
          }
          draft.cost = []
        })
      }
    })
    const refresh = Effect.fn("ChatGPTPlugin.refresh")(function* () {
      const connection = source
      const credential = chatgpt
      const metadata = Option.getOrUndefined(decodeMetadata(credential?.metadata))
      if (!connection || !credential) return
      if (!metadata)
        return yield* Effect.fail(
          new CatalogError({
            message: catalog?.message ?? "The selected ChatGPT account could not be authorized.",
          }),
        )
      const key = modelCacheKey(connection, metadata.clientID)
      const current = () =>
        Effect.gen(function* () {
          return (
            IntegrationConnection.key(connection) === IntegrationConnection.key(source) &&
            IntegrationConnection.key(connection) ===
              IntegrationConnection.key(yield* ctx.integration.connection.active(integrationID))
          )
        })
      catalog = { status: "loading", updatedAt: catalog?.updatedAt }
      yield* ctx.provider.reload()
      const result = yield* Effect.gen(function* () {
        const value = yield* ctx.integration.connection.resolve(connection)
        if (value?.type !== "oauth" || value.methodID !== methodID)
          return yield* Effect.fail(
            new CatalogError({
              message: "Select a saved ChatGPT connection before updating its model list.",
            }),
          )
        if (!(yield* current()))
          return yield* Effect.fail(
            new CatalogError({
              message: "The selected ChatGPT account changed while its model list was loading.",
            }),
          )
        return yield* fetchModels(value.access, ctx.app)
      }).pipe(
        Effect.provideService(HttpClient.HttpClient, http),
        Effect.mapError((cause) => {
          const error = cause instanceof Integration.AuthorizationError ? cause.cause : cause
          return error instanceof CatalogError
            ? error
            : new CatalogError({
                message: `Could not refresh the selected ChatGPT account: ${error instanceof Error ? error.message : String(error)}`,
                ...(error instanceof TokenError && {
                  httpStatus: error.httpStatus,
                  code: error.code,
                  requestID: error.requestID,
                }),
              })
        }),
        Effect.result,
      )
      if (!(yield* current())) return
      if (Result.isFailure(result)) {
        catalog = {
          status: available ? "stale" : "error",
          updatedAt: catalog?.updatedAt,
          message: result.failure.message,
          httpStatus: result.failure.httpStatus,
          code: result.failure.code,
          requestID: result.failure.requestID,
        }
        yield* ctx.provider.reload()
        return yield* Effect.fail(result.failure)
      }
      available = result.success
      const updatedAt = yield* Clock.currentTimeMillis
      catalog = {
        status: "ready",
        updatedAt,
        message: available.length
          ? undefined
          : "No models are available for the selected ChatGPT account. Check this account's ChatGPT plan usage permissions.",
      }
      yield* ctx.storage.set(key, { updatedAt, models: result.success })
      yield* ctx.provider.reload()
    })
    const sync = Effect.fn("ChatGPTPlugin.sync")(function* (force = false) {
      const key = IntegrationConnection.key(source)
      if (!key) return
      const pending = refreshes.get(key)
      if (pending) return yield* Fiber.join(pending)
      if (!force && catalog?.updatedAt && (yield* Clock.currentTimeMillis) - catalog.updatedAt < catalogMaxAge) return
      const fiber = yield* refresh().pipe(
        Effect.ensuring(Effect.sync(() => refreshes.delete(key))),
        Effect.forkIn(scope),
      )
      refreshes.set(key, fiber)
      return yield* Fiber.join(fiber)
    })
    yield* ctx.provider.onRefresh(providerID, () =>
      load().pipe(Effect.andThen(ctx.provider.reload()), Effect.andThen(sync(true))),
    )
    const reload = () =>
      load().pipe(Effect.andThen(ctx.provider.reload()), Effect.andThen(sync().pipe(Effect.ignore, Effect.forkScoped)))
    yield* bus.subscribe(Credential.Event.Switched).pipe(
      Stream.filter((event) => event.data.integrationID === integrationID),
      Stream.runForEach(reload),
      Effect.forkScoped({ startImmediately: true }),
    )
    yield* Effect.gen(function* () {
      if (
        catalog &&
        (catalog.status === "error" || catalog.status === "stale") &&
        [400, 401, 403].includes(catalog.httpStatus ?? 0)
      )
        return
      yield* load()
      yield* sync()
    }).pipe(Effect.ignore, Effect.repeat(Schedule.spaced("5 minutes")), Effect.forkScoped)
  }),
} satisfies PluginInternal.InternalPlugin)

function exchange(
  code: string,
  clientID: string,
  redirect: string,
  pkce: Pkce,
  app: App.Info,
  http: HttpClient.HttpClient,
) {
  return requestToken(http, app, "sign-in", {
    grant_type: "authorization_code",
    client_id: clientID,
    code,
    code_verifier: pkce.verifier,
    redirect_uri: redirect,
    resource,
  })
}

function refresh(value: Credential.OAuth, app: App.Info, http: HttpClient.HttpClient) {
  return Effect.gen(function* () {
    const metadata = Option.getOrUndefined(decodeMetadata(value.metadata))
    if (!metadata)
      return yield* Effect.fail(new Error("This ChatGPT connection has no registered client ID. Connect again."))
    const now = yield* Clock.currentTimeMillis
    if (value.expires - now > 60_000) return value
    if (metadata.earliestRefreshAt !== undefined && now < metadata.earliestRefreshAt) {
      if (value.expires > now) return value
      return yield* Effect.fail(
        new Error(`ChatGPT refresh is available after ${new Date(metadata.earliestRefreshAt).toISOString()}.`),
      )
    }
    const tokens = yield* requestToken(http, app, "refresh", {
      grant_type: "refresh_token",
      client_id: metadata.clientID,
      refresh_token: value.refresh,
      resource,
    })
    return credential(tokens, metadata.clientID, metadata.scopes)
  })
}

export function fetchModels(token: string, app: App.Info, baseURL = resource) {
  return Effect.gen(function* () {
    const http = yield* HttpClient.HttpClient
    const response = yield* http.execute(
      HttpClientRequest.get(`${baseURL}/models`).pipe(
        HttpClientRequest.bearerToken(token),
        HttpClientRequest.setHeader("User-Agent", App.useragent(app)),
      ),
    )
    const requestID = response.headers["x-request-id"]
    if (response.status !== 200) {
      const body = yield* HttpClientResponse.schemaBodyJson(
        Schema.Struct({
          detail: Schema.optional(Schema.String),
          error: Schema.optional(
            Schema.Struct({
              code: Schema.optional(Schema.String),
              message: Schema.optional(Schema.String),
            }),
          ),
        }),
      )(response).pipe(Effect.orElseSucceed(() => ({ detail: undefined, error: undefined })))
      const detail = body.error?.message ?? body.detail
      return yield* Effect.fail(
        new CatalogError({
          message: `ChatGPT model catalog returned HTTP ${response.status}${detail ? `: ${detail.slice(0, 1500)}` : "."}`,
          httpStatus: response.status,
          code: body.error?.code,
          requestID,
        }),
      )
    }
    const data = yield* HttpClientResponse.schemaBodyJson(RemoteModels)(response).pipe(
      Effect.mapError(
        () =>
          new CatalogError({
            message: "ChatGPT returned an invalid model catalog. Try updating the model list again.",
            httpStatus: response.status,
            requestID,
          }),
      ),
    )
    return data.models.filter((model) => model.visibility === "list")
  }).pipe(
    Effect.timeout("10 seconds"),
    Effect.mapError((error) =>
      error instanceof CatalogError
        ? error
        : new CatalogError({
            message: `Could not load the selected ChatGPT account's models: ${error.message}`,
          }),
    ),
  )
}

export function deriveModels(remote: ReadonlyArray<RemoteModel>, existing: ReadonlyArray<Model.Info>) {
  const byID = new Map(existing.map((model) => [model.id, model]))
  return remote.map((model) =>
    deriveModel(
      model,
      byID.get(Model.ID.make(model.slug)) ?? Model.Info.default(Provider.ID.openai, Model.ID.make(model.slug)),
    ),
  )
}

function deriveModel(remote: RemoteModel, previous: Model.Info): Model.Info {
  return {
    ...previous,
    name: previous.id === previous.modelID ? remote.display_name : previous.name,
    package: previous.package ?? "@opencode/ai/providers/openai",
    capabilities: {
      ...previous.capabilities,
      input: remote.input_modalities
        ? remote.input_modalities.filter((modality) => modality === "text" || modality === "image")
        : previous.capabilities.input,
    },
    variants: remote.supported_reasoning_levels
      ? [
          ...previous.variants.filter((variant) => typeof variant.settings?.reasoningEffort !== "string"),
          ...(remote.supported_reasoning_levels ?? []).map(
            ({ effort }) =>
              previous.variants.find(
                (variant) => variant.id === effort && variant.settings?.reasoningEffort === effort,
              ) ?? { id: Model.VariantID.make(effort), settings: { reasoningEffort: effort } },
          ),
        ]
      : previous.variants,
    limit: remote.context_window ? { context: remote.context_window, output: previous.limit.output } : previous.limit,
  }
}

export function verifyIDToken(
  token: string,
  clientID: string,
  nonce: string,
  jwksURL = new URL(`${issuer}/.well-known/jwks.json`),
) {
  return Effect.tryPromise({
    try: async () => {
      const { createRemoteJWKSet, jwtVerify } = await import("jose")
      const { payload } = await jwtVerify(token, createRemoteJWKSet(jwksURL), {
        issuer,
        audience: clientID,
        algorithms: ["RS256"],
        requiredClaims: ["exp", "nonce", "sub"],
      })
      if (typeof payload.sub !== "string" || !payload.sub.trim()) throw new Error("ID token subject is missing")
      if (payload.nonce !== nonce) throw new Error("ID token nonce does not match this sign-in attempt")
    },
    catch: (cause) => new Error("ChatGPT sign-in returned an invalid ID token.", { cause }),
  })
}

function requestToken(
  http: HttpClient.HttpClient,
  app: App.Info,
  operation: "sign-in" | "refresh",
  form: Record<string, string>,
) {
  return Effect.gen(function* () {
    const response = yield* http
      .execute(
        HttpClientRequest.post(tokenURL).pipe(
          HttpClientRequest.setHeader("User-Agent", App.useragent(app)),
          HttpClientRequest.bodyUrlParams(form),
        ),
      )
      .pipe(
        Effect.mapError(
          () => new Error(`Could not reach the ChatGPT ${operation} endpoint. Check connectivity and retry.`),
        ),
      )
    if (response.status === 200) {
      return yield* HttpClientResponse.schemaBodyJson(TokenResponse)(response).pipe(
        Effect.mapError(() => new Error(`ChatGPT returned an invalid ${operation} token response.`)),
      )
    }

    const body = yield* HttpClientResponse.schemaBodyJson(TokenErrorResponse)(response).pipe(
      Effect.orElseSucceed(() => ({ error: undefined })),
    )
    const reportedCode = typeof body.error === "string" ? body.error : body.error?.code
    // Descriptions and unknown values can echo submitted credentials. Expose only recognized codes.
    const code =
      reportedCode && (invalidRefreshCodes.has(reportedCode) || reportedCode === "invalid_client")
        ? reportedCode
        : undefined
    const header = response.headers["x-request-id"]
    const requestID = header && /^req_[a-z0-9_-]{1,128}$/i.test(header) ? header : undefined
    const diagnostic = `ChatGPT ${operation} returned HTTP ${response.status}${code ? ` (${code})` : ""}${requestID ? ` [${requestID}]` : ""}.`
    const next =
      response.status === 429 || response.status >= 500
        ? "The authentication service is temporarily unavailable. Retry later."
        : code === "invalid_client"
          ? "The registered OAuth client was rejected. Check the ChatGPT connection configuration."
          : operation === "refresh" && code && invalidRefreshCodes.has(code)
            ? "Reconnect this account with Sign in with ChatGPT."
            : undefined
    return yield* Effect.fail(
      new TokenError({
        message: next ? `${diagnostic} ${next}` : diagnostic,
        httpStatus: response.status,
        code,
        requestID,
      }),
    )
  })
}

function credential(tokens: TokenResponse, clientID: string, scopes?: ReadonlyArray<string>) {
  const earliest = tokens.earliest_refresh_at
  const earliestRefreshAt = typeof earliest === "number" ? earliest * 1000 : Date.parse(earliest ?? "")
  return Credential.OAuth.make({
    type: "oauth",
    methodID,
    refresh: tokens.refresh_token,
    access: tokens.access_token,
    expires: Date.now() + (tokens.expires_in ?? 3600) * 1000,
    metadata: {
      clientID,
      scopes: tokens.scope?.split(" ").filter(Boolean) ?? scopes ?? [],
      ...(!Number.isNaN(new Date(earliestRefreshAt).getTime()) && { earliestRefreshAt }),
    },
  })
}

async function generatePKCE(): Promise<Pkce> {
  const chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~"
  const verifier = Array.from(crypto.getRandomValues(new Uint8Array(43)), (byte) => chars[byte % chars.length]).join("")
  const challenge = base64UrlEncode(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)))
  return { verifier, challenge }
}

function randomValue() {
  return base64UrlEncode(crypto.getRandomValues(new Uint8Array(32)).buffer)
}

function base64UrlEncode(buffer: ArrayBuffer) {
  return Buffer.from(buffer).toString("base64url")
}

function authorizeURL(
  redirect: string,
  pkce: Pkce,
  state: string,
  nonce: string,
  savedID: string | undefined,
  hostID: string,
) {
  return `${issuer}/api/accounts/authorize?${new URLSearchParams({
    client_id: savedID ?? registrationClientID,
    ...(savedID ? {} : { agent_name_hint: agentName }),
    ext_agent_host_id: hostID,
    response_type: "code",
    redirect_uri: redirect,
    scope: `openid profile email offline_access resource.invoke ${tokenSharingScope}`,
    resource,
    state,
    nonce,
    code_challenge_method: "S256",
    code_challenge: pkce.challenge,
  })}`
}
