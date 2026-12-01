export * as CreatorPluginSource from "./plugin-source.js"

import { CreatorPlugin } from "@opencode/schema/creator-plugin"
import { Global } from "@opencode/util/global"
import { makeGlobalNode, makeLocationNode } from "@opencode/util/effect/app-node"
import { Context, Effect, Layer, PubSub, Schema, Semaphore, Stream } from "effect"
import path from "node:path"
import { Bus } from "../bus.js"
import { KV } from "../kv.js"
import { Location } from "../location.js"
import { DesignFiles } from "../design/files.js"

class Shared extends Context.Service<
  Shared,
  {
    readonly changes: PubSub.PubSub<void>
    readonly lock: Semaphore.Semaphore
  }
>()("@redcode/CreatorPluginShared") {}
const sharedNode = makeGlobalNode({
  service: Shared,
  layer: Layer.effect(
    Shared,
    Effect.gen(function* () {
      return { changes: yield* PubSub.unbounded<void>(), lock: yield* Semaphore.make(1) }
    }),
  ),
  deps: [],
})

const make = Effect.gen(function* () {
  const kv = yield* KV.Service
  const location = yield* Location.Service
  const bus = yield* Bus.Service
  const changes = yield* PubSub.unbounded<void>()
  const shared = yield* Shared
  const global = yield* Global.Service
  const scope = JSON.stringify([location.directory, location.workspaceID ?? null])
  const prefix = `creator.plugins:${encodeURIComponent(scope)}:`
  const localRoot = path.join(location.directory, ".red", "code", "extensions", DesignFiles.hash(scope))
  const globalPrefix = "creator.plugins.server:"
  const root = (scope?: "project" | "server") =>
    scope === "server" ? path.join(global.data, "creator-server-plugins") : localRoot
  const directory = (id: CreatorPlugin.ID, scope?: "project" | "server") => path.join(root(scope), id)
  const scan = Effect.fn("CreatorPluginSource.scan")(function* (prefix: string) {
    const result: CreatorPlugin.Info[] = []
    let after: string | undefined
    do {
      const page = yield* kv.scan({ prefix, after, limit: 1000 })
      result.push(...page.entries.map((entry) => Schema.decodeUnknownSync(CreatorPlugin.Info)(entry.value)))
      after = page.next
    } while (after)
    return result
  })
  const notify = (info: CreatorPlugin.Info, runtime: boolean) =>
    (runtime ? PubSub.publish(info.scope === "server" ? shared.changes : changes, undefined) : Effect.void).pipe(
      Effect.andThen(
        bus.publish(
          CreatorPlugin.Event.Updated,
          { pluginID: info.id },
          info.scope === "server" ? { global: true } : { location },
        ),
      ),
      Effect.asVoid,
    )
  return {
    root,
    directory,
    lock: shared.lock,
    list: () => Effect.map(Effect.all([scan(prefix), scan(globalPrefix)]), (groups) => groups.flat()),
    changes: () => Stream.merge(Stream.fromPubSub(changes), Stream.fromPubSub(shared.changes)),
    set: Effect.fn("CreatorPluginSource.set")(function* (info: CreatorPlugin.Info) {
      const key = (info.scope === "server" ? globalPrefix : prefix) + info.id
      const previous = yield* kv.get(key)
      yield* kv.set(key, Schema.encodeSync(CreatorPlugin.Info)(info))
      yield* notify(
        info,
        (previous ? Schema.decodeUnknownSync(CreatorPlugin.Info)(previous).enabled : false) !== info.enabled,
      )
    }),
    remove: Effect.fn("CreatorPluginSource.remove")(function* (info: CreatorPlugin.Info) {
      yield* kv.remove((info.scope === "server" ? globalPrefix : prefix) + info.id)
      yield* notify(info, info.enabled)
    }),
  }
})
export class Service extends Context.Service<Service, Effect.Success<typeof make>>()("@redcode/CreatorPluginSource") {}
export const node = makeLocationNode({
  service: Service,
  layer: Layer.effect(Service, make),
  deps: [KV.node, Location.node, Bus.node, Global.node, sharedNode],
})
