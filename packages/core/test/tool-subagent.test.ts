import { idlePluginSupervisor } from "./fixture/plugin-supervisor"
import { describe, expect, test } from "bun:test"
import { Deferred, Effect, Fiber, Layer, Schema, Stream } from "effect"
import { AIError, InvalidRequestError, LanguageModel } from "@opencode/ai"
import { OpenAIChat } from "@opencode/ai/protocols"
import { TestLLM } from "@opencode/ai/testing"
import path from "path"
import { Money } from "@opencode/schema/money"
import { SubagentReview } from "@opencode/schema/subagent-review"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { LayerNodePlatform } from "@opencode/core/effect/app-node-platform"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Global } from "@opencode/util/global"
import { makeGlobalNode, makeLocationNode } from "@opencode/util/effect/app-node"
import { Database } from "@opencode/core/database/database"
import { Bus } from "@opencode/core/bus"
import { Config } from "@opencode/core/config"
import { Location } from "@opencode/core/location"
import { Model } from "@opencode/core/model"
import { Provider } from "@opencode/core/provider"
import { AbsolutePath } from "@opencode/core/schema"
import { HookRuntime } from "@opencode/core/hook"
import { Intelligence } from "@opencode/core/intelligence"
import { Agent } from "@opencode/core/agent"
import { Job } from "@opencode/core/job"
import { KV } from "@opencode/core/kv"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { Session } from "@opencode/core/session"
import { SubagentCompletion } from "@opencode/core/session/subagent-completion"
import { SubagentJob } from "@opencode/core/session/subagent-job"
import { SessionEvent } from "@opencode/core/session/event"
import { SessionExecution } from "@opencode/core/session/execution"
import { SessionRestart } from "@opencode/core/session/execution/restart"
import { SessionInbox } from "@opencode/core/session/inbox"
import { SessionMessage } from "@opencode/core/session/message"
import { SessionRunnerModel } from "@opencode/core/session/runner/model"
import { SessionGoalCompletion } from "@opencode/core/session/goal-completion"
import { SessionGoal } from "@opencode/core/session/goal"
import { SessionTaskContext } from "@opencode/core/session/task-context"
import { SessionTaskFacts } from "@opencode/core/session/task-facts"
import { SessionTaskReconciliation } from "@opencode/core/session/task-reconciliation"
import { TaskReconcileTool } from "@opencode/core/tool/plugin/task-reconcile"
import { SessionTodo } from "@opencode/schema/session-todo"
import { SessionTaskAssignments } from "@opencode/core/session/task-assignments"
import { SessionTodoStore } from "@opencode/core/session/todo-store"
import { SessionStore } from "@opencode/core/session/store"
import { Plugin } from "@opencode/core/plugin"
import { PluginHooks } from "@opencode/core/plugin/hooks"
import { PluginSupervisor } from "@opencode/core/plugin/supervisor"
import { Permission } from "@opencode/core/permission"
import { SubagentTool } from "@opencode/core/tool/plugin/subagent"
import { SessionHistoryTool } from "@opencode/core/tool/plugin/session-history"
import { Tool } from "@opencode/core/tool"
import { tmpdir } from "./fixture/tmpdir"
import { tempLocationLayer } from "./fixture/location"
import { tempGlobalLayer } from "./fixture/global"
import { offlineModels } from "./fixture/models"
import { testEffect } from "./lib/effect"
import { executeTool, registerToolPlugin, toolIdentity } from "./lib/tool"

// Reconciliation exposes canonical paths, including case folding on Windows.
const checkoutPath = (directory: string) =>
  process.platform === "win32"
    ? path.join(directory, "checkout.ts").replaceAll("\\", "/").toLowerCase()
    : path.join(directory, "checkout.ts")

const childText = "child final response"
const longChildText = "BEGIN report\n" + "x".repeat(223_500) + "middle evidence" + "y".repeat(223_500) + "\nEND verdict"
const completedOutput = (sessionID: Session.ID) =>
  `<subagent sessionID="${sessionID}" state="completed">\n${childText}\n</subagent>`
const childModel = Model.Ref.make({ id: Model.ID.make("child"), providerID: Provider.ID.make("test") })
const parentModel = Model.Ref.make({ id: Model.ID.make("parent"), providerID: Provider.ID.make("test") })
const overrideModel = Model.Ref.make({
  id: Model.ID.make("override"),
  providerID: Provider.ID.make("test"),
  variant: Model.VariantID.make("fast"),
})
const tokens = { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } }

/** A session `depth` levels below `root`: the last one takes `leaf`, the ones above it are plain parents. */
const nest = (
  sessions: Session.Interface,
  root: Session.Info,
  depth: number,
  leaf: { readonly title: string; readonly model?: Model.Ref },
) =>
  Effect.reduce(
    Array.from({ length: depth }),
    () => root,
    (current, _, index) =>
      sessions.create({ parentID: current.id, ...(index === depth - 1 ? leaf : { title: `ancestor ${index}` }) }),
  )

const outputSessionID = (value: unknown) =>
  Schema.decodeUnknownSync(Schema.Struct({ sessionID: Session.ID }))(value).sessionID

const executionNode = makeGlobalNode({
  service: SessionExecution.Service,
  layer: Layer.effect(
    SessionExecution.Service,
    Effect.gen(function* () {
      const bus = yield* Bus.Service
      const store = yield* SessionStore.Service
      const completed = new Set<Session.ID>()
      const complete = Effect.fn("SubagentTest.complete")(function* (sessionID: Session.ID) {
        if (completed.has(sessionID)) return
        const title = (yield* store.get(sessionID))?.title
        if (title?.includes("fail")) {
          yield* new SessionRunnerModel.ModelNotSelectedError({ sessionID })
          return
        }
        completed.add(sessionID)
        const assistantMessageID = SessionMessage.ID.create()
        yield* bus.publish(SessionEvent.Step.Started, {
          sessionID,
          assistantMessageID,
          agent: Agent.ID.make("reviewer"),
          model: childModel,
          started: 0,
        })
        yield* bus.publish(SessionEvent.Text.Started, {
          sessionID,
          assistantMessageID,
          ordinal: 0,
        })
        yield* bus.publish(SessionEvent.Text.Ended, {
          sessionID,
          assistantMessageID,
          ordinal: 0,
          text: title === "large report" ? longChildText : childText,
        })
        yield* bus.publish(SessionEvent.Step.Ended, {
          sessionID,
          assistantMessageID,
          finish: "stop",
          cost: Money.USD.zero,
          tokens,
        })
      })
      return SessionExecution.Service.of({
        active: Effect.succeed(new Set()),
        isActive: () => Effect.succeed(false),
        resume: complete,
        wake: () => Effect.void,
        interrupt: () => Effect.succeed(false),
        awaitIdle: (sessionID) => complete(sessionID).pipe(Effect.exit, Effect.asVoid),
      })
    }),
  ),
  deps: [Bus.node, SessionStore.node],
})

