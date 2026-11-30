export * as DesignPreviewTool from "./design-preview.js"

import path from "node:path"
import { stat } from "node:fs/promises"
import { ToolFailure } from "@opencode/ai"
import type { Context } from "@opencode/plugin/effect/plugin"
import { Design } from "@opencode/schema/design"
import { designReviewURL } from "@opencode/util/design-review"
import { Cause, Effect, Schema } from "effect"
import { DesignBuild } from "../../design/build.js"
import { DesignCollaboration } from "../../design/collaboration.js"
import { DesignAppConnection } from "../../design/app-connection.js"
import { DesignAppMode } from "../../design/app-mode.js"
import { DesignLegacy } from "../../design/legacy.js"
import { DesignQuality } from "../../design/quality.js"
import { DesignRenderer } from "../../design/renderer.js"
import { DesignRounds } from "../../design/rounds.js"
import { DesignStore } from "../../design/store.js"
import { FileAccess } from "../../file-access.js"
import { Permission } from "../../permission.js"
import { Location } from "../../location.js"
import type { Tool } from "../../tool.js"

export const name = "design_preview"
export const Input = Schema.Struct({
  id: Schema.optional(Design.ID),
  name: Schema.optional(Schema.String),
  path: Schema.optional(Schema.String),
  reopen: Schema.optional(Schema.Boolean),
}).pipe(
  Schema.decodeTo(
    Schema.Union([
      Schema.Struct({ id: Design.ID, name: Schema.optional(Schema.String) }),
      Schema.Struct({
        path: Schema.String,
        name: Schema.optional(Schema.String),
        reopen: Schema.optional(Schema.Boolean),
      }),
    ]),
  ),
)

