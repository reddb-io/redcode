import path from "path"
import fs from "fs/promises"
import { writeFileSync } from "node:fs"
import { describe, expect } from "bun:test"
import { Document, Event, Info } from "@opencode/schema/config"
import { Agent } from "@opencode/core/agent"
import { Command } from "@opencode/core/command"
import { Config } from "@opencode/core/config"
import { ConfigAgentPlugin } from "@opencode/core/config/plugin/agent"
import { ConfigCommandPlugin } from "@opencode/core/config/plugin/command"
import { ConfigProviderPlugin } from "@opencode/core/config/plugin/provider"
import { ConfigReferencePlugin } from "@opencode/core/config/plugin/reference"
import { ConfigCompatibilityPlugin } from "@opencode/core/config/plugin/compatibility"
import { ConfigSkillPlugin } from "@opencode/core/config/plugin/skill"
import { Bus } from "@opencode/core/bus"
import { Integration } from "@opencode/core/integration"
import { Plugin } from "@opencode/core/plugin"
import { PluginHost } from "@opencode/core/plugin/host"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Provider } from "@opencode/core/provider"
import { Model } from "@opencode/core/model"
import { Reference } from "@opencode/core/reference"
import { Skill } from "@opencode/core/skill"
import { ShellSelect } from "@opencode/core/shell/select"
import { Job } from "@opencode/core/job"
import { Global } from "@opencode/util/global"
import { Location } from "@opencode/core/location"
import { Credential } from "@opencode/core/credential"
import { WellKnown } from "@opencode/core/wellknown"
import { Watcher } from "@opencode/core/filesystem/watcher"
import { AppProcess } from "@opencode/util/process"
import { Deferred, Effect, Layer, Schema } from "effect"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { AbsolutePath } from "@opencode/core/schema"
import { testEffect } from "../lib/effect"
import { PluginTestLayer } from "../plugin/fixture"
import { emptyCredentialNode, emptyWellknownNode } from "../fixture/config-nodes"
import { location } from "../fixture/location"
import { tmpdir } from "../fixture/tmpdir"

const it = testEffect(
  Layer.merge(PluginTestLayer, AppNodeBuilder.build(LayerNode.group([AppProcess.node, ShellSelect.node, Job.node]))),
)
const decode = Schema.decodeUnknownSync(Info)
const document = path.join(import.meta.dir, "opencode.json")

