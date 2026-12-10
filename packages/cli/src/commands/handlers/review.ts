import { AutonomousReview } from "@opencode/core/review/autonomous"
import { Automation } from "@opencode/schema/automation"
import { Service } from "@opencode/client/effect/service"
import { OpenCode } from "@opencode/client/promise"
import { Effect, Option } from "effect"
import { randomUUID } from "node:crypto"
import { Commands } from "../commands"
import { Runtime } from "../../framework/runtime"
import { ServerConnection } from "../../services/server-connection"

function parseModelRef(raw: string | undefined) {
  if (!raw) return undefined
  const idx = raw.indexOf("/")
  if (idx <= 0 || idx === raw.length - 1) return undefined
  return { providerID: raw.slice(0, idx), id: raw.slice(idx + 1) }
}

export default Runtime.handler(
  Commands.commands.review,
  Effect.fn("cli.review")(function* (input) {
    yield* Effect.scoped(
      Effect.gen(function* () {
        const server = yield* ServerConnection.resolve({
          server: Option.getOrUndefined(input.server),
          standalone: input.standalone,
        })
        const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
        const repo = Option.getOrUndefined(input.repo)
        const focus = Option.getOrUndefined(input.focus)
        const modelRaw = Option.getOrUndefined(input.model)
        const modelRef = parseModelRef(modelRaw)
        const watchMinutes = Option.getOrUndefined(input.watch)
        const workerID = Option.getOrUndefined(input.worker)
        const tags = [...input.tag]

        // Mode 1: Schedule a durable recurring autonomous PR watcher via Automations.
        if (watchMinutes !== undefined) {
          const location = yield* Effect.tryPromise(() =>
            client.location.get({ location: { directory: process.cwd() } }),
          )
          const title = repo ? `Autonomous PR Watch · ${repo}` : "Autonomous PR Watch"
          const session = yield* Effect.tryPromise(() =>
            client.session.create({
              title,
              location: { directory: location.directory },
              agent: "review",
              ...(modelRef ? { model: modelRef } : {}),
            }),
          )
          const automation = yield* Effect.tryPromise(() =>
            client.automation.create({
              sessionID: session.id,
              id: Automation.ID.create(),
              title,
              prompt: AutonomousReview.buildWatchPrompt({ repo, post: input.post, focus }),
              schedule: { type: "interval", everyMs: watchMinutes * 60_000 },
            }),
          )
          if (input.format === "json") {
            process.stdout.write(JSON.stringify({ sessionID: session.id, automation }, null, 2) + "\n")
            return
          }
          process.stdout.write(
            `Scheduled autonomous PR review watcher (${automation.id}) every ${watchMinutes}m on session ${session.id}.\n`,
          )
          return
        }

        const target = AutonomousReview.parseReviewTarget(Option.getOrUndefined(input.target))
        const prompt = AutonomousReview.buildReviewPrompt({
          target,
          repo,
          post: input.post,
          interactive: input.format !== "json" && !workerID && !tags.length,
          focus,
        })

        // Mode 2: Offload autonomous PR review to the Worker Pool (e.g. K8s Raspberry Pis / remote build PC).
        if (workerID || tags.length > 0) {
          const taskID = `review-${randomUUID().slice(0, 8)}`
          const batch = yield* Effect.tryPromise(() =>
            client.workers.submit({
              tasks: [
                {
                  id: taskID,
                  prompt,
                  agent: "review",
                  ...(workerID ? { worker: workerID } : {}),
                  ...(tags.length ? { tags } : {}),
                  ...(modelRef ? { model: modelRef } : {}),
                },
              ],
            }),
          )
          if (!input.wait) {
            if (input.format === "json") {
              process.stdout.write(JSON.stringify({ batchID: batch.id, taskID, target }, null, 2) + "\n")
              return
            }
            process.stdout.write(
              `Dispatched autonomous review task ${taskID} in batch ${batch.id}. Monitor in Desktop Workers or rerun with --wait.\n`,
            )
            return
          }
          const terminal = yield* Effect.tryPromise(async () => {
            for (;;) {
              const snapshot = await client.workers.list()
              const current = snapshot.batches.find((item) => item.id === batch.id)
              const entry = current?.report?.tasks.find((item) => item.id === taskID)
              if (entry && ["succeeded", "failed", "interrupted"].includes(entry.state)) return entry
              await Bun.sleep(1_000)
            }
          })
          const text = terminal.text ?? ""
          const report = AutonomousReview.extractReviewReport(text)
          if (input.format === "json") {
            process.stdout.write(JSON.stringify({ batchID: batch.id, task: terminal, report: report ?? null }, null, 2) + "\n")
          } else {
            process.stdout.write(`${text || terminal.detail || `Review ended with state: ${terminal.state}`}\n`)
          }
          const code = terminal.state === "succeeded" ? AutonomousReview.reviewExitCode(report) : 1
          if (code !== 0) process.exitCode = code
          return
        }

        // Mode 3: Run directly on the local/daemon server using the read-only `review` agent.
        const { runNonInteractive } = yield* Effect.promise(() => import("../../run/run"))
        yield* Effect.promise(() =>
          runNonInteractive({
            server,
            message: [prompt],
            continue: false,
            fork: false,
            model: modelRaw,
            agent: "review",
            format: input.format,
            file: [],
            title: `Review: ${target.kind === "uncommitted" ? "uncommitted changes" : target.value}`,
            thinking: false,
            auto: false,
          }),
        )
      }),
    )
  }),
)