export const Plugin = {
  id: "redcode.tool.design-preview",
  effect: Effect.fn("DesignPreviewTool.Plugin")(function* (ctx: Context) {
    const designs = yield* DesignStore.Service
    const renderer = yield* DesignRenderer.Service
    const apps = yield* DesignAppConnection.Service
    const access = yield* FileAccess.Service
    const permission = yield* Permission.Service
    const location = yield* Location.Service

    const source = (context: Tool.Context) => ({ type: "tool" as const, messageID: context.messageID, id: context.id })
    const read =
      (context: Tool.Context): DesignBuild.Read =>
      (file, signal) =>
        Effect.runPromise(access.authorizeRead(file, context), { signal }).then(() => undefined)

    const standing = Effect.fn("DesignPreviewTool.standing")(function* (document: Design.Info, context: Tool.Context) {
      const files = yield* Effect.promise(() => DesignBuild.grant(document))
      if (!files.length) return
      const targets = yield* Effect.forEach(files, (file) =>
        Effect.all({
          target: access.resolve({ path: file, kind: "directory" }),
          directory: Effect.promise(() => stat(file).then((info) => info.isDirectory())),
        }),
      )
      const metadata = {
        origin: "design.system",
        reason:
          "Standing read grant for Design builds: declared roots, stylesheets, tooling configuration and project modules.",
      }
      yield* access.authorizeExternal(
        targets.map((item) => item.target),
        context,
        metadata,
      )
      const resources = targets.map((item) => (item.directory ? `${item.target.resource}/*` : item.target.resource))
      yield* permission.assert({
        action: "read",
        resources,
        save: resources,
        sessionID: context.sessionID,
        agent: context.agent,
        source: source(context),
        metadata,
      })
    })

    const tooling = Effect.fn("DesignPreviewTool.tooling")(function* (document: Design.Info, context: Tool.Context) {
      const files = yield* Effect.promise(() => DesignBuild.tooling(document))
      if (!files.length) return false
      const resources = yield* Effect.forEach(files, (file) =>
        Effect.all({
          target: access.resolve({ path: file, kind: "directory" }),
          directory: Effect.promise(() => stat(file).then((info) => info.isDirectory())),
        }).pipe(Effect.map((item) => (item.directory ? `${item.target.resource}/*` : item.target.resource))),
      )
      return yield* permission
        .assert({
          action: "project_tooling",
          resources,
          save: resources,
          sessionID: context.sessionID,
          agent: context.agent,
          source: source(context),
          metadata: {
            origin: "design.system",
            reason: `Execute project tooling: ${files.map((file) => path.basename(file)).join(", ")}`,
          },
        })
        .pipe(
          Effect.as(true),
          Effect.catchCause((cause) => {
            const error = Cause.squash(cause)
            if (
              error instanceof Permission.DeclinedError ||
              error instanceof Permission.CorrectedError ||
              error instanceof Permission.BlockedError
            )
              return Effect.succeed(false)
            return Effect.failCause(cause)
          }),
        )
    })

    yield* ctx.tool
      .transform((editor) => {
        editor.add({
          name,
          options: { codemode: false },
          description:
            'Publish an immutable, reviewable Design revision after coherent edits. For a current Design use {"id":"<design ID>"}; name is optional and defaults to its current name. A path matching an existing Design workspace reuses that Design and its feedback. Only a pre-0.22 prototype without a current Design is imported; name and reopen are optional. Reuse the resulting Design ID for later revisions. Publishing answers the open feedback round, so it is refused while a note of that round has neither an addressed mark nor an outcome (design_document update addressed or notes); the refusal lists those notes.',
          input: Input,
          output: Schema.Union([Design.Revision, Schema.String]),
          execute: (input, context) =>
            Effect.gen(function* () {
              yield* permission.assert({
                action: name,
                resources: ["path" in input ? "*" : input.id],
                save: ["path" in input ? "*" : input.id],
                sessionID: context.sessionID,
                agent: context.agent,
                source: source(context),
              })
              if ("path" in input)
                yield* permission.assert({
                  action: "design_edit",
                  resources: ["*"],
                  save: ["*"],
                  sessionID: context.sessionID,
                  agent: context.agent,
                  source: source(context),
                })
              const configured = yield* designs.configured(context.sessionID)
              const existing =
                "path" in input
                  ? (yield* designs.list(context.sessionID)).find(
                      (document) => path.relative(document.root, path.resolve(location.directory, input.path)) === "",
                    )
                  : undefined
              const importing = "path" in input && !existing
              const app =
                importing && DesignAppMode.process(configured)
                  ? yield* Effect.tryPromise(() => apps.connect())
                  : undefined
              const document =
                "path" in input
                  ? (existing ??
                    (yield* DesignLegacy.importPrototype({
                      sessionID: context.sessionID,
                      directory: location.directory,
                      path: input.path,
                      name: input.name,
                      reopen: input.reopen,
                      read: (file) => Effect.runPromise(access.authorizeRead(file, context)).then(() => undefined),
                      vendor: async (asset) => {
                        if (app) {
                          const { DesignApp } = await import("../../design/app.js")
                          return DesignApp.vendor(app, asset)
                        }
                        const { DesignVendor } = await import("../../design/vendor.js")
                        return DesignVendor.FILES[asset].body
                      },
                    }).pipe(Effect.provideService(DesignStore.Service, designs))))
                  : yield* designs.get(context.sessionID, input.id)
              const assigned = DesignCollaboration.author(document, context.agent)
              if (assigned) return yield* new Design.Error({ code: "conflict", message: assigned })
              if (document.ended) {
                const content = `The user ended this review. Reopen only on an explicit request. Design: ${document.id}`
                return { output: content, content, metadata: { designID: document.id } }
              }
              yield* standing(document, context)
              // Publishing a design by id is the agent's answer to the open feedback round, refused while
              // a note of that round has neither an addressed mark nor an outcome. Importing a pre-0.22
              // prototype is a migration, not an answer, and leaves the round as it is.
              const revision = yield* designs.publish(
                context.sessionID,
                document.id,
                input.name ?? document.name,
                read(context),
                yield* tooling(document, context),
                !importing,
              )
              const published = yield* designs.get(context.sessionID, document.id)
              const round = DesignRounds.latest(published)
              const answered =
                round?.published === revision.id && DesignRounds.latest(document)?.published !== revision.id
              const pending =
                answered && round ? DesignRounds.open(published).filter((note) => note.round === round.number) : []
              const verifyAllowed =
                pending.length > 0 &&
                (yield* permission
                  .evaluate({
                    action: "design_export",
                    resources: [document.id],
                    save: [document.id],
                    sessionID: context.sessionID,
                    agent: context.agent,
                    source: source(context),
                  })
                  .pipe(Effect.orElseSucceed(() => "deny" as const))) !== "deny"
              const verification =
                verifyAllowed && round
                  ? yield* renderer
                      .start(context.sessionID, document.id, {
                        revision: revision.id,
                        format: "verify",
                        round: round.number,
                      })
                      .pipe(
                        Effect.match({
                          onFailure: (error) => ({
                            jobID: undefined,
                            text: `Verification could not start: ${error.message}`,
                          }),
                          onSuccess: (job) => ({
                            jobID: job.id,
                            text: `Verification of ${pending.length} feedback note(s) is ${job.status} in the background (${job.id}). Report the published preview now. Record verified outcomes when the evidence is available.`,
                          }),
                        }),
                      )
                  : pending.length
                    ? {
                        jobID: undefined,
                        text: "Automatic verification was skipped by the export policy. Report the preview and keep unverified notes pending.",
                      }
                    : undefined
              const recited = DesignRounds.recite(published)
              const notice = yield* Effect.promise(() =>
                DesignQuality.screenNotice(revision.document.root, revision.document.engine, revision.document.entry),
              )
              // The stable review address: no ticket lands in the transcript, and the link never expires.
              const host = apps.host()
              const link = DesignAppMode.process(configured)
                ? yield* Effect.tryPromise(async () => {
                    const { DesignApp } = await import("../../design/app.js")
                    return DesignApp.review(app ?? (await apps.connect()), context.sessionID)
                  }).pipe(
                    Effect.match({
                      onFailure: (error) => `Review link unavailable: ${String(error)}`,
                      onSuccess: (url) => `Review: ${url}`,
                    }),
                  )
                : host
                  ? `Review: ${designReviewURL(host.url, context.sessionID)}`
                  : undefined
              const revisions = yield* designs.revisions(context.sessionID, document.id)
              const number = numbered(revisions, revision.id)
              // An unchanged prototype is said out loud: the verify would see no change in any note's element.
              const parent = revisions.find((item) => item.id === revision.parent)
              const unchanged =
                revision.id === document.revision
                  ? `\nNothing changed since R${number}: the prototype files and the design record are the same, so no new revision was published.`
                  : parent && sameFiles(parent, revision)
                    ? `\nNothing changed since R${numbered(revisions, parent.id)}: the prototype files of R${number} are byte-identical to it. R${number} was still published because it answers the open feedback round, but a verify sees no change in the elements of notes taken on R${numbered(revisions, parent.id)}, and resolved is refused for a note whose element did not change. Edit what the notes ask for and publish again, or record those notes unresolved or accepted with a reason.`
                    : ""
              return {
                output: revision,
                content: `Published revision R${number} (${revision.id}) for ${revision.designID}. Name it R${number} in your reply. The user can annotate this revision. Root: ${revision.document.root}${unchanged}${notice ?? ""}${link ? `\n${link}` : ""}${verification ? `\n${verification.text}` : ""}${recited ? `\n${recited}` : ""}`,
                metadata: {
                  designID: document.id,
                  revision: revision.id,
                  ordinal: number,
                  ...(verification?.jobID ? { jobID: verification.jobID } : {}),
                },
              }
            }).pipe(Effect.mapError((error) => new ToolFailure({ message: error.message, error }))),
        })
        editor.add({
          name: "design_history",
          options: { codemode: false },
          description:
            "List a Design's immutable revisions, newest first, or restore an older one as a new revision on the same design. Approved revisions and their approval packages never change. A restore does not answer the open feedback round; publish with design_preview to answer it.",
          input: Schema.Struct({
            id: Design.ID,
            restore: Schema.optional(
              Schema.String.annotate({ description: "A revision id to restore as a new revision; omit to list." }),
            ),
          }),
          output: Schema.String,
          execute: (input, context) =>
            Effect.gen(function* () {
              yield* permission.assert({
                action: "design_history",
                resources: [input.id],
                save: [input.id],
                sessionID: context.sessionID,
                agent: context.agent,
                source: source(context),
              })
              if (!input.restore) {
                const content =
                  (yield* designs.revisions(context.sessionID, input.id))
                    .map(
                      (revision, index, list) =>
                        `R${list.length - index} ${revision.id}: ${revision.name} (parent ${revision.parent ?? "none"})`,
                    )
                    .join("\n") || `Design ${input.id} has no published revisions.`
                return { output: content, content, metadata: { designID: input.id } }
              }
              // Restoring rewrites the prototype files, so it needs the same edit grant as design_document update.
              yield* permission.assert({
                action: "design_edit",
                resources: ["*"],
                save: ["*"],
                sessionID: context.sessionID,
                agent: context.agent,
                source: source(context),
              })
              const document = yield* designs.get(context.sessionID, input.id)
              yield* standing(document, context)
              const revision = yield* designs.restore(
                context.sessionID,
                input.id,
                input.restore,
                read(context),
                yield* tooling(document, context),
              )
              const number = numbered(yield* designs.revisions(context.sessionID, input.id), revision.id)
              const content = `Restored ${input.restore} as revision R${number} (${revision.id}) for ${revision.designID}. The user can annotate this revision. Root: ${revision.document.root}`
              return {
                output: content,
                content,
                metadata: { designID: input.id, revision: revision.id, ordinal: number },
              }
            }).pipe(Effect.mapError((error) => new ToolFailure({ message: error.message, error }))),
        })
      })
      .pipe(Effect.orDie)
  }),
}

/** A revision's number in its design's history (R7): its position in the newest-first, immutable revision list. */
function numbered(revisions: readonly Design.Revision[], id: string) {
  return revisions.length - revisions.findIndex((revision) => revision.id === id)
}

/** The prototype's own files are byte-identical; compiled output is left out, since a rebuild may differ. */
export function sameFiles(a: Pick<Design.Revision, "files">, b: Pick<Design.Revision, "files">) {
  const own = (revision: Pick<Design.Revision, "files">) =>
    Object.entries(revision.files).filter(([file]) => !file.startsWith(".compiled/"))
  return own(a).length === own(b).length && own(a).every(([file, hash]) => b.files[file] === hash)
}
