import { Effect, Queue } from "effect"
import { HttpApiBuilder } from "effect/unstable/httpapi"
import { InvalidRequestError, UnauthorizedError } from "@opencode/protocol/errors"
import {
  WORKER_TUNNEL_DIRECTORIES_HEADER,
  WORKER_TUNNEL_ID_HEADER,
  WORKER_TUNNEL_INVITATION_HEADER,
  WORKER_TUNNEL_TOKEN_HEADER,
} from "@opencode/protocol/groups/workers"
import { Api } from "../api"
import { Workers } from "../workers"
import { ServerAccess } from "@opencode/protocol/server-access"
import { ConsoleForbiddenError } from "@opencode/protocol/console"
import { HttpServerResponse } from "effect/unstable/http"
import { Socket } from "effect/unstable/socket"
import { workerEnrollmentPage } from "../worker-enrollment-page"

export const WorkersHandler = HttpApiBuilder.group(Api, "server.workers", (handlers) =>
  Effect.gen(function* () {
    const workers = yield* Workers.Service
    const call = <A>(run: () => Promise<A>) =>
      Effect.tryPromise({
        try: run,
        catch: (error) =>
          error instanceof ConsoleForbiddenError || error instanceof UnauthorizedError
            ? error
            : new InvalidRequestError({ message: error instanceof Error ? error.message : "Worker operation failed" }),
      })
    const scoped = <A>(run: (scope: ServerAccess.Principal | undefined) => Promise<A>) =>
      Effect.flatMap(ServerAccess.Current, (scope) => call(() => run(scope)))
    return handlers
      .handle("workers.plan", (ctx) => scoped((scope) => workers.plan(ctx.payload, scope)))
      .handle("workers.plans", () => scoped((scope) => workers.plans(scope)))
      .handle("workers.reviewPlan", (ctx) => scoped((scope) => workers.reviewPlan(ctx.params.id, scope)))
      .handle("workers.advancePlan", (ctx) => scoped((scope) => workers.advancePlan(ctx.params.id, ctx.payload, scope)))
      .handle("workers.planWorkspace", (ctx) => scoped((scope) => workers.planWorkspace(ctx.payload, scope)))
      .handle("workers.enrollmentPage", () =>
        Effect.succeed(
          HttpServerResponse.text(workerEnrollmentPage, {
            contentType: "text/html",
            headers: { "cache-control": "no-store", "referrer-policy": "no-referrer" },
          }),
        ),
      )
      .handle("workers.invite", (ctx) => scoped((scope) => workers.invite(ctx.payload, scope)))
      .handle("workers.revokeInvitation", (ctx) => scoped((scope) => workers.revokeInvitation(ctx.params.code, scope)))
      .handle("workers.enroll", (ctx) => call(() => workers.enroll(ctx.payload)))
      .handleRaw("workers.tunnel", (ctx) =>
        Effect.gen(function* () {
          const invitation = ctx.request.headers[WORKER_TUNNEL_INVITATION_HEADER]
          const rawDirs = ctx.request.headers[WORKER_TUNNEL_DIRECTORIES_HEADER]
          const workerIDHeader = ctx.request.headers[WORKER_TUNNEL_ID_HEADER]
          const tokenHeader = ctx.request.headers[WORKER_TUNNEL_TOKEN_HEADER]

          const auth = yield* call(async () => {
            if (invitation) {
              const directories = (() => {
                try {
                  const parsed = JSON.parse(rawDirs ?? "[]")
                  return Array.isArray(parsed) && parsed.every((item) => typeof item === "string") ? parsed : []
                } catch {
                  return []
                }
              })()
              if (!directories.length) throw new Error("Tunnel enrollment requires x-redcode-worker-directories")
              const enrolled = await workers.enrollTunnel({ code: invitation, directories })
              return { workerID: enrolled.worker.id, issuedToken: enrolled.token }
            }
            if (workerIDHeader && tokenHeader) {
              const worker = await workers.authenticateTunnel(workerIDHeader, tokenHeader)
              return { workerID: worker.id, issuedToken: undefined }
            }
            throw new UnauthorizedError({ message: "Worker tunnel requires an invitation code or worker token" })
          })

          const socket = yield* Effect.orDie(ctx.request.upgrade)
          const write = yield* socket.writer
          const outbox = yield* Queue.unbounded<string | Socket.CloseEvent>()
          const send = (payload: string) => {
            Queue.offerUnsafe(outbox, payload)
          }
          const close = () => {
            Queue.offerUnsafe(outbox, new Socket.CloseEvent(1000, "tunnel replaced"))
          }
          const connectionID = workers.tunnel.attach(auth.workerID, send, close)
          send(
            JSON.stringify({
              type: "welcome",
              workerId: auth.workerID,
              ...(auth.issuedToken ? { token: auth.issuedToken } : {}),
            }),
          )

          const drain = Effect.gen(function* () {
            while (true) {
              const frame = yield* Queue.take(outbox)
              yield* write(frame)
              if (frame instanceof Socket.CloseEvent) return
            }
          }).pipe(Effect.catch(() => Effect.void))

          yield* Effect.ensuring(
            Effect.raceFirst(
              drain,
              socket
                .runRaw((data) => Effect.sync(() => workers.tunnel.handleMessage(auth.workerID, connectionID, data)))
                .pipe(Effect.catch(() => Effect.void)),
            ),
            Effect.sync(() => workers.tunnel.detach(auth.workerID, connectionID)),
          )
          return HttpServerResponse.empty()
        }),
      )
      .handle("workers.control", (ctx) => scoped((scope) => workers.control(ctx.params.id, ctx.payload, scope)))
      .handle("workers.resources", (ctx) => scoped((scope) => workers.resources(ctx.params.id, scope)))
      .handle("workers.memory", (ctx) => scoped((scope) => workers.memory(ctx.params.id, scope)))
      .handle("workers.memoryCaptures", (ctx) => scoped((scope) => workers.memoryCaptures(ctx.params.id, scope)))
      .handle("workers.startMemoryCapture", (ctx) =>
        scoped((scope) => workers.startMemoryCapture(ctx.params.id, ctx.payload, scope)),
      )
      .handle("workers.cancelMemoryCapture", (ctx) =>
        scoped((scope) => workers.cancelMemoryCapture(ctx.params.id, ctx.params.captureID, scope)),
      )
      .handle("workers.deleteMemoryCapture", (ctx) =>
        scoped((scope) => workers.deleteMemoryCapture(ctx.params.id, ctx.params.captureID, scope)),
      )
      .handle("workers.downloadMemoryCapture", (ctx) =>
        scoped((scope) => workers.downloadMemoryCapture(ctx.params.id, ctx.params.captureID, scope)),
      )
      .handle("workers.attention", (ctx) => scoped((scope) => workers.attention(ctx.params.id, scope)))
      .handle("workers.answer", (ctx) => scoped((scope) => workers.answer(ctx.params.id, ctx.payload, scope)))
      .handle("workers.list", () => scoped((scope) => workers.list(scope)))
      .handle("workers.local.add", (ctx) => scoped((scope) => workers.add(ctx.payload, scope)))
      .handle("workers.add", (ctx) => scoped((scope) => workers.add(ctx.payload, scope)))
      .handle("workers.remove", (ctx) => scoped((scope) => workers.remove(ctx.params.id, scope)))
      .handle("workers.probe", (ctx) => scoped((scope) => workers.probe(ctx.params.id, scope)))
      .handle("workers.submit", (ctx) => scoped((scope) => workers.submit(ctx.payload, scope)))
      .handle("workers.recover", (ctx) => scoped((scope) => workers.recover(ctx.params.id, ctx.payload.task, scope)))
      .handle("workers.collect", (ctx) => scoped((scope) => workers.collect(ctx.params.id, ctx.payload.task, scope)))
  }),
)
