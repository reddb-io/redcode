import { expect } from "bun:test"
import { ToolFailure } from "@opencode/ai"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Image } from "@opencode/core/image"
import { Location } from "@opencode/core/location"
import { Session } from "@opencode/core/session"
import { Tool } from "@opencode/core/tool"
import { type CandidateCheck, createSourceEditor, createSourceProject } from "@opencode/core/tool/plugin/source-editor"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Effect } from "effect"
import { tempLocationLayer } from "./fixture/location"
import { testEffect } from "./lib/effect"
import { imagePassthrough } from "./lib/image"
import { executeTool, registerToolPlugin, toolDefinitions, toolIdentity } from "./lib/tool"
import { host } from "./plugin/host"

const it = testEffect(
  AppNodeBuilder.build(LayerNode.group([Tool.node]), [
    Location.node.replace(tempLocationLayer),
    Image.node.replace(imagePassthrough),
  ]),
)

const sessionID = Session.ID.make("ses_d18_edit")
const other = Session.ID.make("ses_d18_other")
const source = { path: "src/main.js", source: "new logic" }
const policy = { path: "src/policy.js", source: "new policy" }
const files = { [source.path]: "old logic", [policy.path]: "old policy", "src/index.js": "read-only" }
const call = (changes: (typeof source)[], session = sessionID) => ({
  ...toolIdentity,
  sessionID: session,
  call: { type: "tool-call" as const, id: "edit_18", name: "save_sources", input: { files: changes } },
})

function fixture(
  options: { deny?: boolean; single?: boolean; stale?: boolean; fail?: boolean; integration?: CandidateCheck } = {},
) {
  const permission = host().permission
  const approvals: Parameters<typeof permission.assert>[0][] = []
  const checks: string[][] = []
  const build = (): ReturnType<typeof createSourceProject> =>
    createSourceProject({
      files,
      editable: [policy.path, source.path],
      integration: options.integration,
      validate: (candidate, paths) =>
        Effect.gen(function* () {
          checks.push([...paths])
          if (options.fail) return yield* Effect.fail(new ToolFailure({ message: "Service failed" }))
          if (candidate[policy.path] === "invalid") return "Invalid setting"
          if (options.stale && checks.length === 1) {
            const nested = yield* project.open()
            yield* nested.commit({ ...nested.files, [source.path]: "another edit" }, [source.path])
          }
          return undefined
        }),
    })
  const project = build()
  const second = build()
  const plugin = createSourceEditor({
    single: options.single,
    open: (context) => (context.sessionID === sessionID ? project.open() : second.open()),
  })
  const registration = registerToolPlugin(plugin, {
    permission: {
      ...permission,
      assert: (input) => {
        approvals.push(input)
        return options.deny ? Effect.fail(new ToolFailure({ message: "declined" })) : Effect.void
      },
    },
  })
  return { project, second, checks, approvals, registration }
}

it.effect("one authorized SDK call stages both modules in the selected session only", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture()
    expect((yield* toolDefinitions(registry)).some((d) => d.name === "save_sources")).toBe(false)
    yield* t.registration
    const old = t.project.read()
    const result = yield* executeTool(registry, call([source, policy]))
    expect(result.output).toBe(JSON.stringify({ saved: [source.path, policy.path] }))
    expect(t.approvals).toHaveLength(1)
    expect(t.approvals[0]).toMatchObject({
      action: "edit",
      resources: [source.path, policy.path],
      sessionID,
      source: { type: "tool", messageID: toolIdentity.messageID, id: "edit_18" },
    })
    expect(t.checks).toEqual([[source.path, policy.path]])
    expect(t.project.read()).toEqual({ ...files, [source.path]: source.source, [policy.path]: policy.source })
    expect(old).toEqual(files)
    expect(t.second.read()).toEqual(files)
    yield* executeTool(registry, call([policy], other))
    expect(t.second.read()).toEqual({ ...files, [policy.path]: policy.source })
    expect(t.project.read()[source.path]).toBe(source.source)
  }),
)

it.effect("invalid configuration rejects both edits, then accepts a corrected batch", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture()
    yield* t.registration
    const fail = yield* executeTool(registry, call([source, { ...policy, source: "invalid" }]))
    expect(fail.output).toBe(JSON.stringify({ saved: false, stage: "configuration", error: "Invalid setting" }))
    expect(t.project.read()).toEqual(files)
    yield* executeTool(registry, call([policy, source]))
    expect(t.project.read()[source.path]).toBe(source.source)
    expect(t.checks).toHaveLength(2)
  }),
)

