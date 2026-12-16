import { Effect } from "effect"
import { HttpApiBuilder } from "effect/unstable/httpapi"
import { InvalidRequestError } from "@opencode/protocol/errors"
import { ServerAccess } from "@opencode/protocol/server-access"
import { ConsoleForbiddenError } from "@opencode/protocol/console"
import { Api } from "../api"
import { Harnesses } from "../harness"

export const HarnessHandler = HttpApiBuilder.group(Api, "server.harness", (handlers) =>
  Effect.gen(function* () {
    const harness = yield* Harnesses.Service
    const call = <A>(run: (signal: AbortSignal) => A | Promise<A>) =>
      Effect.gen(function* () {
        const principal = yield* ServerAccess.Current
        if (principal && principal.access.ownerRole !== "admin")
          return yield* Effect.fail(
            new ConsoleForbiddenError({ message: "Infrastructure administration is required for host harnesses" }),
          )
        return yield* Effect.tryPromise({
          try: async (signal) => run(signal),
          catch: (error) =>
            new InvalidRequestError({ message: error instanceof Error ? error.message : "Harness operation failed" }),
        })
      })
    return handlers
      .handle("harness.toolActivity", (ctx) =>
        call((signal) => harness.toolActivity(ctx.query.runID, ctx.query.cursor, signal)))
      .handle("harness.delegationResponse", (ctx) =>
        call(() => harness.sessionDelegationResponse(ctx.params.sessionID, ctx.params.requestID, ctx.query.cursor)))
      .handle("harness.delegationActivity", (ctx) =>
        call((signal) => harness.delegationActivity(ctx.params.sessionID, ctx.query.cursor, signal)))
      .handle("harness.list", () => call(() => harness.listWithManaged()))
      .handle("harness.reconcile", (ctx) => call(() => harness.reconcile(ctx.params.runID)))
      .handle("harness.install", (ctx) => call(() => harness.install(ctx.params.driver)))
      .handle("harness.cancelLogin", (ctx) => call(() => harness.cancelLogin(ctx.params.providerInstanceID)))
      .handle("harness.configure", (ctx) => call(() => harness.configure(ctx.payload)))
      .handle("harness.probe", (ctx) => call(() => harness.probeInstance(ctx.params.providerInstanceID)))
      .handle("harness.login", (ctx) => call(() => harness.login(ctx.params.providerInstanceID)))
      .handle("harness.loginStatus", (ctx) => call(() => harness.loginStatus(ctx.params.providerInstanceID)))
      .handle("harness.open", (ctx) => call(() => harness.open(ctx.payload)))
      .handle("harness.computerUseTicket", (ctx) =>
        call(() => harness.computerUseTicket(ctx.params.runID, ctx.payload.hostID)),
      )
      .handle("harness.computerUseMessage", (ctx) =>
        call(() => harness.computerUseMessage(ctx.params.runID, ctx.payload)),
      )
      .handle("harness.revokeComputerUse", (ctx) => call(() => harness.revokeComputerUse(ctx.params.runID)))
      .handle("harness.read", (ctx) => call(() => harness.read(ctx.params.runID)))
      .handle("harness.prompt", (ctx) => call(() => harness.prompt(ctx.params.runID, ctx.payload)))
      .handle("harness.interrupt", (ctx) => call(() => harness.interrupt(ctx.params.runID)))
      .handle("harness.answer", (ctx) => call(() => harness.answer(ctx.params.runID, ctx.payload)))
      .handle("harness.resume", (ctx) => call(() => harness.resume(ctx.params.runID)))
      .handle("harness.fork", (ctx) => call(() => harness.fork(ctx.params.runID)))
      .handle("harness.close", (ctx) => call(() => harness.close(ctx.params.runID)))
  }),
)