const subagentPluginSupervisor = makeLocationNode({
  name: "test/subagent-plugins",
  layer: Layer.effectDiscard(
    Effect.gen(function* () {
      const hooks = yield* PluginHooks.Service
      yield* registerToolPlugin(TaskReconcileTool.Plugin)
      yield* registerToolPlugin(SessionHistoryTool.Plugin)
      yield* registerToolPlugin(SubagentTool.Plugin, {}, (name, callback) => hooks.register("tool", name, callback))
    }),
  ).pipe(Layer.merge(idlePluginSupervisor)),
  deps: [
    HookRuntime.node,
    Agent.node,
    Config.node,
    Intelligence.node,
    Model.node,
    Permission.node,
    Session.node,
    Job.node,
    SubagentJob.node,
    SessionTodoStore.node,
    SessionTaskReconciliation.node,
    SessionTaskAssignments.node,
    SessionTaskContext.node,
    SessionGoalCompletion.node,
    Tool.node,
    PluginHooks.node,
  ],
})

const nodes = LayerNode.group([
  SessionTaskReconciliation.node,
  SessionGoalCompletion.node,
  SessionTodoStore.node,
  SessionTaskAssignments.node,
  SessionTaskFacts.node,
  SessionTaskContext.node,
  SessionGoal.node,
  Database.node,
  Bus.node,
  Job.node,
  Session.node,
  SessionExecution.node,
  LocationServiceMap.node,
])
const replacements = [
  Location.node.replace(tempLocationLayer),
  SessionExecution.node.replace(executionNode),
  Global.node.replace(tempGlobalLayer),
  offlineModels,
] satisfies LayerNode.Replacements
const productionIt = testEffect(AppNodeBuilder.build(nodes, replacements))
const it = testEffect(
  AppNodeBuilder.build(nodes, [...replacements, PluginSupervisor.node.replace(subagentPluginSupervisor)]),
)
const completionLLM = TestLLM.testLayer({ fallback: TestLLM.text(childText, "completion") })
const completionIt = testEffect(
  AppNodeBuilder.build(LayerNode.group([nodes, SessionRestart.node, KV.node]), [
    Location.node.replace(tempLocationLayer),
    Global.node.replace(tempGlobalLayer),
    offlineModels,
    PluginSupervisor.node.replace(subagentPluginSupervisor),
    LayerNodePlatform.llmClient.replace(completionLLM),
    SessionRunnerModel.node.replace(
      Layer.succeed(SessionRunnerModel.Service, {
        resolve: () =>
          Effect.succeed(
            SessionRunnerModel.resolved(
              LanguageModel.make({ id: "child", provider: "test", route: OpenAIChat.route }),
              {
                capabilities: { tools: true, input: ["text"], output: ["text"] },
                cost: [],
                limit: { context: 200_000, output: 32_000 },
              },
            ),
          ),
      }),
    ),
  ]).pipe(Layer.provideMerge(completionLLM)),
)

const withSubagent = (location: Location.Ref) =>
  Effect.gen(function* () {
    const locations = yield* LocationServiceMap.Service
    yield* Plugin.Service.use((plugins) => plugins.awaitActivation).pipe(Effect.provide(locations.get(location)))
    yield* Provider.Service.use((providers) =>
      providers.transform((editor) => {
        editor.models.update(overrideModel.providerID, overrideModel.id, (model) => {
          model.variants = [{ id: Model.VariantID.make("fast") }]
        })
        editor.models.update(Provider.ID.make("test"), Model.ID.make("plain"), () => {})
      }),
    ).pipe(Effect.provide(locations.get(location)))
    yield* Agent.Service.use((agents) =>
      agents.transform((editor) => {
        // The caller identity used by executeTool; subagent permission asserts against it.
        editor.update(toolIdentity.agent, (agent) => {
          agent.mode = "primary"
          agent.permissions.push({ action: "*", resource: "*", effect: "allow" })
        })
        editor.update(Agent.ID.make("reviewer"), (agent) => {
          agent.mode = "subagent"
          agent.model = childModel
        })
        editor.update(Agent.ID.make("fallback"), (agent) => {
          agent.mode = "subagent"
        })
        editor.update(Agent.ID.make("primary"), (agent) => {
          agent.mode = "primary"
        })
      }),
    ).pipe(Effect.provide(locations.get(location)))
  })

const record = Effect.fnUntraced(function* (sessionID: Session.ID, name: string, id: string) {
  const bus = yield* Bus.Service
  const assistantMessageID = SessionMessage.ID.create()
  yield* bus.publish(SessionEvent.Step.Started, {
    sessionID,
    assistantMessageID,
    agent: Agent.ID.make("build"),
    model: parentModel,
    started: Date.now(),
  })
  yield* bus.publish(SessionEvent.Tool.Input.Started, { sessionID, assistantMessageID, id, name })
  yield* bus.publish(SessionEvent.Tool.Called, {
    sessionID,
    assistantMessageID,
    id,
    input: name === "shell" ? { command: "bun -e 'if (2+2!==4) process.exit(1)'" } : { path: "checkout.ts" },
    executed: true,
  })
  const process =
    name === "shell"
      ? Bun.spawn(["bun", "-e", "if (2+2!==4) process.exit(1)"], { stdout: "pipe", stderr: "pipe" })
      : undefined
  const exit = process ? yield* Effect.promise(() => process.exited) : 0
  yield* bus.publish(SessionEvent.Tool.Success, {
    sessionID,
    assistantMessageID,
    id,
    content: [{ type: "text", text: "Verification completed" }],
    metadata: { exit },
    executed: true,
  })
  yield* bus.publish(SessionEvent.Step.Ended, {
    sessionID,
    assistantMessageID,
    finish: "stop",
    cost: Money.USD.zero,
    tokens,
  })
})

