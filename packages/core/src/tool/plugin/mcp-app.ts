import type { Context } from "@opencode/plugin/effect/plugin"
import { definition, descriptor, mime } from "@opencode/schema/mcp-app"
import { Effect } from "effect"
import { Location } from "../../location.js"
import { Mcp } from "../../mcp/index.js"
import { Permission } from "../../permission.js"
import { Session } from "../../session.js"

export const McpAppPlugin = {
  id: "redcode.mcp-app",
  effect: Effect.fn("McpAppPlugin")(function* (ctx: Context) {
    const mcp = yield* Mcp.Service
    const permission = yield* Permission.Service
    const location = yield* Location.Service
    const sessions = yield* Session.Service
    yield* ctx.rpc
      .register(definition, {
        document: (input, call) =>
          Effect.gen(function* () {
            const session = yield* sessions.get(input.sessionID)
            if (
              session.location.directory !== location.directory ||
              session.location.workspaceID !== location.workspaceID
            )
              return yield* Effect.fail(call.error("unavailable", "This session belongs to another location.", {}))
            const tool = (yield* mcp.tools()).find((item) => item.server === input.server && item.name === input.tool)
            const view = descriptor(tool?._meta)
            if (!tool || !view.model || view.uri !== input.uri)
              return yield* Effect.fail(call.error("unavailable", "This tool no longer offers the requested view.", {}))
            yield* permission
              .assert({
                action: "opencode_read_mcp_resource",
                resources: [`${input.server}:${input.uri}`],
                save: [`${input.server}:*`],
                sessionID: input.sessionID,
                agent: session.agent,
              })
              .pipe(
                Effect.catchDefect((cause) =>
                  cause instanceof Permission.DeclinedError
                    ? Effect.fail(call.error("unavailable", "Permission to open this view was declined.", {}))
                    : Effect.die(cause),
                ),
              )
            const resource = yield* mcp.readResource({ server: tool.server, uri: input.uri })
            const page = resource?.contents.find(
              (part) => part.uri === input.uri && part.mimeType === mime && part.type === "text",
            )
            if (page?.type !== "text")
              return yield* Effect.fail(
                call.error("unavailable", "The server returned no MCP App HTML for this view.", {}),
              )
            return page.text
          }).pipe(
            Effect.mapError((error) =>
              call.error("unavailable", "message" in error ? String(error.message) : "The view is unavailable.", {}),
            ),
          ),
      })
      .pipe(Effect.orDie)
  }),
}
