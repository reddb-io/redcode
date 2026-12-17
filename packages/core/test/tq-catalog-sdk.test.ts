import { expect } from "bun:test"
import { Database } from "@opencode/core/database/database"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Image } from "@opencode/core/image"
import { Location } from "@opencode/core/location"
import { SdkPlugins } from "@opencode/core/plugin/sdk"
import { ProjectTable } from "@opencode/core/project/sql"
import { Session } from "@opencode/core/session"
import { TodoTable } from "@opencode/core/session/redcode.sql"
import { SessionTable } from "@opencode/core/session/sql"
import { SessionTodoStore } from "@opencode/core/session/todo-store"
import { Tool } from "@opencode/core/tool"
import { install, name, sessionName } from "@opencode/core/tool/plugin/tq-catalog"
import { Project } from "@opencode/schema/project"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Global } from "@opencode/util/global"
import { Effect } from "effect"
import { tempGlobalLayer } from "./fixture/global"
import { tempLocationLayer } from "./fixture/location"
import { offlineModels } from "./fixture/models"
import { testEffect } from "./lib/effect"
import { imagePassthrough } from "./lib/image"
import { executeTool, registerToolPlugin, toolIdentity } from "./lib/tool"
import { host } from "./plugin/host"

const test = testEffect(
  AppNodeBuilder.build(
    LayerNode.group([Tool.node, Database.node, Location.node, SessionTodoStore.node, SdkPlugins.node]),
    [
      Global.node.replace(tempGlobalLayer),
      Location.node.replace(tempLocationLayer),
      Image.node.replace(imagePassthrough),
      offlineModels,
    ],
  ),
)

test.live(
  "SDK installation reads the current session store on every execution",
  () =>
    Effect.gen(function* () {
      const database = yield* Database.Service
      const location = yield* Location.Service
      const sdk = yield* SdkPlugins.Service
      const registry = yield* Tool.Service
      const project = Project.ID.make("tq-store")
      const sessionID = Session.ID.make("ses_tq_store")
      const other = Session.ID.make("ses_tq_other")
      yield* database.db.insert(ProjectTable).values({ id: project, worktree: location.directory, sandboxes: [] }).run()
      yield* database.db
        .insert(SessionTable)
        .values(
          [sessionID, other].map((id) => ({
            id,
            project_id: project,
            directory: location.directory,
            slug: id,
            agent: "build",
            version: "test",
          })),
        )
        .run()
      const add = (id: Session.ID, position: number, phase: "build" | "design") =>
        database.db
          .insert(TodoTable)
          .values({
            session_id: id,
            position,
            task_id: "task_" + position,
            priority: "high",
            status: "pending",
            content: "Never exported",
            details: { phase },
          })
          .run()
      yield* add(sessionID, 0, "build")
      yield* add(sessionID, 1, "design")
      yield* add(other, 0, "build")
      const seen: string[] = []
      yield* install(() => ({
        execute: async (input) => {
          seen.push(input.wire)
          return { ok: true, value: 1, hit: false, checks: 2, invalidated: 0 }
        },
      }))
      const plugin = sdk.all().find((p) => p.id === "redcode.tool.session-tasks")
      if (!plugin) throw new Error("Missing SDK plugin")
      yield* registerToolPlugin(plugin, { permission: { ...host().permission, assert: () => Effect.void } })
      const snapshot = yield* registry.snapshot()
      expect(snapshot.definitions.filter((t) => t.name === sessionName || t.name === name).map((t) => t.name)).toEqual([
        sessionName,
      ])
      const call = () =>
        executeTool(registry, {
          ...toolIdentity,
          sessionID,
          call: { type: "tool-call", name: sessionName, id: "task-query", input: { view: "count" } },
        })
      expect((yield* call()).status).toBe("completed")
      yield* add(sessionID, 2, "build")
      expect((yield* call()).status).toBe("completed")
      const row = (id: string) => ({ id, status: "pending", priority: "high" })
      expect(seen).toEqual([
        JSON.stringify({ tasks: [row("task_0")] }),
        JSON.stringify({ tasks: [row("task_0"), row("task_2")] }),
      ])
    }),
  30_000,
)