describe("config plugin reloads", () => {
  it.live("loads Redcode configuration beneath native V2 and project configuration", () =>
    Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
      Effect.flatMap((tmp) =>
        Effect.gen(function* () {
          const project = path.join(tmp.path, "project")
          const files = [
            [path.join(project, "home", ".red", "code", "config.jsonc"), "redcode-home"],
            [path.join(project, "global", "opencode.jsonc"), "v2-global"],
            [path.join(project, ".opencode", "opencode.jsonc"), "opencode-project"],
            [path.join(project, ".redcode", "config.jsonc"), "redcode-project"],
            [path.join(project, ".red", "code", "config.jsonc"), "redcode-current"],
          ] as const
          yield* Effect.promise(async () => {
            await Promise.all(files.map(([file]) => fs.mkdir(path.dirname(file), { recursive: true })))
            await Promise.all(files.map(([file, shell]) => Bun.write(file, JSON.stringify({ shell }))))
          })
          return yield* Effect.gen(function* () {
            const config = yield* Config.Service
            const entries = yield* config.entries()
            expect(entries.filter((entry) => entry.type === "document").map((entry) => entry.path)).toEqual(
              files.map(([file]) => AbsolutePath.make(file)),
            )
            expect(Config.latest(entries, "shell")).toBe("redcode-current")
          }).pipe(Effect.provide(liveConfig(project, undefined, { global: true })))
        }),
      ),
    ),
  )

  it.live("loads every config name when the global config dir is the Redcode home", () =>
    Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
      Effect.flatMap((tmp) =>
        Effect.gen(function* () {
          const project = path.join(tmp.path, "project")
          // The shipped layout: the global config dir and ~/.red/code are the same directory.
          const home = path.join(project, "home", ".red", "code")
          const files = [
            [path.join(home, "opencode.json"), "opencode-json"],
            [path.join(home, "opencode.jsonc"), "opencode-jsonc"],
            [path.join(home, "redcode.json"), "redcode-json"],
            [path.join(home, "redcode.jsonc"), "redcode-jsonc"],
            [path.join(home, "config.json"), "config-json"],
            [path.join(home, "config.jsonc"), "config-jsonc"],
          ] as const
          yield* Effect.promise(async () => {
            await fs.mkdir(home, { recursive: true })
            await Promise.all(files.map(([file, shell]) => Bun.write(file, JSON.stringify({ shell }))))
          })
          return yield* Effect.gen(function* () {
            const config = yield* Config.Service
            const entries = yield* config.entries()
            expect(entries.filter((entry) => entry.type === "document").map((entry) => entry.path)).toEqual(
              files.map(([file]) => AbsolutePath.make(file)),
            )
            expect(Config.latest(entries, "shell")).toBe("config-jsonc")
          }).pipe(Effect.provide(liveConfig(project, undefined, { global: true }, home)))
        }),
      ),
    ),
  )

  for (const input of [
    { root: ".agents", global: false },
    { root: "../.claude", global: false },
    { root: "home/.agents", global: true },
    { root: "home/.claude", global: true },
  ]) {
    it.live(`loads skills when ${input.root} appears after startup`, () =>
      Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
        Effect.flatMap((tmp) =>
          Effect.gen(function* () {
            const project = path.join(tmp.path, "project")
            const root = path.resolve(project, input.root)
            const file = path.join(project, "opencode.json")
            yield* Effect.promise(async () => {
              await fs.mkdir(path.join(project, "home"), { recursive: true })
              await fs.mkdir(path.join(project, "global"))
              await Bun.write(file, JSON.stringify({ shell: "initial" }))
            })
            return yield* Effect.gen(function* () {
              const config = yield* Config.Service
              const plugins = yield* Plugin.Service
              const skills = yield* Skill.Service
              const host = yield* PluginHost.make(plugins)
              yield* ConfigCompatibilityPlugin.Plugin.effect(host)
              expect(yield* skills.list()).toEqual([])

              // Finish startup by observing an ordinary config reload before creating the root.
              yield* Effect.promise(() => Bun.write(file, JSON.stringify({ shell: "ready" })))
              yield* waitUntil(
                config.entries().pipe(Effect.map((entries) => Config.latest(entries, "shell") === "ready")),
              )
              const skill = path.join(root, "skills", "probe", "SKILL.md")
              yield* Effect.promise(() =>
                Bun.write(skill, "---\nname: probe\ndescription: Hot reload\n---\nTest skill"),
              )
              yield* waitUntil(skills.list().pipe(Effect.map((items) => items.some((item) => item.id === "probe"))))
              expect((yield* skills.list())[0]?.path).toBe(AbsolutePath.make(skill))
              yield* Effect.promise(() => fs.rm(root, { recursive: true }))
              yield* waitUntil(skills.list().pipe(Effect.map((items) => items.length === 0)))
              yield* Effect.promise(() => Bun.write(skill, "---\nname: probe\ndescription: Recreated\n---\nTest skill"))
              yield* waitUntil(skills.list().pipe(Effect.map((items) => items[0]?.description === "Recreated")))
            }).pipe(Effect.provide(liveConfig(project, undefined, { global: input.global })))
          }),
        ),
      ),
    )
  }

  it.live("retains readiness signalled synchronously during initial config startup", () =>
    Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
      Effect.flatMap((tmp) => {
        const native = Watcher.Native.of({
          subscribe: (input) =>
            Effect.sync(() => {
              if (input.type === "entries" && input.target === tmp.path) {
                // No event is emitted: only synchronous readiness can trigger the reload.
                writeFileSync(path.join(tmp.path, "opencode.json"), JSON.stringify({ references: { docs: "./docs" } }))
              }
              return { unsubscribe: () => Promise.resolve() }
            }),
        })
        return Effect.gen(function* () {
          const plugins = yield* Plugin.Service
          const references = yield* Reference.Service
          const host = yield* PluginHost.make(plugins)
          yield* ConfigReferencePlugin.Plugin.effect(host)
          yield* waitUntil(references.list().pipe(Effect.map((items) => items.some((item) => item.name === "docs"))))
          expect((yield* references.list())[0]?.path).toBe(AbsolutePath.make(path.join(tmp.path, "docs")))
        }).pipe(Effect.provide(liveConfig(tmp.path, native)))
      }),
    ),
  )

  it.live("loads the first config written while a new directory watch is starting", () =>
    Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
      Effect.flatMap((tmp) =>
        Effect.gen(function* () {
          const root = path.join(tmp.path, ".opencode")
          const parent = yield* Deferred.make<(update: Watcher.Update) => void>()
          const starting = yield* Deferred.make<void>()
          const release = yield* Deferred.make<void>()
          const native = Watcher.Native.of({
            subscribe: (input) =>
              Effect.gen(function* () {
                if (input.type === "entries" && input.target === tmp.path) {
                  yield* Deferred.succeed(parent, input.publish)
                }
                if (input.type === "directory" && input.target === root) {
                  yield* Deferred.succeed(starting, undefined)
                  yield* Deferred.await(release)
                }
                return { unsubscribe: () => Promise.resolve() }
              }),
          })
          return yield* Effect.gen(function* () {
            const plugins = yield* Plugin.Service
            const references = yield* Reference.Service
            const host = yield* PluginHost.make(plugins)
            yield* ConfigReferencePlugin.Plugin.effect(host)
            const publish = yield* Deferred.await(parent)
            yield* Effect.promise(() => fs.mkdir(root))
            publish({ path: root, type: "create" })
            yield* Deferred.await(starting).pipe(Effect.timeout("2 seconds"))
            // No file event: the recursive native watch has not been acquired yet.
            yield* Effect.promise(() =>
              fs.writeFile(path.join(root, "opencode.json"), JSON.stringify({ references: { docs: "./docs" } })),
            )
            yield* Deferred.succeed(release, undefined)
            yield* waitUntil(references.list().pipe(Effect.map((items) => items.some((item) => item.name === "docs"))))
            expect((yield* references.list())[0]?.path).toBe(AbsolutePath.make(path.join(root, "docs")))
          }).pipe(Effect.provide(liveConfig(tmp.path, native)))
        }),
      ),
    ),
  )

  it.live("watches an existing ancestor of a missing config directory and loads it when created", () =>
    Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
      Effect.flatMap((tmp) => {
        const missing = path.join(tmp.path, "missing")
        const file = path.join(missing, "nested", "custom.json")
        const subscriptions: { target: string; type: string; publish: (update: Watcher.Update) => void }[] = []
        const invalid: string[] = []
        const native = Watcher.Native.of({
          subscribe: (input) =>
            Effect.promise(async () => {
              const watched = input.type === "file" ? path.dirname(input.target) : input.target
              if (!(await fs.stat(watched).then((stat) => stat.isDirectory(), () => false))) invalid.push(watched)
              subscriptions.push(input)
              return { unsubscribe: () => Promise.resolve() }
            }),
        })
        return Effect.gen(function* () {
          const plugins = yield* Plugin.Service
          const references = yield* Reference.Service
          const host = yield* PluginHost.make(plugins)
          yield* ConfigReferencePlugin.Plugin.effect(host)
          yield* waitUntil(Effect.sync(() => subscriptions.some((item) => item.target === missing)))
          expect(invalid).toEqual([])
          yield* Effect.promise(async () => {
            await fs.mkdir(path.dirname(file), { recursive: true })
            await fs.writeFile(file, JSON.stringify({ references: { docs: "./docs" } }))
          })
          subscriptions.find((item) => item.target === missing)?.publish({ path: missing, type: "create" })
          yield* waitUntil(references.list().pipe(Effect.map((items) => items.some((item) => item.name === "docs"))))
        }).pipe(Effect.provide(liveConfig(tmp.path, native, { global: false, file })))
      }),
    ),
  )

  for (const input of [
    { file: "opencode.json", empty: false },
    { file: "../opencode.jsonc", empty: false },
    { file: ".opencode/opencode.json", empty: false },
    { file: "../.opencode/opencode.jsonc", empty: true },
  ]) {
    it.live(`loads references when ${input.file} is first created and keeps watching it`, () =>
      Effect.acquireDisposable(Effect.promise(() => tmpdir())).pipe(
        Effect.flatMap((tmp) =>
          Effect.gen(function* () {
            const project = path.join(tmp.path, "project")
            const target = path.resolve(project, input.file)
            yield* Effect.promise(() => fs.mkdir(project))
            return yield* Effect.gen(function* () {
              const plugins = yield* Plugin.Service
              const references = yield* Reference.Service
              const host = yield* PluginHost.make(plugins)
              yield* ConfigReferencePlugin.Plugin.effect(host)
              expect(yield* references.list()).toEqual([])

              if (input.empty) {
                yield* Effect.promise(() => fs.mkdir(path.dirname(target)))
                const config = yield* Config.Service
                yield* waitUntil(
                  config
                    .entries()
                    .pipe(
                      Effect.map((entries) =>
                        entries.some((entry) => entry.type === "directory" && entry.path === path.dirname(target)),
                      ),
                    ),
                )
              }
              yield* Effect.promise(async () => {
                await fs.mkdir(path.dirname(target), { recursive: true })
                await fs.writeFile(target, JSON.stringify({ references: { docs: "./docs" } }))
              })
              yield* waitUntil(
                references.list().pipe(Effect.map((items) => items.some((item) => item.name === "docs"))),
              )
              expect((yield* references.list())[0]?.path).toBe(
                AbsolutePath.make(path.join(path.dirname(target), "docs")),
              )
              yield* Effect.promise(() => fs.writeFile(target, JSON.stringify({ references: { next: "./next" } })))
              yield* waitUntil(
                references.list().pipe(Effect.map((items) => items.length === 1 && items[0]?.name === "next")),
              )

              yield* Effect.promise(() =>
                fs.rm(input.file.includes(".opencode/") ? path.dirname(target) : target, { recursive: true }),
              )
              yield* waitUntil(references.list().pipe(Effect.map((items) => items.length === 0)))
              yield* Effect.promise(async () => {
                await fs.mkdir(path.dirname(target), { recursive: true })
                await fs.writeFile(target, JSON.stringify({ references: { docs: "./docs" } }))
              })
              yield* waitUntil(
                references.list().pipe(Effect.map((items) => items.length === 1 && items[0]?.name === "docs")),
              )
              yield* Effect.promise(() => fs.writeFile(target, JSON.stringify({ references: { next: "./next" } })))
              yield* waitUntil(
                references.list().pipe(Effect.map((items) => items.length === 1 && items[0]?.name === "next")),
              )
            }).pipe(Effect.provide(liveConfig(project)))
          }),
        ),
      ),
    )
  }

  it.effect("preserves reference precedence and insertion order across documents", () =>
    Effect.gen(function* () {
      const plugins = yield* Plugin.Service
      const references = yield* Reference.Service
      const host = yield* PluginHost.make(plugins)
      yield* references.transform((editor) =>
        editor.add(
          "external",
          Reference.LocalSource.make({ type: "local", path: AbsolutePath.make("/references/external") }),
        ),
      )
      yield* ConfigReferencePlugin.Plugin.effect(host)

      const result = yield* references.list()
      expect(result.map((reference) => reference.name)).toEqual(["external", "shared", "first", "second"])
      expect(result.find((reference) => reference.name === "shared")?.path).toBe(
        AbsolutePath.make(path.resolve("/config/second/shared")),
      )
    }).pipe(
      Effect.provide(
        Config.testLayer([
          referenceConfig("/config/first/opencode.json", {
            shared: "./shared",
            first: "./first",
          }),
          referenceConfig("/config/second/opencode.json", {
            shared: "./shared",
            second: "./second",
          }),
        ]),
      ),
      Effect.provideService(Global.Service, Global.Service.of(Global.make())),
    ),
  )

  it.live("reloads config-backed domains without reloading external plugins", () =>
    Effect.gen(function* () {
      const agents = yield* Agent.Service
      const providers = yield* Provider.Service
      const commands = yield* Command.Service
      const integrations = yield* Integration.Service
      const bus = yield* Bus.Service
      const plugins = yield* Plugin.Service
      const references = yield* Reference.Service
      const skills = yield* Skill.Service
      const host = yield* PluginHost.make(plugins)
      const test = yield* Config.Test

      yield* ConfigAgentPlugin.Plugin.effect(host)
      yield* ConfigCommandPlugin.Plugin.effect(host)
      yield* ConfigSkillPlugin.Plugin.effect(host)
      yield* ConfigReferencePlugin.Plugin.effect(host)
      yield* ConfigProviderPlugin.Plugin.effect(host)

      expect((yield* agents.get(Agent.ID.make("first")))?.description).toBe("First agent")
      expect((yield* commands.get("first"))?.description).toBe("First command")
      expect(yield* integrations.get(Integration.ID.make("first"))).toBeDefined()
      expect((yield* skills.list()).some((skill) => skill.id === "first")).toBe(true)
      expect((yield* references.list()).map((reference) => reference.name)).toEqual(["first"])
      expect(yield* providers.get(Provider.ID.make("first"))).toBeDefined()

      yield* test.setEntries([config("second")])
      yield* Effect.yieldNow
      yield* bus.publish(Event.Updated, {})
      yield* waitUntil(
        Effect.gen(function* () {
          return (
            (yield* agents.get(Agent.ID.make("first"))) === undefined &&
            (yield* agents.get(Agent.ID.make("second")))?.description === "Second agent" &&
            (yield* commands.get("first")) === undefined &&
            (yield* commands.get("second"))?.description === "Second command" &&
            (yield* integrations.get(Integration.ID.make("first"))) === undefined &&
            (yield* integrations.get(Integration.ID.make("second"))) !== undefined &&
            (yield* references.list()).some((reference) => reference.name === "second") &&
            (yield* skills.list()).some((skill) => skill.id === "second") &&
            (yield* providers.get(Provider.ID.make("first"))) === undefined &&
            (yield* providers.get(Provider.ID.make("second"))) !== undefined
          )
        }),
      )

      expect((yield* skills.list()).some((skill) => skill.id === "first")).toBe(false)
      expect((yield* skills.list()).some((skill) => skill.id === "second")).toBe(true)
    }).pipe(
      Effect.provide(Config.testLayer([config("first")])),
      Effect.provideService(Global.Service, Global.Service.of(Global.make())),
    ),
  )

  it.live("reloads model-only configuration changes without a provider change", () =>
    Effect.gen(function* () {
      const plugins = yield* Plugin.Service
      const models = yield* Model.Service
      const bus = yield* Bus.Service
      const config = yield* Config.Test
      const host = yield* PluginHost.make(plugins)
      yield* ConfigProviderPlugin.Plugin.effect(host)
      const provider = Provider.ID.make("first")
      const model = Model.ID.make("chat")
      expect((yield* models.get(provider, model))?.name).toBe("First model")
      yield* config.setEntries([configDocument("Renamed model")])
      yield* bus.publish(Event.Updated, {})
      yield* waitUntil(models.get(provider, model).pipe(Effect.map((item) => item?.name === "Renamed model")))
    }).pipe(
      Effect.provide(Config.testLayer([configDocument("First model")])),
      Effect.provideService(Global.Service, Global.Service.of(Global.make())),
    ),
  )
})

