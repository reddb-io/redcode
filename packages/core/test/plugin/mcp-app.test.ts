import { expect } from "bun:test"
import { DateTime, Effect, Layer } from "effect"
import { definition, mime } from "@opencode/schema/mcp-app"
import { Money } from "@opencode/schema/money"
import { AbsolutePath } from "@opencode/schema/schema"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Mcp } from "@opencode/core/mcp/index"
import { Permission } from "@opencode/core/permission"
import { Location } from "@opencode/core/location"
import { Rpc } from "@opencode/core/rpc"
import { Session } from "@opencode/core/session"
import { McpAppPlugin } from "@opencode/core/tool/plugin/mcp-app"
import { tempLocationLayer } from "../fixture/location"
import { testEffect } from "../lib/effect"
import { host } from "./host"

const it = testEffect(
  AppNodeBuilder.build(LayerNode.group([Rpc.node, Location.node]), [Location.node.replace(tempLocationLayer)]),
)

it.effect("opening an MCP App checks session location, current tool binding and permission before reading", () =>
  Effect.gen(function* () {
    const rpc = yield* Rpc.Service
    const location = yield* Location.Service
    const id = Session.ID.make("ses_inspector")
    const uri = "ui://example/inspector"
    const session = Session.Info.make({
      id,
      projectID: location.project.id,
      location,
      cost: Money.USD.zero,
      tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
      time: { created: DateTime.makeUnsafe(0), updated: DateTime.makeUnsafe(0) },
    })
    const server = Mcp.ServerName.make("example")
    const reads: string[] = []
    let allowed = false
    yield* McpAppPlugin.effect(host({ rpc: Object.assign(rpc.client, { register: rpc.register }) })).pipe(
      Effect.provide(
        Layer.mergeAll(
          Layer.mock(Session.Service, {
            revert: {
              stage: () => Effect.die("Unexpected revert.stage"),
              clear: () => Effect.die("Unexpected revert.clear"),
              commit: () => Effect.die("Unexpected revert.commit"),
            },
            get: (key) =>
              Effect.succeed(
                key === id
                  ? session
                  : {
                      ...session,
                      id: key,
                      location: { directory: AbsolutePath.make(location.directory + "/other") },
                    },
              ),
          }),
          Layer.mock(Mcp.Service, {
            tools: () =>
              Effect.succeed([
                { name: "inspect", server, inputSchema: { type: "object" }, _meta: { ui: { resourceUri: uri } } },
              ]),
            readResource: (input) =>
              Effect.sync(() => {
                reads.push(input.uri)
                return {
                  server,
                  uri,
                  contents: [{ type: "text" as const, uri, mimeType: mime, text: "<main>Inspector</main>" }],
                }
              }),
          }),
          Layer.mock(Permission.Service, {
            assert: (input) => {
              expect(input).toMatchObject({
                sessionID: id,
                action: "opencode_read_mcp_resource",
                resources: [`example:${uri}`],
              })
              return allowed ? Effect.void : Effect.die(new Permission.DeclinedError({}))
            },
          }),
        ),
      ),
    )
    const read = (resource: string, sessionID = id) =>
      rpc.call(definition.id, "document", { server, tool: "inspect", uri: resource, sessionID })
    expect(yield* Effect.isFailure(read(uri, Session.ID.make("ses_other")))).toBe(true)
    expect(yield* Effect.isFailure(read("ui://another/resource"))).toBe(true)
    expect(yield* Effect.isFailure(read(uri))).toBe(true)
    expect(reads).toBeEmpty()
    allowed = true
    expect(yield* read(uri)).toBe("<main>Inspector</main>")
    expect(reads).toEqual([uri])
  }),
)
