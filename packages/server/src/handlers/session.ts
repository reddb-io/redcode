import { Session } from "@opencode/core/session"
import { SessionExecution } from "@opencode/core/session/execution"
import { SessionStore } from "@opencode/core/session/store"
import { SessionArtifacts } from "@opencode/core/session/artifacts"
import { Bus } from "@opencode/core/bus"
import { MonitorRuntime } from "@opencode/core/monitor"
import { Monitor } from "@opencode/schema/monitor"
import { ClientPresence } from "@opencode/schema/client-presence"
import { SessionOrigin } from "@opencode/schema/session-origin"
import { SessionTaskReconciliation } from "@opencode/core/session/task-reconciliation"
import { SessionTaskGraph } from "@opencode/core/session/task-graph"
import { SessionTaskAssignments } from "@opencode/core/session/task-assignments"
import { SessionExecutionGraph } from "@opencode/core/session/execution-graph"
import { SessionTodoStore } from "@opencode/core/session/todo-store"
import { SessionTodo } from "@opencode/schema/session-todo"
import { TaskIntegration } from "../task-integration"
import { SessionGoal } from "@opencode/core/session/goal"
import { SessionBudget } from "@opencode/core/session/budget"
import { Intelligence } from "@opencode/core/intelligence"
import { IntelligenceGoalCommand } from "@opencode/core/intelligence/goal-command"
import { DesignStore } from "@opencode/core/design/store"
import { DesignConversations } from "@opencode/core/design/conversations"
import { DesignFeed } from "@opencode/core/design/feed"
import { DesignHandoff } from "@opencode/core/design/handoff"
import { Design } from "@opencode/schema/design"
import { SessionStats } from "@opencode/core/session/stats"
import { SessionUsageMirror } from "@opencode/core/usage/mirror"
import { SessionTitle } from "@opencode/core/session/title"
import { SessionTransfer } from "@opencode/core/session/transfer"
import { SessionImport } from "@opencode/core/session/import/service"
import { SessionShare } from "@opencode/core/session/share"
import { InstructionEntry } from "@opencode/core/session/instruction-entry"
import { Form } from "@opencode/core/form"
import { Permission } from "@opencode/core/permission"
import { Instance } from "@opencode/core/instance/service"
import { DateTime, Effect, Schema, Stream } from "effect"
import { HttpServerResponse } from "effect/unstable/http"
import { HttpApiBuilder, HttpApiSchema } from "effect/unstable/httpapi"
import { SessionMediaMessageResponse } from "@opencode/protocol/groups/message"
import { Api } from "../api"
import { wantsMediaRefs } from "../media-uri"
import {
  ConflictError,
  DesignNotFoundError,
  CommandExecutionError,
  CommandNotFoundError,
  FormAlreadySettledError,
  FormInvalidAnswerError,
  FormNotFoundError,
  InvalidRequestError,
  LocationNotFoundError,
  MessageNotFoundError,
  MonitorNotFoundError,
  ServiceUnavailableError,
  SessionBusyError,
  SessionNotFoundError,
  SkillNotFoundError,
} from "@opencode/protocol/errors"
import { AbsolutePath } from "@opencode/core/schema"
import { locationErrors } from "../location"
import { failedMessageDecode, failedSnapshot, missingMessage, missingSession } from "./session-error"

import { activeSessions, listSessions } from "../session-read"

function unavailableImport(error: SessionImport.UnavailableError) {
  return new InvalidRequestError({ message: error.message, kind: "import-source-unavailable", field: "source" })
}

function missingForm(id: Form.ID) {
  return new FormNotFoundError({ id, message: `Form not found: ${id}` })
}