function configDocument(modelName: string) {
  return new Document({
    type: "document",
    path: AbsolutePath.make(document),
    info: decode({ providers: { first: { models: { chat: { name: modelName } } } } }),
  })
}

function liveConfig(
  directory: string,
  native?: Watcher.NativeInterface,
  options: Config.Options = { global: false },
  globalDirectory = path.join(directory, "global"),
) {
  return AppNodeBuilder.build(LayerNode.group([Config.node, Bus.node, Reference.node, Global.node, Location.node]), [
    Config.node.replace(Config.configured(options)),
    Location.node.replace(
      Layer.succeed(Location.Service, Location.Service.of(location({ directory: AbsolutePath.make(directory) }))),
    ),
    Global.node.replace(Global.layerWith({ config: globalDirectory, home: path.join(directory, "home") })),
    Credential.node.replace(emptyCredentialNode),
    WellKnown.node.replace(emptyWellknownNode),
    ...(native
      ? [Watcher.node.replace(Watcher.layer().pipe(Layer.provide(Layer.succeed(Watcher.Native, native))))]
      : []),
  ])
}

function config(name: string) {
  return new Document({
    type: "document",
    path: AbsolutePath.make(document),
    info: decode({
      agents: { [name]: { description: `${title(name)} agent`, mode: "subagent" } },
      commands: { [name]: { template: `${title(name)} command`, description: `${title(name)} command` } },
      skills: [path.join(import.meta.dir, "fixture", "skills", `${name}-source`)],
      references: { [name]: `/references/${name}` },
      providers: { [name]: { models: { chat: { name: `${title(name)} model` } } } },
    }),
  })
}

function referenceConfig(file: string, references: Record<string, string>) {
  return new Document({
    type: "document",
    path: AbsolutePath.make(file),
    info: decode({ references }),
  })
}

function title(value: string) {
  return value.charAt(0).toUpperCase() + value.slice(1)
}

const waitUntil = Effect.fnUntraced(function* (condition: Effect.Effect<boolean>) {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (yield* condition) return
    yield* Effect.sleep("10 millis")
  }
  return yield* Effect.die("Timed out waiting for config plugin reloads")
})
