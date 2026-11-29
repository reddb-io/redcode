import { Money } from "@opencode/schema/money"
import { Agent } from "@opencode/schema/agent"
import { Session } from "@opencode/core/session"
import { OpenAIResponses } from "@opencode/ai/protocols/openai-responses"
import { AIError, HttpContext, LLM, Message, RateLimitError } from "@opencode/ai"
import { classifyProviderFailure } from "@opencode/ai/provider-error"
import { compileRequest } from "@opencode/ai/route/client"
import { describe, expect } from "bun:test"
import { DateTime, Deferred, Effect, Fiber, Layer, Schedule } from "effect"
import { HttpClient, HttpClientResponse } from "effect/unstable/http"
import { exportJWK, generateKeyPair, SignJWT } from "jose"
import { App } from "@opencode/core/app"
import { Credential } from "@opencode/core/credential"
import { Integration } from "@opencode/core/integration"
import { KV } from "@opencode/core/kv"
import { Location } from "@opencode/core/location"
import { Model } from "@opencode/core/model"
import { ModelResolver } from "@opencode/core/model-resolver"
import { Plugin } from "@opencode/core/plugin"
import { PluginHost } from "@opencode/core/plugin/host"
import { PluginHooks } from "@opencode/core/plugin/hooks"
import { GithubCopilotPlugin } from "@opencode/core/plugin/provider/github-copilot"
import { ChatGPTPlugin, deriveModels, fetchModels, verifyIDToken } from "@opencode/core/plugin/provider/chatgpt"
import { OpenAIPlugin } from "@opencode/core/plugin/provider/openai"
import { Project } from "@opencode/core/project"
import { Provider } from "@opencode/core/provider"
import { AbsolutePath } from "@opencode/core/schema"
import { SessionModelRequest } from "@opencode/core/session/model-request"
import { SessionModelTransport } from "@opencode/core/session/model-transport"
import { SessionRunnerModel } from "@opencode/core/session/runner/model"
import { SessionRunnerRetry } from "@opencode/core/session/runner/retry"
import { toSessionError } from "@opencode/core/session/to-session-error"
import { testEffect } from "../lib/effect"
import { makePluginTestLayer, PluginTestLayer } from "./fixture"

const it = testEffect(PluginTestLayer)

const unavailableModels = HttpClient.make((request) =>
  Effect.succeed(HttpClientResponse.fromWeb(request, Response.json({}, { status: 503 }))),
)

const accountModels = ["gpt-5.5", "gpt-5.6-sol", "gpt-6-astra", "gpt-6.1-sol"].map((slug) => ({
  slug,
  display_name: slug,
  visibility: "list",
}))
const catalogModels = HttpClient.make((request) =>
  Effect.succeed(HttpClientResponse.fromWeb(request, Response.json({ models: accountModels }))),
)
const itWithCatalog = testEffect(makePluginTestLayer(undefined, Layer.succeed(HttpClient.HttpClient, catalogModels)))

const addPlugin = Effect.fn(function* (http = catalogModels, wait = true) {
  const providers = yield* Provider.Service
  if (!(yield* providers.get(Provider.ID.openai)))
    yield* providers.transform((editor) => {
      editor.update(Provider.ID.openai, (provider) => {
        provider.package = "@opencode/ai/providers/openai"
      })
    })
  const plugin = yield* Plugin.Service
  const host = yield* PluginHost.make(plugin, ChatGPTPlugin.id)
  yield* ChatGPTPlugin.effect(host).pipe(Effect.provideService(HttpClient.HttpClient, http))
  if (!wait) return
  yield* providers.refresh(Provider.ID.openai).pipe(Effect.ignore)
})

const addLegacyPlugin = Effect.fn(function* () {
  const plugin = yield* Plugin.Service
  const host = yield* PluginHost.make(plugin, OpenAIPlugin.id)
  yield* OpenAIPlugin.effect(host)
})

const addGithubCopilotPlugin = Effect.fn(function* () {
  const plugin = yield* Plugin.Service
  const host = yield* PluginHost.make(plugin)
  yield* GithubCopilotPlugin.effect(host)
})

function required<T>(value: T | undefined): T {
  if (value === undefined) throw new Error("Expected value")
  return value
}

const authorize = Effect.fn(function* () {
  const integrations = yield* Integration.Service
  const integrationID = Integration.ID.make("openai")
  const attempt = yield* integrations.oauth.connect({
    integrationID,
    methodID: Integration.MethodID.make("chatgpt-token-sharing"),
  })
  yield* integrations.oauth.cancel({ integrationID, attemptID: attempt.attemptID })
  return new URL(attempt.url)
})

const request = Effect.fn(function* (
  providerID: Provider.ID,
  baseURL: string,
  sessionID = Session.ID.make("ses_test"),
) {
  const hooks = yield* PluginHooks.Service
  const event = yield* hooks.trigger("session", "model.request", {
    sessionID,
    agent: Agent.ID.make("build"),
    model: Model.Ref.make({ providerID, id: Model.ID.make("gpt-5.5") }),
    kind: "primary",
    baseURL,
    headers: {},
  })
  return {
    baseURL: event.baseURL,
    headers: event.headers,
    hasHttpHooks:
      (yield* hooks.has("session", "http.request", providerID)) ||
      (yield* hooks.has("session", "http.response", providerID)),
  }
})