export const SessionHandler = HttpApiBuilder.group(Api, "server.session", (handlers) =>
  Effect.gen(function* () {
    const artifacts = SessionArtifacts.createStore()
    const session = yield* Session.Service
    const execution = yield* SessionExecution.Service
    const store = yield* SessionStore.Service
    const instances = yield* Instance.Service
    const requireOwner = Effect.fn("session.requireOwner")(function* (sessionID: Session.ID) {
      if (yield* store.executionOwnedElsewhere(sessionID))
        return yield* new SessionBusyError({
          sessionID,
          message: "This session is executing on another server. Connect to that server to control it.",
        })
    })
    const bus = yield* Bus.Service
    const goals = yield* SessionGoal.Service
    const budgets = yield* SessionBudget.Service
    const intelligence = yield* Intelligence.Service
    const transfer = yield* SessionTransfer.Service
    const imports = yield* SessionImport.Service
    const sharing = yield* SessionShare.Service
    const requireOwnedForm = Effect.fnUntraced(function* (sessionID: Form.Info["sessionID"], formID: Form.ID) {
      const form = yield* Form.Service
      const info = yield* form.get(formID).pipe(Effect.catchTag("Form.NotFoundError", () => missingForm(formID)))
      if (info.sessionID !== sessionID) return yield* missingForm(formID)
      return { form, info }
    })
    const busySession = (error: Session.BusyError) =>
      new SessionBusyError({
        sessionID: error.sessionID,
        message: error.reason ?? `Session is busy: ${error.sessionID}`,
      })
    const designError = (designID: string) => (error: { code: string; message: string }) =>
      error.code === "not-found"
        ? new DesignNotFoundError({ designID, message: error.message })
        : new InvalidRequestError({ message: error.message })
    const pendingMutation = (effect: ReturnType<typeof session.cancelInbox>, conflict: string) =>
      effect.pipe(
        Effect.catchTag("Session.NotFoundError", missingSession),
        Effect.catchTag(
          "Session.InboxConflictError",
          (error) => new ConflictError({ resource: error.inboxID, message: `${conflict}: ${error.inboxID}` }),
        ),
        Effect.as(HttpApiSchema.NoContent.make()),
      )

    return handlers
      .handle("session.archive", (ctx) =>
        session
          .archive({
            sessionID: ctx.params.sessionID,
            archived: ctx.payload.archived,
            force: ctx.payload.force,
          })
          .pipe(
            Effect.catchTag("Session.NotFoundError", missingSession),
            Effect.catchTag("Session.BusyError", busySession),
            Effect.as(HttpApiSchema.NoContent.make()),
          ),
      )
      .handle(
        "session.observation",
        Effect.fn(function* (ctx) {
          const data = yield* store.observation(ctx.params.sessionID, ctx.query.messageID)
          if (!data)
            return yield* new SessionNotFoundError({ sessionID: ctx.params.sessionID, message: "Session not found" })
          if (data.execution !== "running") return { data: { ...data, waiting: false } }
          if (!(yield* execution.isActive(ctx.params.sessionID))) return { data: { ...data, waiting: null } }
          const info = yield* session
            .get(ctx.params.sessionID)
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const waiting = yield* Effect.gen(function* () {
            const permission = yield* Permission.Service
            const form = yield* Form.Service
            const requests = yield* permission.forSession(ctx.params.sessionID)
            const forms = yield* form.list({ sessionID: ctx.params.sessionID })
            return requests.length > 0 || forms.length > 0
          }).pipe(instances.provide(info), locationErrors)
          return { data: { ...data, waiting } }
        }),
      )
      .handle("session.design.conversations", (ctx) =>
        DesignConversations.list(ctx.query.directory).pipe(
          Effect.mapError((error) => new InvalidRequestError({ message: error.message })),
        ),
      )
      .handle(
        "session.design.feed",
        Effect.fn(function* (ctx) {
          const info = yield* session
            .get(ctx.params.sessionID)
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const active = yield* session.active
          const at = Date.now()
          const initial: Design.FeedEvent[] = [
            { type: "agent", seq: 0, at, agent: info.agent ?? "" },
            { type: "state", seq: 0, at, state: active.has(ctx.params.sessionID) ? "working" : "idle" },
          ]
          return Stream.make(...initial).pipe(
            Stream.concat(DesignFeed.stream(session, bus, ctx.params.sessionID).pipe(Stream.orDie)),
          )
        }),
      )
      .handle(
        "session.list",
        Effect.fn(function* (ctx) {
          return yield* listSessions(session, ctx.query)
        }),
      )
      .handle(
        "session.stats",
        Effect.fn(function* (ctx) {
          const timezone = ctx.query.timezone ?? "UTC"
          yield* Effect.try({
            try: () => new Intl.DateTimeFormat("en-US", { timeZone: timezone }),
            catch: () => new InvalidRequestError({ message: `Invalid time zone: ${timezone}` }),
          })
          return {
            data: yield* SessionStats.get({
              from: ctx.query.from,
              to: ctx.query.to,
              projectID: ctx.query.project,
              worktree: ctx.query.worktree,
              scopeDirectory: ctx.query.scopeDirectory,
              timezone,
              tools: ctx.query.tools,
              series: ctx.query.series,
            }).pipe(
              Effect.mapError(() => new InvalidRequestError({ message: "Stats range must end after it starts" })),
            ),
          }
        }),
      )
      .handle(
        "session.modelSessions",
        (ctx) => SessionStats.modelSessions(ctx.query),
      )
      .handle(
        "session.usage.backfill",
        Effect.fn(function* () {
          const usage = yield* SessionUsageMirror.Service
          return {
            data: yield* usage
              .backfill()
              .pipe(
                Effect.mapError(
                  (error) => new ServiceUnavailableError({ message: error.message, service: "usage sidecar" }),
                ),
              ),
          }
        }),
      )
      .handle(
        "session.create",
        Effect.fn(function* (ctx) {
          const requestedSurface = ctx.request.headers[ClientPresence.SURFACE_HEADER]
          const surface = Schema.is(ClientPresence.Surface)(requestedSurface) ? requestedSurface : "api"
          return {
            data: yield* session
              .create({
                id: ctx.payload.id,
                title: ctx.payload.title,
                agent: ctx.payload.agent,
                model: ctx.payload.model,
                metadata: {
                  ...ctx.payload.metadata,
                  [SessionOrigin.MetadataKey]: SessionOrigin.Info.make({
                    surface,
                    ...(ctx.request.headers[ClientPresence.CLIENT_ID_HEADER]
                      ? { clientID: ctx.request.headers[ClientPresence.CLIENT_ID_HEADER] }
                      : {}),
                    ...(ctx.request.headers[ClientPresence.VERSION_HEADER]
                      ? { version: ctx.request.headers[ClientPresence.VERSION_HEADER] }
                      : {}),
                    createdAt: Date.now(),
                  }),
                },
                permissions: ctx.payload.permissions,
                ...(ctx.payload.parentID === undefined
                  ? { location: ctx.payload.location ?? { directory: AbsolutePath.make(process.cwd()) } }
                  : { parentID: ctx.payload.parentID }),
              })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.BusyError", busySession),
              ),
          }
        }),
      )
      .handle(
        "session.import",
        Effect.fn(function* (ctx) {
          return {
            data: yield* transfer
              .import({
                data: { info: ctx.payload.info, messages: ctx.payload.messages },
                location: ctx.payload.location ?? { directory: AbsolutePath.make(process.cwd()) },
              })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag(
                  "SessionTransfer.ImportConflictError",
                  (error) =>
                    new ConflictError({
                      message: `Session already exists: ${error.sessionID}`,
                      resource: error.sessionID,
                    }),
                ),
              ),
          }
        }),
      )
      .handle(
        "session.foreign.sources",
        Effect.fn(function* () {
          return { data: yield* imports.sources() }
        }),
      )
      .handle(
        "session.foreign.list",
        Effect.fn(function* (ctx) {
          return {
            data: yield* imports
              .list(ctx.query.source, { directory: ctx.query.directory, limit: ctx.query.limit })
              .pipe(Effect.catchTag("SessionImport.UnavailableError", unavailableImport)),
          }
        }),
      )
      .handle(
        "session.foreign.import",
        Effect.fn(function* (ctx) {
          return {
            data: yield* imports.import(ctx.payload.source, ctx.payload.ref, { location: ctx.payload.location }).pipe(
              Effect.catchTag("SessionImport.UnavailableError", unavailableImport),
              Effect.catchTag(
                "SessionImport.NotFoundError",
                (error) =>
                  new SessionNotFoundError({
                    sessionID: error.ref,
                    message: `Session not found in ${error.source}: ${error.ref}`,
                  }),
              ),
              Effect.catchTag(
                "SessionImport.AlreadyImportedError",
                (error) =>
                  new ConflictError({
                    message: `Session already imported: ${error.sessionID}`,
                    resource: error.sessionID,
                  }),
              ),
              Effect.catchTag(
                "SessionImport.DirectoryNotFoundError",
                (error) =>
                  new LocationNotFoundError({
                    location: { directory: AbsolutePath.make(error.directory) },
                    message: `The session's directory no longer exists: ${error.directory || "(none recorded)"}. Pass a location to import it elsewhere.`,
                  }),
              ),
            ),
          }
        }),
      )
      .handle(
        "session.export",
        Effect.fn(function* (ctx) {
          return {
            data: yield* transfer
              .export({ sessionID: ctx.params.sessionID, sanitize: ctx.query.sanitize })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.MessageDecodeError", failedMessageDecode),
              ),
          }
        }),
      )
      .handle(
        "session.active",
        Effect.fn(function* () {
          return yield* activeSessions(session)
        }),
      )
      .handle(
        "session.get",
        Effect.fn(function* (ctx) {
          return {
            data: yield* session
              .get(ctx.params.sessionID)
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession)),
          }
        }),
      )
      .handle(
        "session.share",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return {
            data: yield* sharing
              .create(ctx.params.sessionID)
              .pipe(Effect.mapError((error) => new ServiceUnavailableError({ message: error.message }))),
          }
        }),
      )
      .handle(
        "session.unshare",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return {
            data: yield* sharing
              .remove(ctx.params.sessionID)
              .pipe(Effect.mapError((error) => new ServiceUnavailableError({ message: error.message }))),
          }
        }),
      )
      .handle(
        "session.rebindShare",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return {
            data: yield* sharing
              .rebind(ctx.params.sessionID, ctx.payload.credentialID, ctx.payload.orgID)
              .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message }))),
          }
        }),
      )
      .handle(
        "session.artifact.list",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return {
            data: yield* Effect.tryPromise({
              try: () => artifacts.list(ctx.params.sessionID),
              catch: (error) => new InvalidRequestError({ message: String(error) }),
            }),
          }
        }),
      )
      .handle(
        "session.artifact.publish",
        Effect.fn(function* (ctx) {
          const owner = yield* session
            .get(ctx.params.sessionID)
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return {
            data: yield* Effect.tryPromise({
              try: () =>
                artifacts.publish({
                  ...ctx.payload,
                  sessionID: ctx.params.sessionID,
                  directory: owner.location.directory,
                }),
              catch: (error) =>
                error instanceof SessionArtifacts.Error && error.code === "conflict"
                  ? new ConflictError({ message: error.message, resource: ctx.payload.id })
                  : new InvalidRequestError({
                      message: error instanceof globalThis.Error ? error.message : String(error),
                    }),
            }),
          }
        }),
      )
      .handle(
        "session.artifact.content",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const bytes = yield* Effect.tryPromise({
            try: () =>
              artifacts.content(ctx.params.sessionID, ctx.params.artifactID, ctx.params.revisionID, ctx.query.file),
            catch: (error) =>
              new InvalidRequestError({ message: error instanceof globalThis.Error ? error.message : String(error) }),
          })
          return { data: Buffer.from(bytes).toString("base64") }
        }),
      )
      .handle(
        "session.monitor.list",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const monitors = yield* MonitorRuntime.Service
          return { data: (yield* monitors.list(ctx.params.sessionID)).map((info) => Monitor.bounded(info)) }
        }),
      )
      .handle(
        "session.monitor.get",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const monitors = yield* MonitorRuntime.Service
          const info = yield* monitors.get(ctx.params.sessionID, ctx.params.monitorID)
          if (!info)
            return yield* new MonitorNotFoundError({
              monitorID: ctx.params.monitorID,
              message: "Monitor not found in this session",
            })
          return { data: Monitor.bounded(info) }
        }),
      )
      .handle(
        "session.monitor.cancel",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const monitors = yield* MonitorRuntime.Service
          const info = yield* monitors.cancel(ctx.params.sessionID, ctx.params.monitorID)
          if (!info)
            return yield* new MonitorNotFoundError({
              monitorID: ctx.params.monitorID,
              message: "Monitor not found in this session",
            })
          return { data: Monitor.bounded(info) }
        }),
      )
      .handle(
        "session.executionGraph",
        Effect.fn(function* (ctx) {
          const graph = yield* SessionExecutionGraph.Service
          const data = yield* graph.snapshot(ctx.params.sessionID, { shellLimit: ctx.query.shellLimit })
          if (!data)
            return yield* new SessionNotFoundError({
              sessionID: ctx.params.sessionID,
              message: `Session not found: ${ctx.params.sessionID}`,
            })
          return { data }
        }),
      )
      .handle(
        "session.todo.list",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const todos = yield* SessionTodoStore.Service
          return { data: yield* todos.get(ctx.params.sessionID) }
        }),
      )
      .handle(
        "session.todo.graph",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const todos = yield* SessionTodoStore.Service
          const assignments = yield* SessionTaskAssignments.Service
          const tasks = yield* todos.get(ctx.params.sessionID)
          const snapshot = yield* assignments.inspect(ctx.params.sessionID, tasks)
          return {
            data: {
              sessionID: ctx.params.sessionID,
              tasks,
              nodes: SessionTaskGraph.snapshot(tasks),
              assignments: snapshot.assignments,
              context: snapshot.context,
            },
          }
        }),
      )
      .handle(
        "session.todo.reconcile",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const reconciliation = yield* SessionTaskReconciliation.Service
          const report = yield* reconciliation.inspect(ctx.params.sessionID, ctx.params.taskID, ctx.query.revision).pipe(
            Effect.catchTag(
              "SessionTodo.Error",
              (error) => new InvalidRequestError({ message: error.message, field: "taskID" }),
            ),
            Effect.catchTag("Session.MessageDecodeError", failedMessageDecode),
          )
          return { data: report.external ? { ...report, external: { ...report.external, responseArchive: true } } : report }
        }),
      )
      .handle(
        "session.todo.prepareIntegration",
        Effect.fn(function* (ctx) {
          const parent = yield* session
            .get(ctx.params.sessionID)
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const integration = yield* TaskIntegration.Service
          const prepared = yield* integration.prepare(parent, ctx.params.taskID, ctx.payload).pipe(
            Effect.catchTag(
              "SessionTodo.Error",
              (error) => new InvalidRequestError({ message: error.message, field: "taskID" }),
            ),
            Effect.catchTag("Session.MessageDecodeError", failedMessageDecode),
          )
          if (prepared.candidate.status === "ready") {
            const todos = yield* SessionTodoStore.Service
            yield* bus.publish(SessionTodo.Event.Updated, { sessionID: parent.id, todos: yield* todos.get(parent.id) })
          }
          return { data: prepared }
        }),
      )
      .handle(
        "session.todo.applyIntegration",
        Effect.fn(function* (ctx) {
          const parent = yield* session
            .get(ctx.params.sessionID)
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          const integration = yield* TaskIntegration.Service
          const applied = yield* integration.apply(parent, ctx.params.taskID, ctx.payload).pipe(
            Effect.catchTag(
              "SessionTodo.Error",
              (error) => new InvalidRequestError({ message: error.message, field: "taskID" }),
            ),
            Effect.catchTag("Session.MessageDecodeError", failedMessageDecode),
          )
          const todos = yield* SessionTodoStore.Service
          yield* bus.publish(SessionTodo.Event.Updated, { sessionID: parent.id, todos: yield* todos.get(parent.id) })
          return { data: applied }
        }),
      )
      .handle(
        "session.goal.get",
        Effect.fn(function* (ctx) {
          return {
            data: yield* goals
              .get(ctx.params.sessionID)
              .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message }))),
          }
        }),
      )
      .handle(
        "session.goal.start",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          const goal = yield* goals
            .start(ctx.params.sessionID, ctx.payload)
            .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message })))
          if (ctx.payload.agent)
            yield* session.switchAgent({ sessionID: ctx.params.sessionID, agent: ctx.payload.agent }).pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Tool.Error", (error) =>
                Effect.fail(new InvalidRequestError({ message: `Could not prepare Build worktree: ${error.message}` })),
              ),
            )
          if (ctx.payload.model)
            yield* session
              .switchModel({ sessionID: ctx.params.sessionID, model: ctx.payload.model })
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          yield* session
            .synthetic({
              sessionID: ctx.params.sessionID,
              text: `Start working on goal ${goal.id}: ${goal.objective}`,
              description: "Goal started",
              metadata: { source: "goal", goalID: goal.id },
            })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
              Effect.catchTag(
                "Session.SyntheticConflictError",
                (error) => new InvalidRequestError({ message: error.message }),
              ),
            )
          return { data: goal }
        }),
      )
      .handle(
        "session.goal.control",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          const previous = yield* goals
            .get(ctx.params.sessionID)
            .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message })))
          const goal = yield* goals
            .control(ctx.params.sessionID, ctx.payload)
            .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message })))
          if (
            previous &&
            (previous.status === "active" || previous.status === "waiting") &&
            (ctx.payload.action === "pause" || ctx.payload.action === "drop")
          )
            yield* session.interrupt(ctx.params.sessionID)
          if (goal?.status === "active" && previous?.status !== "active" && ctx.payload.action === "resume")
            yield* session
              .synthetic({
                sessionID: ctx.params.sessionID,
                text: `Resume working on goal ${goal.id}: ${goal.objective}`,
                description: "Goal resumed",
                metadata: { source: "goal", goalID: goal.id },
              })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.BusyError", busySession),
                Effect.catchTag(
                  "Session.SyntheticConflictError",
                  (error) => new InvalidRequestError({ message: error.message }),
                ),
              )
          return {
            data: goal,
          }
        }),
      )
      .handle(
        "session.goal.command",
        Effect.fn(function* (ctx) {
          const goal = yield* goals
            .get(ctx.params.sessionID)
            .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message })))
          return {
            data: yield* IntelligenceGoalCommand.resolve({
              text: ctx.payload.text,
              status: goal?.status,
              classify: intelligence.evaluate(
                IntelligenceGoalCommand.evaluation({
                  sessionID: ctx.params.sessionID,
                  text: ctx.payload.text,
                  goal: goal ?? undefined,
                }),
              ),
            }),
          }
        }),
      )
      .handle(
        "session.budget.get",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return { data: yield* budgets.view(ctx.params.sessionID) }
        }),
      )
      .handle(
        "session.budget.update",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return { data: yield* budgets.set(ctx.params.sessionID, ctx.payload) }
        }),
      )
      .handle(
        "session.design.list",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .list(ctx.params.sessionID)
              .pipe(Effect.mapError((error) => new InvalidRequestError({ message: error.message }))),
          }
        }),
      )
      .handle(
        "session.design.create",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs.create(ctx.params.sessionID, ctx.payload).pipe(
              Effect.mapError((error) =>
                error.code === "not-found"
                  ? new SessionNotFoundError({
                      sessionID: ctx.params.sessionID,
                      message: error.message,
                    })
                  : new InvalidRequestError({ message: error.message }),
              ),
            ),
          }
        }),
      )
      .handle(
        "session.design.get",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .get(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.update",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .update(ctx.params.sessionID, ctx.params.designID, ctx.payload)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.refresh",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .refresh(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.approve",
        Effect.fn(function* (ctx) {
          return {
            data: yield* DesignHandoff.approve(ctx.params.sessionID, ctx.params.designID, ctx.payload).pipe(
              Effect.mapError((error) =>
                error instanceof Design.Error
                  ? designError(ctx.params.designID)(error)
                  : new InvalidRequestError({ message: error.message }),
              ),
            ),
          }
        }),
      )
      .handle(
        "session.design.reopen",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .reopen(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.jobs",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .jobs(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.revisions",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .revisions(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.revision",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .revision(ctx.params.sessionID, ctx.params.designID, ctx.params.revisionID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.feedback",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .feedback(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.design.assets",
        Effect.fn(function* (ctx) {
          const designs = yield* DesignStore.Service
          return {
            data: yield* designs
              .assets(ctx.params.sessionID, ctx.params.designID)
              .pipe(Effect.mapError(designError(ctx.params.designID))),
          }
        }),
      )
      .handle(
        "session.view",
        Effect.fn(function* (ctx) {
          yield* session
            .view({ sessionID: ctx.params.sessionID, idle: DateTime.toEpochMillis(ctx.payload.idle) })
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.remove",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* session.remove(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.environment",
        Effect.fn(function* (ctx) {
          yield* session
            .environment({ sessionID: ctx.params.sessionID, variables: ctx.payload.variables })
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.fork",
        Effect.fn(function* (ctx) {
          return {
            data: yield* session.fork({ sessionID: ctx.params.sessionID, before: ctx.payload.before }).pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.MessageNotFoundError", missingMessage),
              Effect.catchTag(
                "Session.ForkEmptyError",
                (error) => new InvalidRequestError({ message: error.message, kind: "empty_session" }),
              ),
            ),
          }
        }),
      )
      .handle(
        "session.switchAgent",
        Effect.fn(function* (ctx) {
          yield* session.switchAgent({ sessionID: ctx.params.sessionID, agent: ctx.payload.agent }).pipe(
            Effect.catchTag("Session.NotFoundError", missingSession),
            Effect.catchTag("Tool.Error", (error) =>
              Effect.fail(new InvalidRequestError({ message: `Could not prepare Build worktree: ${error.message}` })),
            ),
          )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.switchModel",
        Effect.fn(function* (ctx) {
          yield* session
            .switchModel({ sessionID: ctx.params.sessionID, model: ctx.payload.model })
            .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.update",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          if (ctx.payload.title !== undefined) {
            if (ctx.payload.title) {
              yield* session
                .rename({ sessionID: ctx.params.sessionID, title: ctx.payload.title })
                .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
            } else {
              const title = yield* SessionTitle.Service
              yield* title.generate(ctx.params.sessionID)
            }
          }
          if (ctx.payload.threadGroup !== undefined || ctx.payload.metadata !== undefined) {
            const current = yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
            const metadata = { ...(ctx.payload.metadata ?? current.metadata) }
            const name = ctx.payload.threadGroup?.trim()
            if (name) metadata["redcode.threadGroup"] = name
            if (name === "") delete metadata["redcode.threadGroup"]
            yield* session
              .setMetadata({ sessionID: ctx.params.sessionID, metadata })
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          }
          if (ctx.payload.permissions !== undefined)
            yield* session
              .setPermissions({ sessionID: ctx.params.sessionID, permissions: ctx.payload.permissions })
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.move",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* session
            .move({
              sessionID: ctx.params.sessionID,
              directory: ctx.payload.directory,
              delivery: ctx.payload.delivery,
            })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.DestinationNotFoundError", (error) =>
                Effect.fail(new InvalidRequestError({ message: `Directory does not exist: ${error.directory}` })),
              ),
              Effect.catchTag("Session.DestinationNotDirectoryError", (error) =>
                Effect.fail(new InvalidRequestError({ message: `Not a directory: ${error.directory}` })),
              ),
              Effect.catchTag("Session.DestinationUnavailableError", (error) =>
                Effect.fail(new InvalidRequestError({ message: `Directory is unavailable: ${error.directory}` })),
              ),
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.prompt",
        Effect.fn(function* (ctx) {
          if (ctx.payload.resume !== false) yield* requireOwner(ctx.params.sessionID)
          return {
            data: yield* session
              .prompt({
                sessionID: ctx.params.sessionID,
                id: ctx.payload.id,
                text: ctx.payload.text,
                files: ctx.payload.files,
                agents: ctx.payload.agents,
                skills: ctx.payload.skills,
                metadata: ctx.payload.metadata,
                delivery: ctx.payload.delivery,
                resume: ctx.payload.resume,
              })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.BusyError", busySession),
                Effect.catchTag("Session.PromptConflictError", (error) =>
                  Effect.fail(
                    new ConflictError({
                      message: `Prompt message ID conflicts with an existing durable record: ${error.messageID}`,
                      resource: error.messageID,
                    }),
                  ),
                ),
                Effect.catchTag(
                  "Hook.BlockedError",
                  (error) => new InvalidRequestError({ message: error.reason, field: "text" }),
                ),
                Effect.catchTag("Session.AttachmentError", (error) =>
                  Effect.fail(new InvalidRequestError({ message: error.message, field: "files" })),
                ),
                Effect.catchTag("Session.SkillNotFoundError", (error) =>
                  Effect.fail(new InvalidRequestError({ message: `Skill not found: ${error.skill}`, field: "skills" })),
                ),
                Effect.catchTag("Tool.Error", (error) =>
                  Effect.fail(
                    new InvalidRequestError({ message: `Could not prepare Build worktree: ${error.message}` }),
                  ),
                ),
                locationErrors,
              ),
          }
        }),
      )
      .handle(
        "session.command",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* session
            .command({
              sessionID: ctx.params.sessionID,
              command: ctx.payload.name,
              text: ctx.payload.text,
              files: ctx.payload.files,
              agents: ctx.payload.agents,
              skills: ctx.payload.skills,
              metadata: ctx.payload.metadata,
              delivery: ctx.payload.delivery,
            })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
              Effect.catchTag("Command.NotFoundError", (error) =>
                Effect.fail(
                  new CommandNotFoundError({
                    command: error.command,
                    message: error.message,
                  }),
                ),
              ),
              Effect.catchTag("Command.ExecutionError", (error) =>
                Effect.fail(
                  new CommandExecutionError({
                    command: error.command,
                    message: error.message,
                  }),
                ),
              ),
              locationErrors,
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.skill",
        Effect.fn(function* (ctx) {
          yield* session
            .skill({
              sessionID: ctx.params.sessionID,
              skill: ctx.payload.id,
              resume: ctx.payload.resume,
            })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
              Effect.catchTag("Session.SkillNotFoundError", (error) =>
                Effect.fail(new SkillNotFoundError({ skill: error.skill, message: `Skill not found: ${error.skill}` })),
              ),
              locationErrors,
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.synthetic",
        Effect.fn(function* (ctx) {
          if (ctx.payload.resume !== false) yield* requireOwner(ctx.params.sessionID)
          const data = yield* session
            .synthetic({
              id: ctx.payload.id,
              sessionID: ctx.params.sessionID,
              text: ctx.payload.text,
              description: ctx.payload.description,
              metadata: ctx.payload.metadata,
              delivery: ctx.payload.delivery,
              resume: ctx.payload.resume,
            })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
              Effect.catchTag("Session.SyntheticConflictError", (error) =>
                Effect.fail(
                  new ConflictError({
                    message: `Synthetic input ID conflicts with an existing durable record: ${error.inputID}`,
                    resource: error.inputID,
                  }),
                ),
              ),
            )
          return { data }
        }),
      )
      .handle(
        "session.shell",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* session
            .shell({ sessionID: ctx.params.sessionID, id: ctx.payload.id, command: ctx.payload.command })
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.compact",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          return {
            data: yield* session
              .compact({
                sessionID: ctx.params.sessionID,
                id: ctx.payload.id,
                delivery: ctx.payload.delivery,
                focus: ctx.payload.focus,
              })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.BusyError", busySession),
                Effect.catchTag("Session.CompactionConflictError", (error) =>
                  Effect.fail(
                    new ConflictError({
                      message: `Compaction input ID conflicts with an existing durable record: ${error.inputID}`,
                      resource: error.inputID,
                    }),
                  ),
                ),
              ),
          }
        }),
      )
      .handle(
        "session.wait",
        Effect.fn(function* (ctx) {
          yield* session.wait(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.revert.stage",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* Effect.log("session.revert.stage", {
            sessionID: ctx.params.sessionID,
            messageID: ctx.payload.messageID,
            files: ctx.payload.files,
          })
          return {
            data: yield* session.revert
              .stage({ ...ctx.params, ...ctx.payload })
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.MessageNotFoundError", missingMessage),
                Effect.catchTag("Session.BusyError", busySession),
                Effect.catchTag("Snapshot.Error", failedSnapshot("stage session revert", ctx.params.sessionID)),
                locationErrors,
              ),
          }
        }),
      )
      .handle(
        "session.revert.clear",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* Effect.log("session.revert.clear", { sessionID: ctx.params.sessionID })
          yield* session.revert
            .clear(ctx.params.sessionID)
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
              Effect.catchTag("Snapshot.Error", failedSnapshot("clear session revert", ctx.params.sessionID)),
              locationErrors,
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.revert.commit",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* Effect.log("session.revert.commit", { sessionID: ctx.params.sessionID })
          yield* session.revert
            .commit(ctx.params.sessionID)
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.context",
        Effect.fn(function* (ctx) {
          return {
            data: yield* session
              .context(ctx.params.sessionID)
              .pipe(
                Effect.catchTag("Session.NotFoundError", missingSession),
                Effect.catchTag("Session.MessageDecodeError", failedMessageDecode),
              ),
          }
        }),
      )
      .handle(
        "session.diff",
        Effect.fn(function* (ctx) {
          return {
            data: yield* session.diff({ sessionID: ctx.params.sessionID, ...ctx.query }).pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.MessageNotFoundError", missingMessage),
              Effect.catchTag(
                "Session.TurnRangeError",
                (error) => new InvalidRequestError({ message: error.message, field: error.field }),
              ),
              Effect.catchTag("Snapshot.Error", failedSnapshot("diff session turn", ctx.params.sessionID)),
              locationErrors,
            ),
          }
        }),
      )
      .handle(
        "session.inbox.list",
        Effect.fn(function* (ctx) {
          return {
            data: yield* session
              .inbox(ctx.params.sessionID)
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession)),
          }
        }),
      )
      .handle(
        "session.inbox.cancel",
        Effect.fn(function* (ctx) {
          yield* session.cancelInbox({ sessionID: ctx.params.sessionID, inboxID: ctx.params.inboxID }).pipe(
            Effect.catchTag("Session.NotFoundError", missingSession),
            Effect.catchTag("Session.InboxConflictError", () => Effect.void),
          )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.inbox.update",
        Effect.fn(function* (ctx) {
          return yield* pendingMutation(
            ctx.payload.delivery === "steer"
              ? session.steerInbox({ sessionID: ctx.params.sessionID, inboxID: ctx.params.inboxID })
              : session.queueInbox({ sessionID: ctx.params.sessionID, inboxID: ctx.params.inboxID }),
            `Pending input cannot change to ${ctx.payload.delivery}`,
          )
        }),
      )
      .handle(
        "session.instructions.entry.list",
        Effect.fn(function* (ctx) {
          const instructions = yield* InstructionEntry.Service
          return { data: yield* instructions.list(ctx.params.sessionID) }
        }),
      )
      .handle(
        "session.instructions.entry.put",
        Effect.fn(function* (ctx) {
          const instructions = yield* InstructionEntry.Service
          yield* instructions.put({ sessionID: ctx.params.sessionID, key: ctx.params.key, value: ctx.payload.value })
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.instructions.entry.remove",
        Effect.fn(function* (ctx) {
          const instructions = yield* InstructionEntry.Service
          yield* instructions.remove({ sessionID: ctx.params.sessionID, key: ctx.params.key })
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.generate",
        Effect.fn(function* (ctx) {
          const text = yield* session
            .generate({ sessionID: ctx.params.sessionID, prompt: ctx.payload.prompt })
            .pipe(
              Effect.mapError((error) =>
                error._tag === "Session.NotFoundError"
                  ? missingSession(error)
                  : new ServiceUnavailableError({ message: error.message, service: "session generation" }),
              ),
            )
          return { data: { text } }
        }),
      )
      .handle(
        "session.log",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          return session
            .log({ sessionID: ctx.params.sessionID, after: ctx.query.after, follow: ctx.query.follow })
            .pipe(Stream.orDie)
        }),
      )
      .handle(
        "session.wake",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          yield* execution.wake(ctx.params.sessionID)
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.interrupt",
        Effect.fn(function* (ctx) {
          yield* requireOwner(ctx.params.sessionID)
          return { interrupted: yield* session.interrupt(ctx.params.sessionID, { resume: ctx.query.resume }) }
        }),
      )
      .handle(
        "session.background",
        Effect.fn(function* (ctx) {
          yield* session
            .background(ctx.params.sessionID)
            .pipe(
              Effect.catchTag("Session.NotFoundError", missingSession),
              Effect.catchTag("Session.BusyError", busySession),
            )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.message",
        Effect.fn(function* (ctx) {
          yield* session.get(ctx.params.sessionID).pipe(Effect.catchTag("Session.NotFoundError", missingSession))
          if (wantsMediaRefs(ctx.request)) {
            const message = yield* session
              .messageWithRefs(ctx.params)
              .pipe(Effect.catchTag("Session.NotFoundError", missingSession))
            if (message)
              return yield* HttpServerResponse.schemaJson(SessionMediaMessageResponse)({ data: message }).pipe(
                Effect.orDie,
              )
          } else {
            const message = yield* session.message(ctx.params)
            if (message) return { data: message }
          }
          return yield* new MessageNotFoundError({
            sessionID: ctx.params.sessionID,
            messageID: ctx.params.messageID,
            message: `Message not found: ${ctx.params.messageID}`,
          })
        }),
      )
      .handle(
        "session.form.list",
        Effect.fn(function* (ctx) {
          const form = yield* Form.Service
          return { data: yield* form.list({ sessionID: ctx.params.sessionID }) }
        }),
      )
      .handle(
        "session.form.create",
        Effect.fn(function* (ctx) {
          const form = yield* Form.Service
          const created = yield* form
            .create({
              id: ctx.payload.id,
              sessionID: ctx.params.sessionID,
              title: ctx.payload.title,
              metadata: ctx.payload.metadata,
              fields: ctx.payload.fields,
            })
            .pipe(
              Effect.catchTags({
                "Form.AlreadyExistsError": (error) => new ConflictError({ resource: error.id, message: error.message }),
                "Form.InvalidFormError": (error) =>
                  new InvalidRequestError({ message: error.message, field: "fields" }),
              }),
            )
          return { data: created }
        }),
      )
      .handle(
        "session.form.get",
        Effect.fn(function* (ctx) {
          const owned = yield* requireOwnedForm(ctx.params.sessionID, ctx.params.formID)
          const state = yield* owned.form
            .state(ctx.params.formID)
            .pipe(Effect.catchTag("Form.NotFoundError", () => missingForm(ctx.params.formID)))
          return { data: { ...owned.info, state } }
        }),
      )
      .handle(
        "session.form.reply",
        Effect.fn(function* (ctx) {
          const owned = yield* requireOwnedForm(ctx.params.sessionID, ctx.params.formID)
          yield* owned.form.reply({ id: ctx.params.formID, answer: ctx.payload.answer }).pipe(
            Effect.catchTags({
              "Form.AlreadySettledError": (error) =>
                new FormAlreadySettledError({ id: error.id, message: error.message }),
              "Form.InvalidAnswerError": (error) =>
                new FormInvalidAnswerError({ id: error.id, message: error.message }),
              "Form.NotFoundError": () => missingForm(ctx.params.formID),
            }),
          )
          return HttpApiSchema.NoContent.make()
        }),
      )
      .handle(
        "session.form.cancel",
        Effect.fn(function* (ctx) {
          const owned = yield* requireOwnedForm(ctx.params.sessionID, ctx.params.formID)
          yield* owned.form.cancel(ctx.params.formID, { message: ctx.query.message }).pipe(
            Effect.catchTags({
              "Form.AlreadySettledError": (error) =>
                new FormAlreadySettledError({ id: error.id, message: error.message }),
              "Form.NotFoundError": () => missingForm(ctx.params.formID),
            }),
          )
          return HttpApiSchema.NoContent.make()
        }),
      )
  }),
)
