import { PersistentPty } from "@opencode/core/persistent-pty"
import { Session } from "@opencode/core/session"
import { ManagedPolicy } from "@opencode/core/managed-policy"
import { PtyTicket } from "@opencode/core/pty/ticket"
import { ForbiddenError, PtyNotFoundError, ServiceUnavailableError } from "@opencode/protocol/errors"
import {
  PTY_CONNECT_TICKET_QUERY,
  PTY_CONNECT_TOKEN_HEADER,
  PTY_CONNECT_TOKEN_HEADER_VALUE,
} from "@opencode/protocol/groups/persistent-pty"
import { Deferred, Effect, Option, Queue, Schedule, Stream } from "effect"
import { HttpServerRequest, HttpServerResponse } from "effect/unstable/http"
import { HttpApiBuilder, HttpApiSchema } from "effect/unstable/httpapi"
import { Socket } from "effect/unstable/socket"
import { Api } from "../api"
import { CorsConfig, isAllowedRequestOrigin } from "../cors"
import { runPtySocket } from "./pty-socket"
import { makePtyOutbox } from "./pty-outbox"
import { PtySockets } from "../pty-sockets"
import { makeMediaGet } from "./media"
import { terminalLaunchBinding } from "../persistent-pty-policy"

export const PersistentPtyHandler = HttpApiBuilder.group(Api, "server.experimental", (handlers) =>
  Effect.gen(function* () {
    const sockets = yield* PtySockets.Service
    const tickets = yield* PtyTicket.Service
    const cors = yield* CorsConfig
    const pty = yield* PersistentPty.Service
    const mediaGet = yield* makeMediaGet
    const sessions = yield* Session.Service
    const managedPolicy = Option.getOrUndefined(yield* Effect.serviceOption(ManagedPolicy.Service))

    const binding = Effect.fn("PersistentPtyHandler.binding")(function* (
      request: HttpServerRequest.HttpServerRequest,
      sessionID: Session.ID,
      inherited?: PersistentPty.Info["launch"],
    ) {
      const info = yield* sessions.get(sessionID).pipe(Effect.catchTag("Session.NotFoundError", () => Effect.succeed(undefined)))
      return terminalLaunchBinding({
        request,
        session: info,
        sessionID,
        policy: managedPolicy?.current() ?? { statements: [] },
        credential: inherited?.scope.credential,
        origin: inherited?.origin,
      })
    })

    return handlers
      .handleRaw("media.get", (ctx) => mediaGet(ctx.params.hash, ctx.request))
      .handle(
        "persistentPty.read",
        Effect.fn(function* (ctx) {
          return { data: yield* pty.read(ctx.params.sessionID, ctx.query.lines).pipe(mapUnavailable) }
        }),
      )
      .handle(
        "persistentPty.list",
        Effect.fn(function* (ctx) {
          return { data: yield* pty.list(ctx.params.sessionID).pipe(mapUnavailable) }
        }),
      )
      .handle(
        "persistentPty.create",
        Effect.fn(function* (ctx) {
          const request = yield* HttpServerRequest.HttpServerRequest
          return {
            data: yield* pty
              .create(ctx.params.sessionID, {
                command: ctx.payload.command,
                args: ctx.payload.args,
                cwd: ctx.payload.cwd,
                title: ctx.payload.title,
                env: ctx.payload.env,
                cols: ctx.payload.size?.cols,
                rows: ctx.payload.size?.rows,
                launch: yield* binding(request, ctx.params.sessionID),
              })
              .pipe(Effect.catchTag("PersistentPty.UnavailableError", unavailable)),
          }
        }),
      )
      .handle(
        "persistentPty.shutdown",
        Effect.fn(function* () {
          yield* pty.shutdown().pipe(mapUnavailable)
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "persistentPty.handoff",
        Effect.fn(function* () {
          return { handoff: yield* pty.handoff().pipe(mapUnavailable) }
        }),
      )
      .handle(
        "persistentPty.get",
        Effect.fn(function* (ctx) {
          return { data: yield* pty.get(ctx.params.ptyID).pipe(mapTerminalError) }
        }),
      )
      .handle(
        "persistentPty.update",
        Effect.fn(function* (ctx) {
          yield* pty
            .resize(ctx.params.ptyID, ctx.payload.size.cols, ctx.payload.size.rows, ctx.payload.attachmentID)
            .pipe(mapTerminalError)
          return { data: yield* pty.get(ctx.params.ptyID).pipe(mapTerminalError) }
        }),
      )
      .handle(
        "persistentPty.snapshot",
        Effect.fn(function* (ctx) {
          return { data: yield* pty.snapshot(ctx.params.ptyID).pipe(mapTerminalError) }
        }),
      )
      .handle(
        "persistentPty.remove",
        Effect.fn(function* (ctx) {
          yield* pty.remove(ctx.params.ptyID).pipe(mapTerminalError)
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "persistentPty.connectToken",
        Effect.fn(function* (ctx) {
          const request = yield* HttpServerRequest.HttpServerRequest
          if (
            request.headers[PTY_CONNECT_TOKEN_HEADER] !== PTY_CONNECT_TOKEN_HEADER_VALUE ||
            !isAllowedRequestOrigin(request.headers.origin, request.headers.host, cors)
          )
            return yield* new ForbiddenError({ message: "Invalid persistent PTY connect token request" })
          const terminal = yield* pty.get(ctx.params.ptyID).pipe(mapTerminalError)
          return {
            data: yield* tickets.issue({
              ptyID: ctx.params.ptyID,
              launch: yield* binding(request, terminal.sessionID, terminal.launch),
            }),
          }
        }),
      )
      .handleRaw(
        "persistentPty.connect",
        Effect.fn("PersistentPtyHandler.connect")(function* (ctx) {
          if (!isAllowedRequestOrigin(ctx.request.headers.origin, ctx.request.headers.host, cors))
            return HttpServerResponse.empty({ status: 403 })

          const url = new URL(ctx.request.url, "http://localhost")
          const ticket = url.searchParams.get(PTY_CONNECT_TICKET_QUERY)
          const ticketScope = ticket ? yield* tickets.take({ ticket, ptyID: ctx.params.ptyID }) : undefined
          if (ticket && !ticketScope) return HttpServerResponse.empty({ status: 403 })

          const cursor = Number(url.searchParams.get("cursor") ?? "0")
          const role = url.searchParams.get("role") === "observer" ? "observer" : "controller"
          const framedInput = url.searchParams.get("input_protocol") === "1"
          const attachmentID = url.searchParams.get("attachment_id") ?? crypto.randomUUID()
          if (!Number.isSafeInteger(cursor) || cursor < 0) return HttpServerResponse.empty({ status: 400 })

          const socket = yield* Effect.orDie(ctx.request.upgrade)
          const write = yield* socket.writer
          const outbox = yield* makePtyOutbox(write)
          const closed = yield* Deferred.make<void>()
          const unregister = yield* sockets.register(
            Effect.sync(() => outbox.offer(new Socket.CloseEvent(1001, "server stopping"))).pipe(
              Effect.andThen(Deferred.await(closed)),
            ),
          )
          // runRaw invokes the callback in arrival order but forks the returned Effects. Queue synchronously here so
          // scheduling or daemon round trips cannot reorder keystrokes from one attachment.
          const input = yield* Queue.bounded<Uint8Array>(256)
          let inputBytes = 0
          let attachment: PersistentPty.Attachment | undefined
          // Bun's native ws upgrade must start before asynchronous daemon I/O.
          const onOpen = Effect.gen(function* () {
            attachment = yield* pty
              .attach(ctx.params.ptyID, {
                cursor,
                attachmentID,
                role,
                takeover: url.searchParams.get("takeover") === "true",
                onEvent: (event) => {
                  if (event.type === "output") outbox.offer(event.data)
                  if (event.type === "resized")
                    outbox.offer(
                      JSON.stringify({ ...event, checkpoint: Buffer.from(event.checkpoint).toString("base64") }),
                    )
                  if (event.type !== "output" && event.type !== "resized") outbox.offer(JSON.stringify(event))
                },
                onEnd: () => outbox.offer(new Socket.CloseEvent(1000)),
              })
              .pipe(
                Effect.catchTags({
                  "PersistentPty.NotFoundError": () => Effect.succeed(undefined),
                  "PersistentPty.UnavailableError": () => Effect.succeed(undefined),
                }),
              )
            if (!attachment) {
              outbox.offer(new Socket.CloseEvent(4404, "terminal unavailable"))
              return
            }

            outbox.offer(
              JSON.stringify({
                type: "attached",
                attachmentID,
                inputProtocol: framedInput ? 1 : 0,
                info: attachment.info,
                role: attachment.role,
                generation: attachment.generation,
                replay: {
                  requestedOffset: attachment.replay.requestedOffset,
                  availableOffset: attachment.replay.availableOffset,
                  endOffset: attachment.replay.endOffset,
                  truncated: attachment.replay.truncated,
                },
              }),
            )
            if (attachment.replay.data.length > 0) outbox.offer(attachment.replay.data)
            outbox.offer(JSON.stringify({ type: "replay_complete", endOffset: attachment.replay.endOffset }))
            attachment.activate()
          })

          yield* Stream.runForEach(Stream.fromQueue(input), (data) =>
            Effect.suspend(() => {
              inputBytes -= data.byteLength
              const active = attachment
              if (!active) return Effect.void
              if (!framedInput)
                return binding(ctx.request, active.info.sessionID, ticketScope?.launch).pipe(
                  Effect.flatMap((launch) =>
                    pty.input(
                      ctx.params.ptyID,
                      attachmentID,
                      active.info.size.cols,
                      active.info.size.rows,
                      data,
                      launch,
                    ),
                  ),
                  Effect.catchTag("PersistentPty.PolicyMismatchError", (error) =>
                    Effect.sync(() => outbox.offer(new Socket.CloseEvent(4403, error.message))),
                  ),
                  Effect.ignore,
                )
              if (data.byteLength < 5) return Effect.void
              const view = new DataView(data.buffer, data.byteOffset, data.byteLength)
              const type = data[0]
              const cols = view.getUint16(1)
              const rows = view.getUint16(3)
              if ((type !== 0 && type !== 1) || cols === 0 || rows === 0) return Effect.void
              if (type === 0) return pty.control(ctx.params.ptyID, attachmentID, cols, rows).pipe(Effect.ignore)
              return binding(ctx.request, active.info.sessionID, ticketScope?.launch).pipe(
                Effect.flatMap((launch) =>
                  pty.input(ctx.params.ptyID, attachmentID, cols, rows, data.subarray(5), launch),
                ),
                Effect.catchTag("PersistentPty.PolicyMismatchError", (error) =>
                  Effect.sync(() => outbox.offer(new Socket.CloseEvent(4403, error.message))),
                ),
                Effect.ignore,
              )
            }),
          ).pipe(Effect.forkScoped)
          // Keep idle persistent terminal sockets alive behind reverse proxies.
          yield* Effect.sleep("25 seconds").pipe(
            Effect.andThen(Effect.sync(() => outbox.offer(JSON.stringify({ type: "ping" })))),
            Effect.repeat(Schedule.forever),
            Effect.forkScoped,
          )
          yield* runPtySocket(
            outbox.drain,
            socket.runRaw(
              (message) => {
                const data = typeof message === "string" ? Buffer.from(message) : message
                if (
                  data.byteLength > 4 * 1024 * 1024 ||
                  inputBytes + data.byteLength > 8 * 1024 * 1024 ||
                  !Queue.offerUnsafe(input, data)
                ) {
                  outbox.offer(new Socket.CloseEvent(4008, "terminal input buffer full"))
                  return
                }
                inputBytes += data.byteLength
              },
              { onOpen },
            ),
            () => attachment?.detach(),
          ).pipe(
            Effect.catchReason("SocketError", "SocketCloseError", () => Effect.void),
            Effect.orDie,
            Effect.ensuring(Effect.sync(unregister).pipe(Effect.andThen(Deferred.succeed(closed, undefined)))),
          )
          return HttpServerResponse.empty()
        }),
      )
  }),
)

const mapUnavailable = <A>(effect: Effect.Effect<A, PersistentPty.UnavailableError>) =>
  effect.pipe(Effect.catchTag("PersistentPty.UnavailableError", unavailable))

const mapTerminalError = <A>(effect: Effect.Effect<A, PersistentPty.NotFoundError | PersistentPty.UnavailableError>) =>
  effect.pipe(
    Effect.catchTags({
      "PersistentPty.NotFoundError": (error) =>
        new PtyNotFoundError({ ptyID: error.ptyID, message: `PTY session not found: ${error.ptyID}` }),
      "PersistentPty.UnavailableError": unavailable,
    }),
  )

const unavailable = (error: PersistentPty.UnavailableError) =>
  new ServiceUnavailableError({ message: error.message, service: "opencode-pty" })
