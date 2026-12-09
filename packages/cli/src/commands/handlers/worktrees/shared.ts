import { Effect } from "effect"
import { OpenCode } from "@opencode/client"
import { Service } from "@opencode/client/effect/service"
import { ServiceConfig } from "../../../services/service-config"

export const clientForWorktrees = Effect.fn("cli.worktrees.client")(function* () {
  const endpoint = yield* Service.ensure(yield* ServiceConfig.options())
  return OpenCode.make({ baseUrl: endpoint.url, headers: Service.headers(endpoint) })
})

export const project = Effect.fn("cli.worktrees.project")(function* () {
  const client = yield* clientForWorktrees()
  const location = yield* Effect.promise(() => client.location.get({ location: { directory: process.cwd() } }))
  return { client, projectID: location.project.id }
})