it.effect("invalid targets, empty edits, duplicates and oversize batches never publish a partial update", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture()
    yield* t.registration
    for (const changes of [
      [],
      [source, source],
      [source, { ...policy, path: "src/index.js" }],
      [source, { ...policy, path: "src/../outside" }],
      [source, { ...policy, path: "C:\\other" }],
      [source, { ...policy, path: "__proto__" }],
      [source, { ...policy, source: "  " }],
      [source, { ...policy, source: "z".repeat(6001) }],
      Array.from({ length: 17 }, () => source),
    ]) {
      const r = yield* executeTool(registry, call(changes))
      expect(r.output).toContain("error")
    }
    expect(t.project.read()).toEqual(files)
    expect(t.checks).toHaveLength(0)
    expect(t.approvals).toHaveLength(0)
  }),
)

it.effect("a permission denial stops validation and publication", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({ deny: true })
    yield* t.registration
    const result = yield* executeTool(registry, call([source, policy]))
    expect(result.status).toBe("error")
    expect(t.project.read()).toEqual(files)
    expect(t.approvals).toHaveLength(1)
    expect(t.checks).toHaveLength(0)
  }),
)

it.effect("validation failures leave the old snapshot intact", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({ fail: true })
    yield* t.registration
    expect((yield* executeTool(registry, call([policy, source]))).status).toBe("error")
    expect(t.project.read()).toEqual(files)
  }),
)

it.effect("a competing publication during validation makes the old candidate stale", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({ stale: true })
    yield* t.registration
    const result = yield* executeTool(registry, call([source, policy]))
    expect(result.output).toContain("Stale snapshot")
    expect(t.project.read()).toEqual({ ...files, [source.path]: "another edit" })
  }),
)

it.effect("integration sees the frozen combined revision only after a valid configuration", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const seen: string[] = []
    const t = fixture({
      integration: (candidate, paths) =>
        Effect.sync(() => {
          expect(Object.isFrozen(candidate)).toBe(true)
          expect(Object.isFrozen(paths)).toBe(true)
          expect(candidate[policy.path]).toBe(policy.source)
          expect(candidate["src/index.js"]).toBe("read-only")
          seen.push(candidate[source.path])
          return candidate[source.path] === source.source ? undefined : "Preserve candidate order"
        }),
    })
    yield* t.registration
    const old = t.project.read()
    yield* executeTool(registry, call([source, { ...policy, source: "invalid" }]))
    expect(seen).toEqual([])
    const fail = yield* executeTool(registry, call([{ ...source, source: "board order" }, policy]))
    expect(fail.output).toBe(JSON.stringify({ saved: false, stage: "integration", error: "Preserve candidate order" }))
    expect(t.project.read()).toBe(old)
    yield* executeTool(registry, call([policy, source]))
    expect(seen).toEqual(["board order", source.source])
    expect(t.project.read()).toEqual({ ...files, [source.path]: source.source, [policy.path]: policy.source })
  }),
)

it.effect("a rejected single edit preserves an accepted configuration and bounds the diagnostic", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({
      single: true,
      integration: (candidate) =>
        Effect.succeed(
          candidate[source.path] === "bad" && candidate[policy.path] === policy.source ? "x".repeat(450) : undefined,
        ),
    })
    yield* t.registration
    const edit = (input: typeof policy) =>
      executeTool(registry, {
        ...toolIdentity,
        sessionID,
        call: { type: "tool-call", id: "one", name: "save_source", input },
      })
    yield* edit(policy)
    const before = t.project.read()
    const result = yield* edit({ ...source, source: "bad" })
    expect(result.output).toBe(JSON.stringify({ saved: false, stage: "integration", error: "x".repeat(400) }))
    expect(t.project.read()).toBe(before)
    expect(before).toEqual({ ...files, [policy.path]: policy.source })
    yield* edit(source)
    expect(t.project.read()[source.path]).toBe(source.source)
  }),
)

it.effect("a failed integration service cannot commit", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({ integration: () => Effect.fail(new ToolFailure({ message: "Checks unavailable" })) })
    yield* t.registration
    expect((yield* executeTool(registry, call([source, policy]))).status).toBe("error")
    expect(t.project.read()).toEqual(files)
  }),
)

it.effect("one-file mode preserves its original argument shape", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const t = fixture({ single: true })
    yield* t.registration
    const defs = yield* toolDefinitions(registry)
    expect(defs.some((d) => d.name === "save_sources")).toBe(false)
    const result = yield* executeTool(registry, {
      ...toolIdentity,
      sessionID,
      call: { type: "tool-call", id: "one", name: "save_source", input: policy },
    })
    expect(result.status).toBe("completed")
    expect(t.project.read()).toEqual({ ...files, [policy.path]: policy.source })
  }),
)