describe("SubagentTool", () => {
  test("bounds the parent excerpt at Unicode boundaries and preserves short reports", () => {
    const id = Session.ID.make("ses_source")
    const max = SubagentCompletion.REPORT_LIMIT
    const short = "x".repeat(max)
    expect(SubagentCompletion.parentReport(id, { text: short })).toBe(short)
    const longID = Session.ID.make("ses_" + short)
    expect(SubagentCompletion.parentReport(longID, { text: short.repeat(2) }).length).toBeLessThanOrEqual(max)
    for (const pad of ["", "x"]) {
      const text = pad + "🌙".repeat(max) + pad
      const excerpt = SubagentCompletion.parentReport(id, { text })
      expect(excerpt.length).toBeLessThanOrEqual(max)
      expect(excerpt).toContain(`Middle omitted from ${Buffer.byteLength(text)} bytes`)
      expect(Buffer.from(excerpt).toString("utf8")).toBe(excerpt)
    }
  })

  it.live("delivers a bounded large report in both modes and reads the middle from the exact child message", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const sessions = yield* Session.Service
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const parent = yield* sessions.create({ location })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const jobs = yield* Job.Service
          const bus = yield* Bus.Service
          const notice = yield* bus.subscribe(SessionEvent.InboxEnqueued).pipe(
            Stream.filter((event) => event.data.sessionID === parent.id && event.data.item.type === "synthetic"),
            Stream.take(1),
            Stream.runCollect,
            Effect.forkScoped({ startImmediately: true }),
          )
          for (const background of [false, true]) {
            const result = yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "call-large-" + background,
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "large report", prompt: "collect evidence", background },
              },
            })
            const sessionID = outputSessionID(result.metadata)
            const entry = background ? Array.from(yield* Fiber.join(notice))[0]?.data.item : undefined
            const item = result.content?.[0]
            const content = entry?.type === "synthetic" ? entry.payload.text : item?.type === "text" ? item.text : ""
            expect(content).toContain("BEGIN report")
            expect(content).toContain("END verdict")
            expect(content).not.toContain("middle evidence")
            expect(content.length).toBeLessThan(SubagentCompletion.REPORT_LIMIT + 256)
            const source = (yield* sessions.messages({ sessionID })).find((item) => item.type === "assistant")
            expect(source).toBeDefined()
            expect(SubagentCompletion.text(source)).toBe(longChildText)
            const reference = { sessionID, messageID: source!.id }
            expect(content).toContain(JSON.stringify(reference))
            if (!background) {
              const job = yield* jobs.get(sessionID)
              expect(job?.output).toBe(SubagentCompletion.parentReport(sessionID, { text: longChildText, ...reference }))
            }
            const page = yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "read-large-" + background,
                name: SessionHistoryTool.name,
                input: { ...reference, offset: longChildText.indexOf("middle evidence") },
              },
            })
            expect(JSON.parse(page.output).text).toStartWith("middle evidence")
          }
        }),
      ),
    ),
    30_000,
  )

  completionIt.live(
    "reconciles a tracked child only after parent verification and invalidates dependent results",
    () =>
      Effect.acquireRelease(
        Effect.promise(() => tmpdir()),
        (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
      ).pipe(
        Effect.flatMap((dir) =>
          Effect.gen(function* () {
            const sessions = yield* Session.Service
            const todos = yield* SessionTodoStore.Service
            const assignments = yield* SessionTaskAssignments.Service
            const jobs = yield* Job.Service
            const llm = yield* TestLLM.Test
            const goals = yield* SessionGoal.Service
            const contexts = yield* SessionTaskContext.Service
            const parent = yield* sessions.create({
              location: Location.Ref.make({ directory: AbsolutePath.make(dir.path) }),
              model: parentModel,
            })
            yield* withSubagent(parent.location)
            yield* sessions.prompt({
              sessionID: parent.id,
              text: "Implement checkout and verify integration",
              resume: false,
            })
            yield* sessions.resume(parent.id)
            yield* goals.start(parent.id, {
              objective: "Deliver checkout with a verified integration",
              criteria: ["Checkout and integration checks pass"],
              gates: ["Preserve public APIs"],
            })
            const shared = yield* contexts.get(parent.id)
            const created = (yield* todos.write({
              sessionID: parent.id,
              todos: [
                { content: "Implement checkout", criterion: "Checkout submits valid input", priority: "high" },
                { content: "Verify integration", criterion: "Integration checks pass", priority: "high" },
              ],
            })).todos
            yield* todos.write({
              sessionID: parent.id,
              todos: [{ id: created[1]!.id, dependencies: [created[0]!.id!] }],
            })
            const locations = yield* LocationServiceMap.Service
            const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
            const goalCompletion = yield* SessionGoalCompletion.Service
            const reconciliation = yield* SessionTaskReconciliation.Service
            const readReconciliation = Effect.fnUntraced(function* () {
              const result = yield* executeTool(registry, {
                sessionID: parent.id,
                ...toolIdentity,
                call: {
                  type: "tool-call",
                  id: "collect-task-results",
                  name: TaskReconcileTool.name,
                  input: { taskID: created[1]!.id },
                },
              })
              expect(result.status).toBe("completed")
              return Schema.decodeUnknownSync(SessionTodo.Reconciliation)(result.output)
            })
            const launch = (taskID: string, id: string) =>
              executeTool(registry, {
                sessionID: parent.id,
                ...toolIdentity,
                call: {
                  type: "tool-call",
                  id,
                  name: SubagentTool.name,
                  input: {
                    agent: "reviewer",
                    description: "Checkout validation",
                    prompt: "Inspect checkout; return findings without edits",
                    taskID,
                    background: true,
                  },
                },
              })
            expect((yield* launch(created[1]!.id!, "blocked-dependency")).status).toBe("error")
            const gate = yield* Deferred.make<void>()
            yield* llm.push(
              Stream.unwrap(
                Deferred.await(gate).pipe(Effect.as(Stream.fromIterable(TestLLM.text(childText, "tracked-result")))),
              ),
            )
            const concurrent = yield* Effect.all(
              [launch(created[0]!.id!, "tracked-launch"), launch(created[0]!.id!, "concurrent-launch")],
              { concurrency: "unbounded" },
            )
            expect(concurrent.map((result) => result.status).toSorted()).toEqual(["completed", "error"])
            const launched = concurrent.find((result) => result.status === "completed")!
            const childID = outputSessionID(launched.metadata)
            expect((yield* assignments.snapshot(parent.id, yield* todos.get(parent.id)))[0]).toMatchObject({
              taskID: created[0]!.id,
              sessionID: childID,
              state: "running",
              current: true,
              context: shared,
            })
            expect((yield* launch(created[0]!.id!, "duplicate-launch")).status).toBe("error")
            expect((yield* sessions.list({ parentID: parent.id })).data).toHaveLength(1)
            expect((yield* goalCompletion.check(parent.id).pipe(Effect.flip)).message).toContain(
              "unsettled delegated work",
            )
            yield* Deferred.succeed(gate, undefined)
            yield* jobs.wait({ id: childID })
            yield* sessions.wait(parent.id)
            const settled = yield* assignments.snapshot(parent.id, yield* todos.get(parent.id))
            expect(settled[0]).toMatchObject({ state: "settled", current: true, review: "unverified" })
            const waiting = yield* readReconciliation()
            expect(waiting).toMatchObject({ executionSettled: true, acceptanceReady: false })
            expect(waiting.inputs[0]).toMatchObject({
              acceptance: "pending",
              contributions: [
                { current: true, execution: "succeeded", response: { text: childText, truncated: false } },
              ],
            })
            expect((yield* todos.get(parent.id))[0]!.status).not.toBe("completed")
            const child = yield* sessions.get(childID)
            expect(SubagentReview.read(child.metadata)?.task?.id).toBe(created[0]!.id)
            expect(JSON.stringify(yield* sessions.context(childID))).toContain("Tracked task contract")
            expect(SubagentReview.read(child.metadata)?.task?.context).toEqual(shared)
            expect(yield* contexts.get(childID)).toEqual(shared)
            expect(JSON.stringify(yield* sessions.context(childID))).toContain(
              "Deliver checkout with a verified integration",
            )
            yield* goals.recordUsage(parent.id, shared!.goal.id, 123)
            yield* goals.control(parent.id, { action: "pause" })
            yield* goals.control(parent.id, { action: "resume" })
            expect(yield* contexts.get(parent.id)).toEqual(shared)
            expect((yield* assignments.snapshot(parent.id, yield* todos.get(parent.id)))[0]!.current).toBe(true)
            yield* goals.control(parent.id, { action: "pause" })
            yield* goals.start(parent.id, {
              objective: "Deliver checkout with malformed-input protection",
              criteria: ["Malformed inputs are rejected"],
            })
            const updatedContext = yield* contexts.get(parent.id)
            expect(updatedContext?.version).not.toBe(shared?.version)
            const outdated = yield* assignments.snapshot(parent.id, yield* todos.get(parent.id))
            expect(outdated[0]).toMatchObject({ current: false, context: shared })
            expect((yield* readReconciliation()).context).toEqual(updatedContext)
            expect((yield* readReconciliation()).convergence).toMatchObject({
              waitingFor: [created[0]!.id],
              ready: false,
            })
            yield* todos.write({
              sessionID: parent.id,
              todos: [{ id: created[0]!.id, criterion: "Checkout also rejects malformed input" }],
            })
            expect((yield* assignments.snapshot(parent.id, yield* todos.get(parent.id)))[0]!.current).toBe(false)
            expect((yield* readReconciliation()).inputs[0]!.contributions[0]!.current).toBe(false)
            const continued = yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "tracked-continuation",
                name: SubagentTool.name,
                input: {
                  agent: "reviewer",
                  description: "Updated checkout review",
                  prompt: "Inspect the updated acceptance criterion",
                  sessionID: childID,
                },
              },
            })
            expect(continued.status).toBe("completed")
            const refreshed = SubagentReview.read((yield* sessions.get(childID)).metadata)!
            yield* SubagentCompletion.record(sessions, {
              childSessionID: childID,
              promptID: SubagentReview.read(child.metadata)!.task!.promptID,
              status: "error",
              error: "Late result from the previous prompt",
            })
            expect(SubagentReview.read((yield* sessions.get(childID)).metadata)?.completion).toEqual(
              refreshed.completion,
            )
            yield* SubagentCompletion.record(sessions, {
              childSessionID: childID,
              promptID: refreshed.task!.promptID,
              status: "completed",
            })
            expect(SubagentReview.read((yield* sessions.get(childID)).metadata)?.completion).toEqual(
              refreshed.completion,
            )
            expect((yield* assignments.snapshot(parent.id, yield* todos.get(parent.id)))[0]!.current).toBe(true)
            expect(SubagentReview.read((yield* sessions.get(childID)).metadata)?.task?.context).toEqual(updatedContext)
            expect(SubagentReview.read((yield* sessions.get(childID)).metadata)?.criteria).toEqual([
              "Checkout also rejects malformed input",
            ])
            const descendant = yield* sessions.create({
              parentID: childID,
              title: "Nested verification",
              model: childModel,
            })
            yield* sessions.prompt({ sessionID: descendant.id, text: "Inspect checkout once", resume: false })
            expect((yield* assignments.snapshot(parent.id, yield* todos.get(parent.id)))[0]!.state).toBe("running")
            expect((yield* goalCompletion.check(parent.id).pipe(Effect.flip)).message).toContain(
              "unsettled delegated work",
            )
            yield* sessions.resume(descendant.id)

            // A settled summary alone cannot finish the task: only a parent check can reconcile it.
            expect(
              SessionTaskAssignments.completionError(settled, { ...created[0]!, status: "completed" }, []),
            ).toContain("needs parent verification")
            yield* record(parent.id, "shell", "parent-verification")
            const completed = (yield* todos.write({
              sessionID: parent.id,
              todos: created.map((task) => ({
                id: task.id,
                status: "completed",
                evidence: {
                  callID: "parent-verification",
                  explanation: "The parent integration check passed after the delegated inspection settled",
                },
              })),
            })).todos
            expect(completed.every((task) => task.status === "completed")).toBe(true)
            yield* goalCompletion.check(parent.id)
            expect((yield* readReconciliation()).acceptanceReady).toBe(true)
            expect((yield* readReconciliation()).convergence).toEqual({
              required: [created[0]!.id],
              accepted: [created[0]!.id],
              waitingFor: [],
              ready: true,
            })
            yield* record(parent.id, TaskReconcileTool.name, "reconciliation-is-not-proof")
            const rejectedProof = yield* todos
              .write({
                sessionID: parent.id,
                todos: [
                  {
                    id: created[0]!.id,
                    status: "completed",
                    evidence: {
                      callID: "reconciliation-is-not-proof",
                      explanation: "This report summarizes the delegated work",
                    },
                  },
                ],
              })
              .pipe(Effect.flip)
            expect(rejectedProof.message).toContain("failed result")
            yield* record(childID, "edit", "late-child-edit")
            const stale = yield* readReconciliation()
            expect(stale.acceptanceReady).toBe(false)
            expect(stale.inputs[0]!.acceptance).toBe("stale")
            expect(stale.inputs[0]!.contributions[0]!.changedPaths).toContain(checkoutPath(dir.path))
            expect((yield* todos.get(parent.id))[0]!.status).toBe("completed")
            expect(
              (yield* reconciliation.inspect(parent.id, created[1]!.id!, 999).pipe(Effect.flip)).message,
            ).toContain("changed")
            const facts = yield* SessionTaskFacts.Service
            expect(
              (yield* facts.load(parent.id)).results.some(
                (entry) => entry.callID === "late-child-edit" && entry.kind === "edit",
              ),
            ).toBe(true)
            const reopened = yield* todos.review(parent.id)
            expect(reopened.every((task) => task.status !== "completed")).toBe(true)
          }),
        ),
      ),
    30_000,
  )

  completionIt.live(
    "collects required results with durable failures, bounded evidence and overlapping files",
    () =>
      Effect.acquireRelease(
        Effect.promise(() => tmpdir()),
        (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
      ).pipe(
        Effect.flatMap((dir) =>
          Effect.gen(function* () {
            const sessions = yield* Session.Service
            const todos = yield* SessionTodoStore.Service
            const reconciliation = yield* SessionTaskReconciliation.Service
            const jobs = yield* Job.Service
            const llm = yield* TestLLM.Test
            const parent = yield* sessions.create({
              location: Location.Ref.make({ directory: AbsolutePath.make(dir.path) }),
              model: parentModel,
            })
            yield* withSubagent(parent.location)
            yield* sessions.prompt({
              sessionID: parent.id,
              text: "Implement the API and client, then integrate both",
              resume: false,
            })
            yield* sessions.resume(parent.id)
            const tasks = (yield* todos.write({
              sessionID: parent.id,
              todos: [
                { content: "Implement API", criterion: "API checks pass", priority: "high" },
                { content: "Implement client", criterion: "Client checks pass", priority: "high" },
                { content: "Integrate delivery", criterion: "Integration checks pass", priority: "high" },
              ],
            })).todos
            yield* todos.write({
              sessionID: parent.id,
              todos: [{ id: tasks[2]!.id, dependencies: [tasks[0]!.id!, tasks[1]!.id!] }],
            })
            const locations = yield* LocationServiceMap.Service
            const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
            const launch = (taskID: string, description: string) =>
              executeTool(registry, {
                sessionID: parent.id,
                ...toolIdentity,
                call: {
                  type: "tool-call",
                  id: description,
                  name: SubagentTool.name,
                  input: {
                    agent: "reviewer",
                    description,
                    prompt: "Inspect this requirement and report evidence",
                    taskID,
                  },
                },
              })
            yield* llm.push(
              TestLLM.failAfter(
                new AIError({ reason: new InvalidRequestError({ message: "Provider rejected the input" }) }),
              ),
            )
            expect((yield* launch(tasks[0]!.id!, "failed-input")).status).toBe("error")
            const failed = (yield* sessions.list({ parentID: parent.id })).data[0]!
            expect(SubagentReview.read(failed.metadata)?.completion).toMatchObject({ status: "error" })
            const fullText = "coverage\n" + "verified detail ".repeat(1_000) + "\nfinal finding"
            yield* llm.push(TestLLM.text(fullText, "large-result"))
            const completed = yield* launch(tasks[1]!.id!, "successful-input")
            expect(completed.status).toBe("completed")
            const childID = outputSessionID(completed.metadata)
            yield* record(failed.id, "edit", "failed-shared-edit")
            yield* record(childID, "edit", "successful-shared-edit")
            yield* Effect.forEach(
              Array.from({ length: SessionTaskReconciliation.LIMITS.checks + 1 }, (_, index) => index),
              (index) => record(childID, "shell", `child-check-${index}`),
            )
            const beforeEdit = yield* reconciliation.inspect(parent.id, tasks[2]!.id!)
            expect(beforeEdit.inputs[1]!.contributions[0]!.checks.every((check) => check.fresh)).toBe(true)
            yield* record(childID, "edit", "post-check-edit")
            const report = yield* reconciliation.inspect(parent.id, tasks[2]!.id!)
            expect(report).toMatchObject({ executionSettled: true, acceptanceReady: false })
            expect(report.inputs[0]!.contributions[0]).toMatchObject({
              execution: "failed",
              completion: { status: "error" },
            })
            expect(report.inputs[1]!.contributions[0]).toMatchObject({
              execution: "succeeded",
              response: { truncated: true, hash: SessionTaskFacts.hash(fullText) },
              omittedChecks: 1,
              unknownWriteScope: true,
            })
            const response = report.inputs[1]!.contributions[0]!.response!
            expect(response.text.length).toBeLessThanOrEqual(SessionTaskReconciliation.LIMITS.response)
            expect(response.text).toStartWith("coverage\n")
            expect(response.text).toEndWith("\nfinal finding")
            expect(response.text).toContain(JSON.stringify({ sessionID: childID, messageID: response.messageID }))
            expect(report.inputs[1]!.contributions[0]!.checks).toHaveLength(SessionTaskReconciliation.LIMITS.checks)
            expect(
              report.inputs[1]!.contributions[0]!.checks.every(
                (check) => !check.fresh && check.invalidatedBy?.callID === "post-check-edit",
              ),
            ).toBe(true)
            expect(report.overlaps).toEqual([{ path: checkoutPath(dir.path), taskIDs: [tasks[0]!.id!, tasks[1]!.id!] }])
            expect(report.inputs.every((input) => input.acceptance === "pending")).toBe(true)
            yield* Effect.forEach(
              Array.from({ length: 26 }, (_, index) => index),
              (index) =>
                Effect.gen(function* () {
                  const job = yield* jobs.start({ id: `eviction-${index}`, type: "test", run: Effect.succeed("done") })
                  yield* jobs.block({ id: job.id, sessionID: parent.id })
                }),
            )
            expect(yield* jobs.get(failed.id)).toBeUndefined()
            expect(
              (yield* reconciliation.inspect(parent.id, tasks[2]!.id!)).inputs[0]!.contributions[0]!.execution,
            ).toBe("failed")
            const extended = (yield* todos.write({
              sessionID: parent.id,
              todos: [{ content: "Optional exploration", criterion: "Exploration reports findings", priority: "low" }],
            })).todos
            const optional = extended.at(-1)!
            yield* todos.write({
              sessionID: parent.id,
              todos: [
                { id: tasks[2]!.id, dependencies: [tasks[0]!.id!, tasks[1]!.id!, optional.id!] },
                { id: tasks[1]!.id, status: "blocked", reason: "Integration fixture requires a missing service" },
              ],
            })
            const incomplete = yield* reconciliation.inspect(parent.id, tasks[2]!.id!)
            expect(incomplete.executionSettled).toBe(false)
            expect(incomplete.inputs[1]!.acceptance).toBe("blocked")
            expect(incomplete.inputs[2]!.contributions).toEqual([])
            yield* sessions.prompt({ sessionID: parent.id, text: "Drop the optional exploration", resume: false })
            yield* sessions.resume(parent.id)
            yield* todos.write({
              sessionID: parent.id,
              todos: [
                {
                  id: optional.id,
                  status: "cancelled",
                  reason: "The user removed optional exploration",
                  scopeChange: { quote: "Drop the optional exploration" },
                },
              ],
            })
            const cancelled = yield* reconciliation.inspect(parent.id, tasks[2]!.id!)
            expect(cancelled.inputs[2]!.acceptance).toBe("cancelled")
            expect(cancelled.acceptanceReady).toBe(false)
            expect((yield* reconciliation.inspect(parent.id, "foreign-task").pipe(Effect.flip)).message).toContain(
              "Unknown task",
            )
          }),
        ),
      ),
    30_000,
  )

  completionIt.live("admits one durable completion across live delivery and restart replay", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({
            location: Location.Ref.make({ directory: AbsolutePath.make(dir.path) }),
            model: parentModel,
            title: "Completion recipient",
          })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const jobs = yield* Job.Service
          const bus = yield* Bus.Service
          const admitted = yield* Deferred.make<Job.Background>()
          const notifications: SessionMessage.ID[] = []
          yield* bus.project(SessionEvent.InboxEnqueued, (event) =>
            Effect.gen(function* () {
              if (event.data.sessionID !== parent.id || event.data.item.type !== "synthetic") return
              notifications.push(event.data.inboxID)
              const marker = (yield* jobs.pendingBackground).find((job) => job.notificationID === event.data.inboxID)
              // The marker must survive until admission commits, not merely until delivery starts.
              expect(marker?.status).toBe("completed")
              if (marker) yield* Deferred.succeed(admitted, marker)
            }),
          )

          const result = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-completion-replay",
              name: SubagentTool.name,
              input: { agent: "reviewer", description: "background review", prompt: "review", background: true },
            },
          })
          const marker = yield* Deferred.await(admitted)
          yield* jobs.pendingBackground.pipe(Effect.repeat({ until: (pending) => pending.length === 0 }))
          yield* sessions.wait(parent.id)
          const messages = (yield* sessions.context(parent.id)).filter((message) => message.type === "synthetic")
          expect(messages).toEqual([
            expect.objectContaining({
              id: marker.notificationID,
              description: "background review",
              text: `<subagent sessionID="${outputSessionID(result.metadata)}" state="completed" description="background review">\n${childText}\n</subagent>`,
              metadata: {
                source: "subagent",
                childID: outputSessionID(result.metadata),
                agent: "reviewer",
                state: "completed",
              },
            }),
          ])

          // Reproduce a crash after admission but before acknowledgment using the real persisted marker.
          const kv = yield* KV.Service
          yield* kv.set(`job.background/${marker.notificationID}`, marker)
          const restart = yield* SessionRestart.Service
          yield* restart.resumeSuspendedSessions
          yield* sessions.wait(parent.id)
          expect(notifications).toEqual([marker.notificationID])
          expect((yield* sessions.context(parent.id)).filter((message) => message.type === "synthetic")).toEqual(
            messages,
          )
          expect(yield* jobs.pendingBackground).toEqual([])

          // Older servers persisted the full output. Replay it through the existing restart path.
          const legacyID = SessionMessage.ID.create()
          yield* kv.set(`job.background/${legacyID}`, { ...marker, notificationID: legacyID, output: longChildText })
          yield* restart.resumeSuspendedSessions
          yield* sessions.wait(parent.id)
          const replay = yield* sessions.message({ sessionID: parent.id, messageID: legacyID })
          expect(replay?.type).toBe("synthetic")
          if (replay?.type !== "synthetic") return yield* Effect.die("Missing recovered report")
          expect(replay.text).toContain("BEGIN report")
          expect(replay.text).toContain("END verdict")
          expect(replay.text).toContain(JSON.stringify({ sessionID: outputSessionID(result.metadata) }))
          expect(replay.text.length).toBeLessThan(SubagentCompletion.REPORT_LIMIT + 256)
          expect(notifications).toEqual([marker.notificationID, legacyID])
          expect(yield* jobs.pendingBackground).toEqual([])
        }),
      ),
    ),
  )

  productionIt.live("registers globally while resolving agents from the caller location", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const session = yield* Session.Service
          const parent = yield* session.create({ location })
          yield* withSubagent(parent.location)

          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          expect((yield* registry.snapshot()).definitions.map((tool) => tool.name)).toContain(SubagentTool.name)
          expect(
            yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "call-primary",
                name: SubagentTool.name,
                input: { agent: "primary", description: "primary", prompt: "should fail" },
              },
            }),
          ).toEqual({
            status: "error",
            error: { type: "tool.execution", message: "Agent primary cannot run as a subagent" },
          })
        }),
      ),
    ),
  )

  it.live("prevents subagents from nesting past the default depth", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const root = yield* sessions.create({ location })
          const parent = yield* nest(sessions, root, SubagentTool.LIMITS.depth, { title: "parent" })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))

          expect(
            yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "call-nested-subagent",
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "nested", prompt: "should fail" },
              },
            }),
          ).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: expect.stringContaining(`Subagent depth limit reached (${SubagentTool.LIMITS.depth})`),
            },
          })
          expect((yield* sessions.list({ parentID: parent.id })).data).toHaveLength(0)
        }),
      ),
    ),
  )

  it.live("allows nested subagents up to the configured depth", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          yield* Effect.promise(() =>
            Bun.write(
              path.join(dir.path, "opencode.json"),
              JSON.stringify({ experimental: { subagent_depth: SubagentTool.LIMITS.depth + 1 } }),
            ),
          )
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const root = yield* sessions.create({ location })
          const parent = yield* nest(sessions, root, SubagentTool.LIMITS.depth, { title: "parent", model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))

          const settled = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-configured-nested-subagent",
              name: SubagentTool.name,
              input: { agent: "reviewer", description: "nested", prompt: "should run" },
            },
          })

          expect(settled).toMatchObject({
            status: "completed",
            metadata: { status: "completed" },
            content: [{ type: "text", text: expect.stringContaining(childText) }],
          })
          expect(settled.metadata).toEqual({
            sessionID: outputSessionID(settled.metadata),
            status: "completed",
          })
          expect((yield* sessions.get(outputSessionID(settled.metadata))).parentID).toBe(parent.id)
        }),
      ),
    ),
  )

  it.live("refuses new subagents past the per-request cap with an actionable error", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          yield* Effect.promise(() =>
            Bun.write(
              path.join(dir.path, "opencode.json"),
              JSON.stringify({ experimental: { subagent_limits: { per_request: 1 } } }),
            ),
          )
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const call = (id: string) =>
            executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id,
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "review", prompt: "review this" },
              },
            })

          expect(yield* call("call-within-cap")).toMatchObject({ status: "completed" })
          expect(yield* call("call-over-cap")).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: expect.stringContaining("(limit 1, experimental.subagent_limits.per_request)"),
            },
          })
          expect((yield* sessions.list({ parentID: parent.id })).data).toHaveLength(1)
        }),
      ),
    ),
  )

  it.live("reviews a structured brief's result and records the verdict on the child", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))

          const settled = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-structured-brief",
              name: SubagentTool.name,
              input: {
                agent: "reviewer",
                description: "review",
                prompt: "Review the renderer module and report every finding with its location.",
                scope: ["src/**"],
                done_criteria: ["final response lists the findings"],
                return_format: "A list of findings",
              },
            },
          })

          const childID = outputSessionID(settled.metadata)
          // Single reasoning runs the mechanical checks only, so the result is never reported as checked.
          expect(settled).toMatchObject({
            status: "completed",
            metadata: { sessionID: childID, status: "completed", review: { decision: "unverified", repaired: false } },
            content: [{ type: "text", text: expect.stringContaining('<review decision="unverified">') }],
          })
          const brief = SubagentReview.read((yield* sessions.get(childID)).metadata)
          expect(brief).toMatchObject({
            prompt: "Review the renderer module and report every finding with its location.",
            scope: ["src/**"],
            criteria: ["final response lists the findings"],
            returnFormat: "A list of findings",
            parentSessionID: parent.id,
            verdict: "unverified",
            result: { decision: "unverified", repaired: false },
          })
          const prompt = (yield* sessions.inbox(childID)).find((message) => message.type === "user")?.payload.text
          expect(prompt).toContain("<brief>")
          expect(prompt).toContain("- src/**")
          expect(prompt).toContain("Return format: A list of findings")
        }),
      ),
    ),
  )

  it.live("runs a foreground child session and returns the final assistant text", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const progress: Tool.Metadata[] = []

          const settled = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            progress: (update) => Effect.sync(() => progress.push(update)),
            call: {
              type: "tool-call",
              id: "call-subagent",
              name: SubagentTool.name,
              input: { agent: "reviewer", description: "review", prompt: "review this", model: "", sessionID: "" },
            },
          })

          expect(settled).toMatchObject({
            status: "completed",
            metadata: { status: "completed" },
            content: [{ type: "text", text: expect.stringContaining(childText) }],
          })
          const child = yield* sessions.get(outputSessionID(settled.metadata))
          expect(settled.content).toEqual([{ type: "text", text: completedOutput(child.id) }])
          expect(settled.metadata).toEqual({ sessionID: child.id, status: "completed" })
          expect(progress[0]).toEqual({ sessionID: child.id, status: "running" })
          expect(child).toMatchObject({
            parentID: parent.id,
            location: parent.location,
            agent: "reviewer",
            model: childModel,
          })
          expect((yield* sessions.inbox(child.id)).find((message) => message.type === "user")?.payload.text).toBe(
            "You are a subagent spawned by another session.\nreview this",
          )

          const fallback = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-subagent-fallback",
              name: SubagentTool.name,
              input: { agent: "fallback", description: "fallback", prompt: "fallback" },
            },
          })
          const fallbackChild = yield* sessions.get(outputSessionID(fallback.metadata))
          expect(fallbackChild).toMatchObject({ parentID: parent.id, model: parentModel })
        }),
      ),
    ),
  )

  it.live("continues an existing child session", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))

          const first = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-subagent-first",
              name: SubagentTool.name,
              input: { agent: "reviewer", description: "review", prompt: "review this" },
            },
          })
          const childID = outputSessionID(first.metadata)
          const second = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-subagent-second",
              name: SubagentTool.name,
              input: {
                agent: "reviewer",
                description: "follow up",
                prompt: "continue this",
                sessionID: childID,
                model: "",
              },
            },
          })

          expect(outputSessionID(second.metadata)).toBe(childID)
          expect((yield* sessions.list({ parentID: parent.id })).data).toHaveLength(1)
          expect((yield* sessions.get(childID)).title).toBe("review")
          expect(
            (yield* sessions.inbox(childID)).flatMap((message) =>
              message.type === "user" ? [message.payload.text] : [],
            ),
          ).toEqual(["You are a subagent spawned by another session.\nreview this", "continue this"])
          expect(second.content).toEqual([{ type: "text", text: completedOutput(childID) }])
        }),
      ),
    ),
  )

  it.live("steers a running child session in the background", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          const child = yield* sessions.create({
            parentID: parent.id,
            title: "review",
            agent: Agent.ID.make("reviewer"),
            model: childModel,
          })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const jobs = yield* Job.Service
          yield* jobs.start({ id: child.id, type: SubagentTool.name, run: Effect.never })

          const result = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-running-subagent",
              name: SubagentTool.name,
              input: {
                agent: "reviewer",
                description: "follow up",
                prompt: "continue while running",
                sessionID: child.id,
                background: true,
              },
            },
          })

          expect(result).toMatchObject({
            status: "completed",
            metadata: { sessionID: child.id, status: "running" },
          })
          expect((yield* sessions.inbox(child.id)).find((message) => message.type === "user")?.payload.text).toBe(
            "continue while running",
          )
          expect((yield* jobs.get(child.id))?.status).toBe("running")
          yield* jobs.cancel(child.id)
        }),
      ),
    ),
  )

  it.live("rejects unrelated children and switches agents on continuation", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          const otherParent = yield* sessions.create({ location, model: parentModel })
          const unrelated = yield* sessions.create({
            parentID: otherParent.id,
            title: "other review",
            agent: Agent.ID.make("reviewer"),
          })
          const switched = yield* sessions.create({
            parentID: parent.id,
            title: "fallback review",
            agent: Agent.ID.make("fallback"),
            model: parentModel,
          })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const call = (sessionID: Session.ID, id: string, agent = "reviewer") =>
            executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call" as const,
                id,
                name: SubagentTool.name,
                input: { agent, description: "follow up", prompt: "continue", sessionID },
              },
            })

          const missing = Session.ID.create()
          expect(yield* call(missing, "call-missing-child")).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: `Subagent session not found: ${missing}`,
            },
          })
          expect(
            yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "call-malformed-child-id",
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "follow up", prompt: "continue", sessionID: "placeholder" },
              },
            }),
          ).toMatchObject({
            status: "error",
            error: { message: expect.stringContaining('sessionID: Expected a string starting with "ses"') },
          })
          expect(yield* call(parent.id, "call-parent-id")).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: `Session ${parent.id} is not a child of the current session`,
            },
          })
          expect(yield* call(unrelated.id, "call-unrelated-child")).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: `Session ${unrelated.id} is not a child of the current session`,
            },
          })
          expect(yield* call(switched.id, "call-switched-child")).toMatchObject({
            status: "completed",
            metadata: { sessionID: switched.id, status: "completed" },
          })
          expect(yield* sessions.get(switched.id)).toMatchObject({
            agent: "reviewer",
            model: childModel,
          })
          // Switching to an agent without a configured model keeps the child's current model.
          expect(yield* call(switched.id, "call-modelless-switch", "fallback")).toMatchObject({
            status: "completed",
            metadata: { sessionID: switched.id, status: "completed" },
          })
          expect(yield* sessions.get(switched.id)).toMatchObject({
            agent: "fallback",
            model: childModel,
          })
        }),
      ),
    ),
  )

  it.live("runs the child on an explicitly requested model", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location, model: parentModel })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const call = (id: string, input: Record<string, unknown>) =>
            executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call" as const,
                id,
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "review", prompt: "review this", ...input },
              },
            })

          // The requested model beats the agent's configured model.
          const spawned = yield* call("call-override", { model: "test/override#fast", sessionID: "" })
          expect(spawned).toMatchObject({ status: "completed", metadata: { status: "completed" } })
          const child = yield* sessions.get(outputSessionID(spawned.metadata))
          expect(child).toMatchObject({ agent: "reviewer", model: overrideModel })

          // Continuing with a model switches the existing child even when the agent is unchanged.
          const continued = yield* call("call-override-continue", { sessionID: child.id, model: "test/override" })
          expect(continued).toMatchObject({ status: "completed", metadata: { sessionID: child.id } })
          expect((yield* sessions.get(child.id)).model).toEqual({
            id: overrideModel.id,
            providerID: overrideModel.providerID,
            variant: Model.VariantID.make("default"),
          })

          const failures = [
            ["not-a-ref", 'Invalid model "not-a-ref". Use "providerID/modelID" or "providerID/modelID#variant".'],
            ["test/missing", 'Model "test/missing" is not available. Use the models tool to see what is available.'],
            ["test/override#slow", 'Variant "slow" is not available for "test/override". Available: fast.'],
            ["test/plain#high", 'Model "test/plain" has no variants. Omit the variant.'],
          ] as const
          for (const [model, message] of failures) {
            expect(yield* call(`call-${model}`, { model })).toEqual({
              status: "error",
              error: { type: "tool.execution", message },
            })
          }
        }),
      ),
    ),
  )

  it.live("returns child runner failures as tool errors", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))

          expect(
            yield* executeTool(registry, {
              sessionID: parent.id,
              ...toolIdentity,
              call: {
                type: "tool-call",
                id: "call-subagent-failure",
                name: SubagentTool.name,
                input: { agent: "reviewer", description: "fail review", prompt: "please fail" },
              },
            }),
          ).toEqual({
            status: "error",
            error: {
              type: "tool.execution",
              message: expect.stringContaining("No model is available for session"),
            },
          })
        }),
      ),
    ),
  )

  it.live("notifies once when background work completes", () =>
    Effect.acquireRelease(
      Effect.promise(() => tmpdir()),
      (dir) => Effect.promise(() => dir[Symbol.asyncDispose]()),
    ).pipe(
      Effect.flatMap((dir) =>
        Effect.gen(function* () {
          const location = Location.Ref.make({ directory: AbsolutePath.make(dir.path) })
          const sessions = yield* Session.Service
          const parent = yield* sessions.create({ location })
          yield* withSubagent(parent.location)
          const locations = yield* LocationServiceMap.Service
          const registry = yield* Tool.Service.pipe(Effect.provide(locations.get(parent.location)))
          const bus = yield* Bus.Service
          const admitted = yield* bus.subscribe(SessionEvent.InboxEnqueued).pipe(
            Stream.filter((event) => event.data.sessionID === parent.id && event.data.item.type === "synthetic"),
            Stream.take(1),
            Stream.runCollect,
            Effect.forkScoped({ startImmediately: true }),
          )

          const settled = yield* executeTool(registry, {
            sessionID: parent.id,
            ...toolIdentity,
            call: {
              type: "tool-call",
              id: "call-background-subagent",
              name: SubagentTool.name,
              input: { agent: "reviewer", description: "background review", prompt: "review", background: true },
            },
          })
          const childID = outputSessionID(settled.metadata)
          expect(settled.metadata).toMatchObject({
            status: "running",
          })
          expect(settled.metadata).toEqual({ sessionID: childID, status: "running" })
          expect(settled.content).toEqual([{ type: "text", text: expect.stringContaining(`sessionID: ${childID}`) }])

          const admission = Array.from(yield* Fiber.join(admitted))[0]
          expect(admission?.data.item.type).toBe("synthetic")
          if (admission?.data.item.type !== "synthetic") return yield* Effect.die("Expected synthetic inbox item")
          expect(admission?.data.item.payload.text).toContain(`<subagent sessionID="${childID}" state="completed"`)
          expect(admission?.data.item.payload).toMatchObject({
            description: "background review",
            metadata: {
              source: "subagent",
              childID,
              agent: "reviewer",
              state: "completed",
            },
          })
          const database = yield* Database.Service
          yield* SessionInbox.promote(database.db, bus, parent.id, "steer")
          const synthetic = (yield* sessions.context(parent.id)).filter((message) => message.type === "synthetic")
          expect(synthetic).toHaveLength(1)
          expect(synthetic[0]?.text).toContain(`<subagent sessionID="${childID}" state="completed"`)
          expect(synthetic[0]?.text).toContain(childText)
        }),
      ),
    ),
  )
})