describe("ChatGPTPlugin", () => {
  it.effect("keeps account order and known capabilities when the catalog has only names", () =>
    Effect.gen(function* () {
      const known = {
        ...Model.Info.default(Provider.ID.openai, Model.ID.make("known")),
        limit: { context: 123_000, input: 100_000, output: 23_000 },
        variants: [{ id: Model.VariantID.make("high"), settings: { reasoningEffort: "high" } }],
        capabilities: { tools: true, input: ["text", "image"] as const, output: ["text"] as const },
      }
      const models = deriveModels(
        [
          { slug: "new-model", display_name: "A new model", visibility: "list" },
          { slug: "known", display_name: "Known model", visibility: "list" },
        ],
        [known],
      )
      expect(models.map((model) => model.id)).toEqual(["new-model", "known"].map((id) => Model.ID.make(id)))
      expect(models[1]).toMatchObject({
        name: "Known model",
        limit: known.limit,
        variants: known.variants,
        capabilities: known.capabilities,
      })
    }),
  )

  it.live("discovers only the selected saved connection and supports an explicit refresh", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const providers = yield* Provider.Service
      const kv = yield* KV.Service
      const requests: string[] = []
      const chosen = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chosen",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "shared-client" },
        }),
      })
      yield* PluginHost.storage(kv, ChatGPTPlugin.id).set(`models:v2:credential:${chosen.id}:shared-client`, {
        updatedAt: Date.now(),
        models: [{ slug: "from-cache", display_name: "Cached model", visibility: "list" }],
      })
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        activate: false,
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "unselected",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "shared-client" },
        }),
      })
      const http = HttpClient.make((request) =>
        Effect.sync(() => {
          requests.push(request.headers.authorization)
          return HttpClientResponse.fromWeb(
            request,
            Response.json({ models: [{ slug: "from-account", display_name: "Account model", visibility: "list" }] }),
          )
        }),
      )
      yield* addPlugin(http, false)
      expect(requests).toEqual([])
      expect((yield* providers.get(Provider.ID.openai))?.catalog?.status).toBe("ready")
      yield* providers.refresh(Provider.ID.openai)
      expect(requests).toEqual(["Bearer chosen"])
      const models = yield* Model.Service
      expect(
        (yield* models.available()).filter((model) => model.providerID === Provider.ID.openai).map((model) => model.id),
      ).toEqual([Model.ID.make("from-account")])
    }),
  )

  it.live("does not discover models without a selected saved ChatGPT connection", () =>
    Effect.gen(function* () {
      const calls: string[] = []
      const http = HttpClient.make((request) =>
        Effect.sync(() => {
          calls.push(request.url)
          return HttpClientResponse.fromWeb(request, Response.json({ models: accountModels }))
        }),
      )
      yield* addPlugin(http)
      const providers = yield* Provider.Service
      expect((yield* providers.get(Provider.ID.openai))?.catalog).toBeUndefined()
      expect(calls).toEqual([])
    }),
  )

  it.live("isolates caches for two accounts with the same client and ignores an old in-flight result", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const providers = yield* Provider.Service
      const models = yield* Model.Service
      const kv = yield* KV.Service
      const storage = PluginHost.storage(kv, ChatGPTPlugin.id)
      const first = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "first",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "same-client" },
        }),
      })
      const second = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        activate: false,
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "second",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "same-client" },
        }),
      })
      yield* storage.set(`models:v2:credential:${first.id}:same-client`, {
        updatedAt: 0,
        models: [{ slug: "cached-first", display_name: "First cached model", visibility: "list" }],
      })
      const started = yield* Deferred.make<void>()
      const release = yield* Deferred.make<void>()
      const http = HttpClient.make((request) =>
        Effect.gen(function* () {
          if (request.headers.authorization === "Bearer first") {
            yield* Deferred.succeed(started, undefined)
            yield* Deferred.await(release)
          }
          return HttpClientResponse.fromWeb(
            request,
            Response.json({
              models: [
                {
                  slug: request.headers.authorization === "Bearer first" ? "remote-first" : "remote-second",
                  display_name: "Account model",
                  visibility: "list",
                },
              ],
            }),
          )
        }),
      )
      yield* addPlugin(http, false)
      expect((yield* models.available()).some((model) => model.id === "cached-first")).toBe(true)
      yield* Deferred.await(started).pipe(Effect.timeout("2 seconds"))
      yield* credentials.activate(second.id)
      expect((yield* models.available()).some((model) => model.id === "cached-first")).toBe(false)
      yield* Deferred.succeed(release, undefined)
      const available = yield* models.available().pipe(
        Effect.repeat({
          until: (items) => items.some((model) => model.id === "remote-second"),
          schedule: Schedule.spaced("10 millis"),
        }),
        Effect.timeout("2 seconds"),
      )
      expect(available.filter((model) => model.providerID === Provider.ID.openai).map((model) => model.id)).toEqual([
        Model.ID.make("remote-second"),
      ])
      expect((yield* providers.get(Provider.ID.openai))?.catalog?.status).toBe("ready")
      expect(yield* storage.get(`models:v2:credential:${first.id}:same-client`)).toMatchObject({
        models: [{ slug: "cached-first" }],
      })
      expect(yield* storage.get(`models:v2:credential:${second.id}:same-client`)).toMatchObject({
        models: [{ slug: "remote-second" }],
      })
    }),
  )

  it.live("preserves cached models and diagnostic details on failure, then recovers on refresh", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const providers = yield* Provider.Service
      const models = yield* Model.Service
      const kv = yield* KV.Service
      const saved = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chosen",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "issued-client" },
        }),
      })
      yield* PluginHost.storage(kv, ChatGPTPlugin.id).set(`models:v2:credential:${saved.id}:issued-client`, {
        updatedAt: 0,
        models: [{ slug: "cached", display_name: "Cached model", visibility: "list" }],
      })
      const state = { failing: true }
      const http = HttpClient.make((request) =>
        Effect.sync(() =>
          HttpClientResponse.fromWeb(
            request,
            state.failing
              ? Response.json(
                  {
                    error: {
                      code: "subscription_sharing_user_not_eligible",
                      message: "This workspace does not allow ChatGPT plan usage.",
                    },
                  },
                  { status: 403, headers: { "x-request-id": "req_catalog" } },
                )
              : Response.json({ models: [{ slug: "newly-available", display_name: "New model", visibility: "list" }] }),
          ),
        ),
      )
      yield* addPlugin(http)
      expect((yield* providers.get(Provider.ID.openai))?.catalog).toMatchObject({
        status: "stale",
        updatedAt: 0,
        httpStatus: 403,
        code: "subscription_sharing_user_not_eligible",
        requestID: "req_catalog",
      })
      expect((yield* models.available()).some((model) => model.id === "cached")).toBe(true)
      expect((yield* credentials.get(saved.id))?.value).toMatchObject({ access: "chosen" })
      state.failing = false
      yield* providers.refresh(Provider.ID.openai)
      expect((yield* providers.get(Provider.ID.openai))?.catalog).toMatchObject({ status: "ready" })
      expect(
        (yield* models.available()).filter((model) => model.providerID === Provider.ID.openai).map((model) => model.id),
      ).toEqual([Model.ID.make("newly-available")])
    }),
  )

  it.live("keeps cached models visible during a failed OAuth token refresh", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const integrations = yield* Integration.Service
      const providers = yield* Provider.Service
      const models = yield* Model.Service
      const integrationID = Integration.ID.make("openai")
      const methodID = Integration.MethodID.make("chatgpt-token-sharing")
      const value = Credential.OAuth.make({
        type: "oauth",
        methodID,
        access: "saved-token",
        refresh: "saved-refresh",
        expires: Date.now() + 60 * 60_000,
        metadata: { clientID: "issued-client" },
      })
      const saved = yield* credentials.create({ integrationID, value })
      yield* addPlugin()
      const started = yield* Deferred.make<void>()
      const release = yield* Deferred.make<void>()
      yield* integrations.transform((editor) =>
        editor.method.update({
          integrationID,
          method: { type: "oauth", id: methodID, label: "Sign in with ChatGPT" },
          authorize: () => Effect.die("unused authorization"),
          refresh: () =>
            Effect.gen(function* () {
              yield* Deferred.succeed(started, undefined)
              yield* Deferred.await(release)
              return yield* Effect.fail(new Error("OAuth refresh is temporarily unavailable"))
            }),
        }),
      )
      yield* credentials.update(saved.id, { value: Credential.OAuth.make({ ...value, expires: 0 }) })
      const refresh = yield* providers.refresh(Provider.ID.openai).pipe(Effect.flip, Effect.forkScoped)
      yield* Deferred.await(started).pipe(Effect.timeout("2 seconds"))
      expect((yield* providers.get(Provider.ID.openai))?.catalog?.status).toBe("loading")
      expect((yield* models.available()).some((model) => model.id === "gpt-5.5")).toBe(true)
      yield* Deferred.succeed(release, undefined)
      expect((yield* Fiber.join(refresh)).message).toContain("OAuth refresh is temporarily unavailable")
      expect((yield* providers.get(Provider.ID.openai))?.catalog).toMatchObject({ status: "stale" })
      expect((yield* models.available()).some((model) => model.id === "gpt-5.5")).toBe(true)
      expect((yield* credentials.get(saved.id))?.value).toMatchObject({
        access: "saved-token",
        refresh: "saved-refresh",
      })
    }),
  )

  it.live("keeps using a valid token until refresh is due and OpenAI permits it, then stores the rotated tokens", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const integrations = yield* Integration.Service
      const now = Date.now()
      const nextWindow = Math.floor(now / 1000) + 3500
      const tokenCalls: string[] = []
      const http = HttpClient.make((request) =>
        Effect.sync(() => {
          if (!request.url.endsWith("/token"))
            return HttpClientResponse.fromWeb(request, Response.json({ models: accountModels }))
          tokenCalls.push(request.url)
          return HttpClientResponse.fromWeb(
            request,
            Response.json({ access_token: "rotated", refresh_token: "rotated-refresh", earliest_refresh_at: nextWindow }),
          )
        }),
      )
      const value = Credential.OAuth.make({
        type: "oauth",
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
        access: "saved-token",
        refresh: "saved-refresh",
        expires: now + 141_000,
        metadata: { clientID: "issued-client" },
      })
      const saved = yield* credentials.create({ integrationID: Integration.ID.make("openai"), value })
      yield* addPlugin(http)
      const connection = { type: "credential" as const, id: saved.id, label: saved.label, method: "oauth" as const }
      const update = (expires: number, earliestRefreshAt: number) =>
        credentials.update(saved.id, {
          value: Credential.OAuth.make({ ...value, expires, metadata: { ...value.metadata, earliestRefreshAt } }),
        })

      expect(yield* integrations.connection.resolve(connection)).toEqual(value)
      yield* update(now + 45_000, now + 30_000)
      expect(yield* integrations.connection.resolve(connection)).toMatchObject({ access: "saved-token" })
      yield* update(now - 1, now + 30_000)
      const waiting = yield* integrations.connection.resolve(connection).pipe(Effect.flip)
      expect(waiting.message).toContain("ChatGPT refresh is available after")
      expect(tokenCalls).toHaveLength(0)

      yield* update(now - 1, now - 1)
      expect(yield* integrations.connection.resolve(connection)).toMatchObject({ access: "rotated" })
      expect(tokenCalls).toEqual(["https://auth.openai.com/api/accounts/oauth/token"])
      expect((yield* credentials.get(saved.id))?.value).toMatchObject({
        access: "rotated",
        refresh: "rotated-refresh",
        metadata: { clientID: "issued-client", earliestRefreshAt: nextWindow * 1000 },
      })
    }),
  )

  it.live("classifies ChatGPT OAuth errors without exposing secrets or replacing the saved connection", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const integrations = yield* Integration.Service
      const providers = yield* Provider.Service
      let status = 503
      let error: string | { code: string } = "unrecognized-server-secret"
      const http = HttpClient.make((request) =>
        Effect.succeed(
          HttpClientResponse.fromWeb(
            request,
            request.url.endsWith("/token")
              ? Response.json(
                  { error, error_description: "secret-error-description" },
                  { status, headers: { "x-request-id": "req_refresh_test" } },
                )
              : Response.json({ models: accountModels }),
          ),
        ),
      )
      const value = Credential.OAuth.make({
        type: "oauth",
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
        access: "saved-token",
        refresh: "saved-refresh",
        expires: Date.now() + 60 * 60_000,
        metadata: { clientID: "issued-client" },
      })
      const saved = yield* credentials.create({ integrationID: Integration.ID.make("openai"), value })
      yield* addPlugin(http)
      const expired = Credential.OAuth.make({ ...value, expires: 0 })
      yield* credentials.update(saved.id, { value: expired })

      const temporary = yield* providers.refresh(Provider.ID.openai).pipe(Effect.flip)
      expect(temporary.message).toContain("HTTP 503 [req_refresh_test]")
      expect(temporary.message).toContain("Retry later")
      expect(temporary.message).not.toContain("unrecognized-server-secret")
      expect(temporary.message).not.toContain("secret-error-description")
      expect((yield* credentials.get(saved.id))?.value).toEqual(expired)

      status = 400
      error = { code: "invalid_grant" }
      const rejected = yield* providers.refresh(Provider.ID.openai).pipe(Effect.flip)
      expect(rejected.message).toContain("HTTP 400 (invalid_grant) [req_refresh_test]")
      expect(rejected.message).toContain("Reconnect this account with Sign in with ChatGPT")
      expect((yield* providers.get(Provider.ID.openai))?.catalog).toMatchObject({
        status: "stale",
        httpStatus: 400,
        code: "invalid_grant",
        requestID: "req_refresh_test",
      })
      expect((yield* credentials.get(saved.id))?.value).toEqual(expired)
    }),
  )

  it.live("accepts minimal account catalogs and loads only listable models", () =>
    Effect.gen(function* () {
      const server = yield* Effect.acquireRelease(
        Effect.sync(() =>
          Bun.serve({
            port: 0,
            fetch: (request) => {
              if (new URL(request.url).pathname === "/restricted/models")
                return Response.json(
                  { detail: "This workspace is restricted." },
                  { status: 403, headers: { "x-request-id": "req_restricted" } },
                )
              if (new URL(request.url).pathname === "/malformed/models") return Response.json({ data: [] })
              if (new URL(request.url).pathname === "/error/models") return new Response(null, { status: 503 })
              if (new URL(request.url).pathname === "/empty/models") return Response.json({ models: [] })
              expect(request.headers.get("authorization")).toBe("Bearer test-token")
              expect(request.headers.has("x-openai-chatpass-test")).toBe(false)
              return Response.json({
                models: [
                  {
                    slug: "gpt-5.6-sol",
                    display_name: "GPT-5.6-Sol",
                    visibility: "list",
                    supported_in_api: true,
                    context_window: 272_000,
                    input_modalities: ["text", "image"],
                    supported_reasoning_levels: [{ effort: "low" }],
                    model_messages: { base_instructions: "not retained" },
                  },
                  {
                    slug: "gpt-reserve",
                    display_name: "GPT-Reserve",
                    visibility: "hide",
                    supported_in_api: true,
                    context_window: 272_000,
                    input_modalities: ["text"],
                  },
                  {
                    slug: "not-in-api",
                    display_name: "Not in API",
                    visibility: "hide",
                    supported_in_api: false,
                    context_window: 272_000,
                    input_modalities: ["text"],
                  },
                  { slug: "future-model", display_name: "Future model", visibility: "list" },
                ],
              })
            },
          }),
        ),
        (server) => Effect.sync(() => server.stop()),
      )
      const baseURL = `http://localhost:${server.port}`
      expect(yield* fetchModels("test-token", App.make(), baseURL)).toEqual([
        {
          slug: "gpt-5.6-sol",
          display_name: "GPT-5.6-Sol",
          visibility: "list",
          supported_in_api: true,
          context_window: 272_000,
          input_modalities: ["text", "image"],
          supported_reasoning_levels: [{ effort: "low" }],
        },
        { slug: "future-model", display_name: "Future model", visibility: "list" },
      ])
      expect(yield* fetchModels("test-token", App.make(), `${baseURL}/empty`)).toEqual([])
      expect(yield* Effect.flip(fetchModels("test-token", App.make(), `${baseURL}/error`))).toBeInstanceOf(Error)
      expect(yield* Effect.flip(fetchModels("test-token", App.make(), `${baseURL}/restricted`))).toMatchObject({
        httpStatus: 403,
        requestID: "req_restricted",
        message: "ChatGPT model catalog returned HTTP 403: This workspace is restricted.",
      })
      expect(yield* Effect.flip(fetchModels("test-token", App.make(), `${baseURL}/malformed`))).toMatchObject({
        httpStatus: 200,
        message: "ChatGPT returned an invalid model catalog. Try updating the model list again.",
      })
    }),
  )

  it.live("verifies a signed ID token against OpenAI's issuer, client ID, expiry, and sign-in nonce", () =>
    Effect.gen(function* () {
      const keys = yield* Effect.promise(() => generateKeyPair("RS256"))
      const publicKey = yield* Effect.promise(() => exportJWK(keys.publicKey))
      const server = yield* Effect.acquireRelease(
        Effect.sync(() =>
          Bun.serve({
            port: 0,
            fetch: () => Response.json({ keys: [{ ...publicKey, kid: "sign-in", alg: "RS256", use: "sig" }] }),
          }),
        ),
        (server) => Effect.sync(() => server.stop()),
      )
      const jwksURL = new URL(`http://localhost:${server.port}/jwks`)
      const sign = (nonce: string, audience: string, expires: number, key = keys.privateKey) =>
        new SignJWT({ nonce })
          .setProtectedHeader({ alg: "RS256", kid: "sign-in" })
          .setIssuer("https://auth.openai.com")
          .setAudience(audience)
          .setSubject("user_123")
          .setExpirationTime(expires)
          .sign(key)
      const expires = Math.floor(Date.now() / 1000) + 60
      const valid = yield* Effect.promise(() => sign("expected", "oaiapp_issued", expires))
      yield* verifyIDToken(valid, "oaiapp_issued", "expected", jwksURL)
      const missingSubject = yield* Effect.promise(() =>
        new SignJWT({ nonce: "expected" })
          .setProtectedHeader({ alg: "RS256", kid: "sign-in" })
          .setIssuer("https://auth.openai.com")
          .setAudience("oaiapp_issued")
          .setExpirationTime(expires)
          .sign(keys.privateKey),
      )
      expect(yield* Effect.flip(verifyIDToken(missingSubject, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(
        Error,
      )
      const blankSubject = yield* Effect.promise(() =>
        new SignJWT({ nonce: "expected" })
          .setProtectedHeader({ alg: "RS256", kid: "sign-in" })
          .setIssuer("https://auth.openai.com")
          .setAudience("oaiapp_issued")
          .setSubject(" ")
          .setExpirationTime(expires)
          .sign(keys.privateKey),
      )
      expect(yield* Effect.flip(verifyIDToken(blankSubject, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(
        Error,
      )
      expect(yield* Effect.flip(verifyIDToken(valid, "oaiapp_issued", "wrong", jwksURL))).toBeInstanceOf(Error)
      expect(yield* Effect.flip(verifyIDToken(valid, "wrong-client", "expected", jwksURL))).toBeInstanceOf(Error)
      const wrongIssuer = yield* Effect.promise(() =>
        new SignJWT({ nonce: "expected" })
          .setProtectedHeader({ alg: "RS256", kid: "sign-in" })
          .setIssuer("https://someone-else.example")
          .setAudience("oaiapp_issued")
          .setSubject("user_123")
          .setExpirationTime(expires)
          .sign(keys.privateKey),
      )
      expect(yield* Effect.flip(verifyIDToken(wrongIssuer, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(Error)
      const noExpiry = yield* Effect.promise(() =>
        new SignJWT({ nonce: "expected" })
          .setProtectedHeader({ alg: "RS256", kid: "sign-in" })
          .setIssuer("https://auth.openai.com")
          .setAudience("oaiapp_issued")
          .setSubject("user_123")
          .sign(keys.privateKey),
      )
      expect(yield* Effect.flip(verifyIDToken(noExpiry, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(Error)
      const expired = yield* Effect.promise(() => sign("expected", "oaiapp_issued", expires - 120))
      expect(yield* Effect.flip(verifyIDToken(expired, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(Error)
      const other = yield* Effect.promise(() => generateKeyPair("RS256"))
      const forged = yield* Effect.promise(() => sign("expected", "oaiapp_issued", expires, other.privateKey))
      expect(yield* Effect.flip(verifyIDToken(forged, "oaiapp_issued", "expected", jwksURL))).toBeInstanceOf(Error)
    }),
  )

  it.effect("registers the ChatGPT OAuth method", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      const integrations = yield* Integration.Service
      expect((yield* integrations.get(Integration.ID.make("openai")))?.methods).toEqual([
        {
          id: Integration.MethodID.make("chatgpt-token-sharing"),
          type: "oauth",
          label: "Sign in with ChatGPT",
        },
      ])
    }),
  )

  it.effect("keeps the Codex browser and headless methods alongside token sharing", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      yield* addLegacyPlugin()
      const integrations = yield* Integration.Service
      expect(
        (yield* integrations.get(Integration.ID.make("openai")))?.methods.map(
          (method) => method.type === "oauth" && method.id,
        ),
      ).toEqual([
        Integration.MethodID.make("chatgpt-token-sharing"),
        Integration.MethodID.make("chatgpt-browser"),
        Integration.MethodID.make("chatgpt-headless"),
      ])
    }),
  )

  for (const source of ["http", "stream"] as const) {
    it.effect(`stops retries for ChatGPT usage limits from ${source} failures`, () =>
      Effect.gen(function* () {
        const credentials = yield* Credential.Service
        yield* credentials.create({
          integrationID: Integration.ID.make("openai"),
          value: Credential.OAuth.make({
            type: "oauth",
            methodID: Integration.MethodID.make("chatgpt-token-sharing"),
            access: "chatgpt-token",
            refresh: "refresh",
            expires: Date.now() + 60 * 60_000,
            metadata: { clientID: "oaiapp_issued" },
          }),
        })
        yield* addPlugin()
        const hooks = yield* PluginHooks.Service
        const body =
          source === "http"
            ? JSON.stringify({ error: { code: "subscription_sharing_usage_limit_exceeded" } })
            : JSON.stringify({
                type: "response.failed",
                response: { error: { code: "subscription_sharing_usage_limit_exceeded" } },
              })
        const cause = new AIError({
          reason: new RateLimitError({
            message: "Rate limit exceeded",
            body,
            ...(source === "http"
              ? { http: new HttpContext({ url: "https://api.openai.com/v1/responses", status: 429, headers: {} }) }
              : {}),
          }),
        })
        const decide = yield* SessionRunnerRetry.policy(Session.ID.make("ses_usage_limit"))
        const input = {
          cause,
          error: toSessionError(cause),
          agent: Agent.ID.make("build"),
          model: Model.Ref.make({ providerID: Provider.ID.openai, id: Model.ID.make("gpt-5.5") }),
          hook: (event: PluginHooks.Domains["session"]["retry"]) =>
            hooks.trigger("session", "retry", event).pipe(Effect.asVoid),
          retry: SessionRunnerRetry.isRetryable(cause),
        }
        expect(input.error.response?.body).toBe(body)
        expect(input.retry).toBe(true)
        expect(yield* decide(input)).toEqual({ retry: false })

        const other = new AIError({ reason: new RateLimitError({ message: "Rate limit exceeded", body: "{}" }) })
        expect(yield* decide({ ...input, cause: other, error: toSessionError(other) })).toMatchObject({ retry: true })
      }),
    )
  }

  it.effect("leaves API-key OpenAI retries alone", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.Key.make({ type: "key", key: "sk-test" }),
      })
      yield* addPlugin()
      const hooks = yield* PluginHooks.Service
      const event = yield* hooks.trigger("session", "retry", {
        sessionID: Session.ID.make("ses_api_key_retry"),
        agent: Agent.ID.make("build"),
        model: Model.Ref.make({ providerID: Provider.ID.openai, id: Model.ID.make("gpt-5.5") }),
        error: {
          type: "provider.rate-limit",
          message: "Rate limit exceeded",
          status: 429,
          response: { body: '{"error":{"code":"subscription_sharing_usage_limit_exceeded"}}' },
        },
        attempt: 2,
        decision: { retry: true, delay: 1000 },
      })
      expect(event.decision).toEqual({ retry: true, delay: 1000 })
    }),
  )

  it.effect("stops deterministic ChatGPT stream failures while retrying temporary unavailability", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chatgpt-token",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued" },
        }),
      })
      yield* addPlugin()
      const hooks = yield* PluginHooks.Service
      const decide = yield* SessionRunnerRetry.policy(Session.ID.make("ses_sharing_errors"))
      const cases = [
        ["subscription_sharing_user_not_eligible", false],
        ["subscription_sharing_unsupported_capability", false],
        ["subscription_sharing_route_not_supported", false],
        ["subscription_sharing_invalid_user", false],
        ["chatpass_v2_scope_not_authorized", false],
        ["chatpass_v2_invalid_authorization_context", false],
        ["subscription_sharing_usage_unavailable", true],
        ["subscription_sharing_user_unavailable", true],
      ] as const
      for (const [code, retry] of cases) {
        const cause = new AIError({
          reason: classifyProviderFailure({
            message: "Request failed",
            rawBody: JSON.stringify({ type: "response.failed", response: { error: { code } } }),
          }),
        })
        expect(SessionRunnerRetry.isRetryable(cause)).toBe(true)
        const decision = yield* decide({
          cause,
          error: toSessionError(cause),
          agent: Agent.ID.make("build"),
          model: Model.Ref.make({ providerID: Provider.ID.openai, id: Model.ID.make("gpt-5.5") }),
          hook: (event) => hooks.trigger("session", "retry", event).pipe(Effect.asVoid),
          retry: true,
        })
        expect(decision.retry).toBe(retry)
      }
    }),
  )

  it.effect("registers a new ChatGPT agent on first sign-in with a loopback callback", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      const url = yield* authorize()
      const redirect = new URL(url.searchParams.get("redirect_uri") ?? "")
      expect(`${url.origin}${url.pathname}`).toBe("https://auth.openai.com/api/accounts/authorize")
      expect(Object.fromEntries(url.searchParams)).toMatchObject({
        client_id: "dynamic_agent_client",
        agent_name_hint: "Redcode",
        response_type: "code",
        scope: "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
        resource: "https://api.openai.com/v1",
        code_challenge_method: "S256",
      })
      expect(url.searchParams.get("state")).toBeTruthy()
      expect(url.searchParams.get("nonce")).toBeTruthy()
      expect(url.searchParams.get("code_challenge")).toBeTruthy()
      const hostID = url.searchParams.get("ext_agent_host_id")
      expect(hostID).toMatch(/^urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
      const kv = yield* KV.Service
      const storage = PluginHost.storage(kv, ChatGPTPlugin.id)
      expect(yield* storage.get("chatgpt-agent-host-id")).toBe(hostID)
      expect((yield* authorize()).searchParams.get("ext_agent_host_id")).toBe(hostID)
      expect(redirect.hostname).toBe("127.0.0.1")
      expect(redirect.pathname).toBe("/auth/callback")
      expect(Number(redirect.port)).toBeGreaterThan(0)
    }),
  )

  it.live("waits to show browser success until the sign-in callback succeeds", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      const integrations = yield* Integration.Service
      const attempt = yield* integrations.oauth.connect({
        integrationID: Integration.ID.make("openai"),
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
      })
      const authorization = new URL(attempt.url)
      const callback = new URL(authorization.searchParams.get("redirect_uri") ?? "")
      callback.searchParams.set("code", "test-code")
      callback.searchParams.set("state", authorization.searchParams.get("state") ?? "")
      const response = yield* Effect.promise(() => fetch(callback))
      expect(response.status).toBe(400)
      expect(yield* Effect.promise(() => response.text())).toContain("did not return a client ID")
    }),
  )

  it.live("sends the complete error page before closing an invalid callback", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      const integrations = yield* Integration.Service
      const attempt = yield* integrations.oauth.connect({
        integrationID: Integration.ID.make("openai"),
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
      })
      const authorization = new URL(attempt.url)
      const callback = new URL(authorization.searchParams.get("redirect_uri") ?? "")
      callback.searchParams.set("code", "test-code")
      callback.searchParams.set("state", "invalid")
      const response = yield* Effect.promise(() => fetch(callback))
      expect(response.status).toBe(400)
      const body = yield* Effect.promise(() => response.text())
      expect(body).toContain("Invalid OAuth state")
      expect(body).toContain("</html>")
    }),
  )

  it.effect("reauthorizes with the client ID issued to an existing ChatGPT connection", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const kv = yield* KV.Service
      const hostID = "urn:uuid:00000000-0000-4000-8000-000000000000"
      yield* PluginHost.storage(kv, ChatGPTPlugin.id).set("chatgpt-agent-host-id", hostID)
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chatgpt-token",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued" },
        }),
      })
      yield* addPlugin()
      const url = yield* authorize()
      expect(url.searchParams.get("client_id")).toBe("oaiapp_issued")
      expect(url.searchParams.has("agent_name_hint")).toBe(false)
      expect(url.searchParams.get("ext_agent_host_id")).toBe(hostID)
      expect(new URL(url.searchParams.get("redirect_uri") ?? "").hostname).toBe("127.0.0.1")
    }),
  )

  it.live("rejects a reauthorization callback that returns a different client ID", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chatgpt-token",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued" },
        }),
      })
      yield* addPlugin()
      const integrations = yield* Integration.Service
      const attempt = yield* integrations.oauth.connect({
        integrationID: Integration.ID.make("openai"),
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
      })
      const authorization = new URL(attempt.url)
      expect(authorization.searchParams.get("client_id")).toBe("oaiapp_issued")
      const callback = new URL(authorization.searchParams.get("redirect_uri") ?? "")
      callback.searchParams.set("code", "test-code")
      callback.searchParams.set("state", authorization.searchParams.get("state") ?? "")
      callback.searchParams.set("client_id", "oaiapp_other")
      const response = yield* Effect.promise(() => fetch(callback))
      expect(response.status).toBe(400)
      expect(yield* Effect.promise(() => response.text())).toContain("different client")
      expect(yield* credentials.list(Integration.ID.make("openai"))).toHaveLength(1)
    }),
  )

  it.effect("moves only token-sharing credentials to the new method ID and caches their saved models", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      const kv = yield* KV.Service
      const legacy = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-browser"),
          access: "codex-token",
          refresh: "codex-refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { accountID: "acct_123" },
        }),
      })
      const snapshot = [
        {
          slug: "gpt-5.5",
          display_name: "GPT-5.5",
          visibility: "list",
          supported_in_api: true,
          context_window: 272_000,
          input_modalities: ["text"],
        },
      ]
      const sharing = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-browser"),
          access: "sharing-token",
          refresh: "sharing-refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued", models: snapshot },
        }),
      })

      yield* addPlugin(unavailableModels)
      expect((yield* credentials.get(legacy.id))?.value).toMatchObject({ methodID: "chatgpt-browser" })
      expect((yield* credentials.get(sharing.id))?.value).toMatchObject({
        methodID: "chatgpt-token-sharing",
        access: "sharing-token",
        metadata: { clientID: "oaiapp_issued" },
      })
      expect(
        yield* PluginHost.storage(kv, ChatGPTPlugin.id).get(`models:v2:credential:${sharing.id}:oaiapp_issued`),
      ).toEqual({ updatedAt: 0, models: snapshot })
    }),
  )

  itWithCatalog.effect("routes ChatGPT over HTTP with only models returned by the selected account", () =>
    Effect.gen(function* () {
      const catalog = yield* Provider.Service
      const models = yield* Model.Service
      const credentials = yield* Credential.Service
      yield* catalog.transform((catalog) => {
        catalog.update(Provider.ID.openai, (draft) => {
          draft.package = "@opencode/ai/providers/openai"
          draft.settings = { transport: "websocket" }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.5"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 128_000 }
          model.cost = [
            {
              input: Money.USDPerMillionTokens.make(1),
              output: Money.USDPerMillionTokens.make(2),
              cache: {
                read: Money.USDPerMillionTokens.make(0.1),
                write: Money.USDPerMillionTokens.zero,
              },
            },
          ]
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.5-pro"), () => {})
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.4"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 64_000 }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.4-pro"), (model) => {
          model.modelID = Model.ID.make("gpt-5.4")
          model.body = { reasoning: { mode: "pro" } }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.6"), () => {})
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.6-sol"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 128_000 }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-4.1"), () => {})
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-6-astra"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 128_000 }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.10"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 128_000 }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5"), () => {})
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.04-astra"), () => {})
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-4.99"), () => {})
        for (const id of [
          "gpt-5.5-fast",
          "gpt-5.6-luna",
          "gpt-5.6-luna-fast",
          "gpt-5.6-sol-fast",
          "gpt-5.6-terra",
          "gpt-5.6-terra-fast",
          "gpt-6-astra-fast",
          "gpt-6-luna",
          "gpt-6-luna-fast",
          "gpt-6-sol",
          "gpt-6-sol-fast",
          "gpt-6.1-sol",
          "gpt-6.1-sol-fast",
        ])
          catalog.models.update(Provider.ID.openai, Model.ID.make(id), () => {})
      })
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "chatgpt-token",
          refresh: "refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued" },
        }),
      })
      yield* addPlugin()

      const direct = yield* request(Provider.ID.openai, "https://api.openai.com/v1")

      const provider = required(yield* catalog.get(Provider.ID.openai))
      expect(provider.package).toBe("@opencode/ai/providers/openai")
      expect(provider.settings?.transport).toBe("http")
      expect(provider.settings?.baseURL).toBe("https://api.openai.com/v1")
      expect(provider.headers).not.toHaveProperty("x-openai-chatpass-test")
      expect(direct.baseURL).toBe("https://api.openai.com/v1")
      expect(direct.headers).toEqual({
        "session-id": "ses_test",
        "thread-id": "ses_test",
        "x-client-request-id": "ses_test",
      })
      expect(direct.hasHttpHooks).toBe(false)
      const sessions = yield* Session.Service
      const location = yield* Location.Service
      const parent = yield* sessions.create({ location: { directory: location.directory } })
      const child = yield* sessions.create({ parentID: parent.id })
      expect((yield* request(Provider.ID.openai, "https://api.openai.com/v1", child.id)).headers).toEqual({
        "session-id": parent.id,
        "thread-id": child.id,
        "x-client-request-id": child.id,
      })
      const grandchild = yield* sessions.create({ parentID: child.id })
      expect((yield* request(Provider.ID.openai, "https://api.openai.com/v1", grandchild.id)).headers).toEqual({
        "session-id": parent.id,
        "thread-id": grandchild.id,
        "x-client-request-id": grandchild.id,
      })
      const eligible = required(yield* models.get(Provider.ID.openai, Model.ID.make("gpt-5.5")))
      expect(eligible.package).toBe("@opencode/ai/providers/openai")
      expect(eligible.headers).not.toHaveProperty("x-openai-chatpass-test")
      expect(eligible.cost).toEqual([])
      expect(eligible.limit).toEqual({ context: 1_050_000, input: 922_000, output: 128_000 })
      expect(eligible.enabled).toBe(true)
      const gpt56 = required(yield* models.get(Provider.ID.openai, Model.ID.make("gpt-5.6-sol")))
      expect(gpt56.enabled).toBe(true)
      expect(gpt56.limit).toEqual({ context: 1_050_000, input: 922_000, output: 128_000 })
      expect(required(yield* models.get(Provider.ID.openai, Model.ID.make("gpt-6-astra"))).enabled).toBe(true)
      for (const id of [
        "gpt-5.5-pro",
        "gpt-5.4-pro",
        "gpt-5.4",
        "gpt-5.6",
        "gpt-4.1",
        "gpt-5.10",
        "gpt-5",
        "gpt-5.04-astra",
        "gpt-4.99",
      ])
        expect(yield* models.get(Provider.ID.openai, Model.ID.make(id))).toBeUndefined()
      expect(
        (yield* models.available())
          .filter((model) => model.providerID === Provider.ID.openai)
          .map((model) => model.id)
          .sort(),
      ).toEqual(["gpt-5.5", "gpt-5.6-sol", "gpt-6-astra", "gpt-6.1-sol"].map((id) => Model.ID.make(id)))
    }),
  )

  it.effect("keeps the full OpenAI catalog under an API key connection", () =>
    Effect.gen(function* () {
      const catalog = yield* Provider.Service
      const models = yield* Model.Service
      const credentials = yield* Credential.Service
      yield* catalog.transform((catalog) => {
        catalog.update(Provider.ID.openai, (draft) => {
          draft.package = "@opencode/ai/providers/openai"
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-5.5"), (model) => {
          model.limit = { context: 1_050_000, input: 922_000, output: 128_000 }
        })
        catalog.models.update(Provider.ID.openai, Model.ID.make("gpt-4.1"), () => {})
      })
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.Key.make({ type: "key", key: "sk-test" }),
      })
      yield* addPlugin()
      yield* addLegacyPlugin()

      const direct = yield* request(Provider.ID.openai, "https://api.openai.com/v1")

      const provider = required(yield* catalog.get(Provider.ID.openai))
      const model = required(yield* models.get(Provider.ID.openai, Model.ID.make("gpt-5.5")))
      expect(model.package).toBe("@opencode/ai/providers/openai")
      expect(model.enabled).toBe(true)
      expect(model.limit).toEqual({ context: 1_050_000, input: 922_000, output: 128_000 })
      expect(provider.settings?.transport).toBe("websocket")
      expect(model.settings?.transport).toBeUndefined()
      expect(direct.baseURL).toBe("https://api.openai.com/v1")
      expect(direct.headers).toEqual({})
      expect(direct.hasHttpHooks).toBe(false)
      expect(provider.headers).not.toHaveProperty("x-openai-chatpass-test")
      expect(required(yield* models.get(Provider.ID.openai, Model.ID.make("gpt-4.1"))).enabled).toBe(true)
    }),
  )

  it.live("switches between token-sharing and Codex credentials without mixing their routes", () =>
    Effect.gen(function* () {
      const catalog = yield* Provider.Service
      const credentials = yield* Credential.Service
      const kv = yield* KV.Service
      yield* catalog.transform((editor) => {
        editor.update(Provider.ID.openai, (provider) => {
          provider.package = "@opencode/ai/providers/openai"
        })
        editor.models.update(Provider.ID.openai, Model.ID.make("gpt-5.5"), () => {})
      })
      const legacy = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-browser"),
          access: "codex-token",
          refresh: "codex-refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { accountID: "acct_123" },
        }),
      })
      yield* PluginHost.storage(kv, ChatGPTPlugin.id).set("models:oaiapp_issued", [
        {
          slug: "gpt-5.5",
          display_name: "GPT-5.5",
          visibility: "list",
          supported_in_api: true,
          context_window: 272_000,
          input_modalities: ["text"],
        },
      ])
      const sharing = yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.OAuth.make({
          type: "oauth",
          methodID: Integration.MethodID.make("chatgpt-token-sharing"),
          access: "sharing-token",
          refresh: "sharing-refresh",
          expires: Date.now() + 60 * 60_000,
          metadata: { clientID: "oaiapp_issued" },
        }),
      })
      yield* addPlugin()
      yield* addLegacyPlugin()
      expect((yield* catalog.get(Provider.ID.openai))?.settings?.baseURL).toBe("https://api.openai.com/v1")

      yield* credentials.activate(legacy.id)
      const codex = yield* catalog.get(Provider.ID.openai).pipe(
        Effect.repeat({
          until: (item) => item?.settings?.baseURL === "https://chatgpt.com/backend-api/codex",
          schedule: Schedule.spaced("10 millis"),
        }),
        Effect.timeout("2 seconds"),
      )
      expect(codex?.headers?.["chatgpt-account-id"]).toBe("acct_123")

      yield* credentials.activate(sharing.id)
      const direct = yield* catalog.get(Provider.ID.openai).pipe(
        Effect.repeat({
          until: (item) => item?.settings?.baseURL === "https://api.openai.com/v1",
          schedule: Schedule.spaced("10 millis"),
        }),
        Effect.timeout("2 seconds"),
      )
      expect(direct?.settings?.transport).toBe("http")
      expect(direct?.headers?.["chatgpt-account-id"]).toBeUndefined()
    }),
  )

  it.effect("omits the default output limit from OpenAI steps and compaction", () =>
    Effect.gen(function* () {
      yield* addPlugin()
      yield* addLegacyPlugin()
      const hooks = yield* PluginHooks.Service
      const maxTokens = (providerID: Provider.ID) =>
        Effect.gen(function* () {
          const draft = {
            sessionID: Session.ID.make("ses_test"),
            model: Model.Ref.make({ providerID, id: Model.ID.make("gpt-5.5") }),
            system: [],
            messages: [],
            options: { maxTokens: 128_000 },
          }
          const events = [
            yield* hooks.trigger("session", "context", { ...draft, agent: Agent.ID.make("build"), tools: {} }),
            yield* hooks.trigger("session", "compaction", { ...draft, agent: Agent.ID.make("build"), tools: {} }),
          ]
          return events.map((event) => event.options.maxTokens)
        })

      expect(yield* maxTokens(Provider.ID.openai)).toEqual([undefined, undefined])
      expect(yield* maxTokens(Provider.ID.azure)).toEqual([128_000, 128_000])
    }),
  )

  for (const connection of ["chatgpt", "key"] as const) {
    it.effect(`${connection} compaction uses plugin defaults but allows later model and variant overrides`, () =>
      Effect.gen(function* () {
        const catalog = yield* Provider.Service
        const models = yield* Model.Service
        const credentials = yield* Credential.Service
        const providerID = Provider.ID.openai
        const baseID = Model.ID.make("gpt-5.5")
        const modelID = Model.ID.make("gpt-5.6-sol")
        const variantID = Model.ID.make("gpt-6-astra")
        // const kv = yield* KV.Service
        yield* catalog.transform((editor) => {
          editor.update(providerID, (provider) => {
            provider.package = "@opencode/ai/providers/openai/responses"
          })
          for (const id of [baseID, modelID, variantID])
            editor.models.update(providerID, id, (model) => {
              model.modelID = baseID
            })
          editor.models.update(providerID, modelID, (model) => {
            model.settings = { compaction: { type: "native" } }
          })
        })
        yield* credentials.create({
          integrationID: Integration.ID.make("openai"),
          value:
            connection === "chatgpt"
              ? Credential.OAuth.make({
                  type: "oauth",
                  methodID: Integration.MethodID.make("chatgpt-token-sharing"),
                  access: "chatgpt-token",
                  refresh: "refresh",
                  expires: Date.now() + 60_000,
                  metadata: { clientID: "oaiapp_issued" },
                })
              : Credential.Key.make({ type: "key", key: "sk-test" }),
        })
        // if (connection === "chatgpt")
        //   yield* PluginHost.storage(kv, ChatGPTPlugin.id).set("models:oaiapp_issued", [
        //     {
        //       slug: "gpt-5.5",
        //       display_name: "GPT-5.5",
        //       visibility: "list",
        //       supported_in_api: true,
        //       context_window: 272_000,
        //       input_modalities: ["text"],
        //     },
        //   ])
        yield* addPlugin()
        yield* addLegacyPlugin()
        const resolver = yield* ModelResolver.Service
        const resolve = (id: Model.ID, variant?: Model.VariantID) =>
          models.get(providerID, id).pipe(
            Effect.flatMap((model) => resolver.resolveModel(required(model), variant)),
            Effect.map((result) => result.compaction),
          )

        expect(yield* resolve(baseID)).toEqual(connection === "chatgpt" ? { type: "summary" } : undefined)
        expect(yield* resolve(modelID)).toEqual({ type: connection === "chatgpt" ? "summary" : "native" })

        // A later provider default does not override the ChatGPT model policy.
        yield* catalog.transform((editor) => {
          editor.update(providerID, (provider) => {
            provider.settings = { compaction: { type: "native" } }
          })
        })
        expect(yield* resolve(baseID)).toEqual({ type: connection === "chatgpt" ? "summary" : "native" })

        yield* catalog.transform((editor) => {
          editor.update(providerID, (provider) => {
            provider.settings = { compaction: { type: "summary" } }
          })
        })
        yield* models.transform((editor) => {
          editor.update(providerID, modelID, (model) => {
            model.settings = { compaction: { type: "native" } }
          })
          editor.update(providerID, variantID, (model) => {
            model.settings = { compaction: { type: "summary" } }
            model.variants = [{ id: Model.VariantID.make("high"), settings: { compaction: { type: "native" } } }]
          })
        })
        expect(yield* resolve(baseID)).toEqual({ type: "summary" })
        expect(yield* resolve(modelID)).toEqual({ type: "native" })
        expect(yield* resolve(variantID, Model.VariantID.make("high"))).toEqual({ type: "native" })
      }).pipe(Effect.provide(ModelResolver.layer)),
    )
  }

  for (const connection of ["chatgpt", "key"] as const) {
    it.effect(`${connection} sends mid-session reasoning effort switches in a form its backend accepts`, () =>
      Effect.gen(function* () {
        const catalog = yield* Provider.Service
        const models = yield* Model.Service
        const credentials = yield* Credential.Service
        const modelID = Model.ID.make("gpt-6.1-sol")
        yield* catalog.transform((editor) => {
          editor.update(Provider.ID.openai, (provider) => {
            provider.package = "@opencode/ai/providers/openai"
          })
          editor.models.update(Provider.ID.openai, modelID, (model) => {
            model.variants = ["high", "max"].map((effort) => ({
              id: Model.VariantID.make(effort),
              settings: { reasoningEffort: effort },
            }))
          })
        })
        yield* credentials.create({
          integrationID: Integration.ID.make("openai"),
          value:
            connection === "chatgpt"
              ? Credential.OAuth.make({
                  type: "oauth",
                  methodID: Integration.MethodID.make("chatgpt-token-sharing"),
                  access: "chatgpt-token",
                  refresh: "refresh",
                  expires: Date.now() + 60_000,
                  metadata: { clientID: "oaiapp_issued" },
                })
              : Credential.Key.make({ type: "key", key: "sk-test" }),
        })
        yield* addPlugin()
        yield* addLegacyPlugin()
        const resolver = yield* ModelResolver.Service
        const model = required(yield* models.get(Provider.ID.openai, modelID))
        const body = (variant: string, messages: ReadonlyArray<Message>) =>
          resolver.resolveModel(model, Model.VariantID.make(variant)).pipe(
            Effect.flatMap((resolved) => compileRequest(LLM.request({ model: resolved.model, messages }))),
            Effect.map((compiled) => compiled.body),
          )
        const switched = [
          Message.user("a"),
          Message.assistant("b"),
          Message.effort({ effort: "max", previous: "high" }),
          Message.user("c"),
        ]
        const switchedBack = [
          ...switched,
          Message.assistant("d"),
          Message.effort({ effort: "high", previous: "max" }),
          Message.user("e"),
        ]
        const user = (text: string) => ({ role: "user", content: [{ type: "input_text", text }] })
        const assistant = (text: string) => ({ role: "assistant", content: [{ type: "output_text", text }] })
        const update = (effort: string) => ({ type: "configuration_update", reasoning: { effort } })

        expect([yield* body("max", switched), yield* body("high", switchedBack)]).toMatchObject(
          {
            chatgpt: [
              { reasoning: { effort: "max" }, input: [user("a"), assistant("b"), user("c")] },
              {
                reasoning: { effort: "high" },
                input: [user("a"), assistant("b"), user("c"), assistant("d"), user("e")],
              },
            ],
            key: [
              { reasoning: { effort: "high" }, input: [user("a"), assistant("b"), update("max"), user("c")] },
              {
                reasoning: { effort: "high" },
                input: [user("a"), assistant("b"), update("max"), user("c"), assistant("d"), update("high"), user("e")],
              },
            ],
          }[connection],
        )
      }).pipe(Effect.provide(ModelResolver.layer)),
    )
  }

  it.effect("selects WebSocket only from explicit policy", () =>
    Effect.gen(function* () {
      const credentials = yield* Credential.Service
      yield* credentials.create({
        integrationID: Integration.ID.make("openai"),
        value: Credential.Key.make({ type: "key", key: "sk-test" }),
      })
      yield* addPlugin()
      yield* addGithubCopilotPlugin()
      const executor = { execute: () => Effect.die("unused WebSocket execution") }
      const transport = SessionModelTransport.Service.of({
        bind: () => executor,
        close: () => Effect.void,
        closeAll: Effect.void,
      })
      const sessionID = Session.ID.make("ses_websocket_hooks")
      const agentID = Agent.ID.make("build")
      const route = OpenAIResponses.route.with({
        id: "deployment-responses",
        provider: Provider.ID.azure,
      })
      const prepare = (preference?: Provider.Transport) =>
        Effect.gen(function* () {
          const model = SessionRunnerModel.resolved(route.model({ id: "gpt-5.5" }), {
            capabilities: { tools: true, input: ["text"], output: ["text"] },
            cost: [],
            limit: { context: 200_000, output: 32_000 },
            transport: preference,
          })
          const requests = yield* SessionModelRequest.Service
          return yield* requests.primary({
            session: Session.Info.make({
              id: sessionID,
              projectID: Project.ID.global,
              cost: Money.USD.zero,
              tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
              time: { created: DateTime.makeUnsafe(0), updated: DateTime.makeUnsafe(0) },
              location: Location.Ref.make({ directory: AbsolutePath.make("/project") }),
            }),
            agent: agentID,
            model,
            tools: { definitions: [], execute: () => Effect.die("unused tool execution") },
            system: [],
            messages: [],
            webSocket: "session",
          })
        }).pipe(
          Effect.provide(SessionModelRequest.layer),
          Effect.provideService(SessionModelTransport.Service, transport),
        )

      const prepared = yield* prepare("websocket")
      const defaulted = yield* prepare()
      const disabled = yield* prepare("http")

      expect(prepared.options.webSocket).toBe(executor)
      // WebSocket selection retains the HTTP guard for a transport fallback.
      expect(prepared.options.http).toBeDefined()
      expect(defaulted.options.webSocket).toBeUndefined()
      expect(disabled.options.webSocket).toBeUndefined()
    }),
  )
})
