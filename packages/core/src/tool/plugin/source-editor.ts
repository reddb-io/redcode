import type { ToolFailure } from "@opencode/ai"
import type { Context, Plugin } from "@opencode/plugin/effect/plugin"
import type { Tool } from "@opencode/schema/tool"
import { Effect, Schema } from "effect"
import { SdkPlugins } from "../../plugin/sdk.js"

const Source = Schema.Struct({ path: Schema.String, source: Schema.String })
const Batch = Schema.Struct({ files: Schema.Array(Source) })
type Change = typeof Source.Type
type Files = Readonly<Record<string, string>>

export type CandidateCheck = (
  candidate: Files,
  paths: readonly string[],
) => Effect.Effect<string | undefined, ToolFailure>

/** A trusted host binds an isolated, revision-specific workspace to the current session.
 * commit must reject a stale revision and publish every change together or none.
 * validate can return a public diagnostic. It must have no write side effects.
 */
export interface Workspace {
  readonly files: Files
  readonly editable: readonly string[]
  readonly validate?: CandidateCheck
  /** Run after configuration checks. Return undefined while required inputs are still pending. */
  readonly integration?: CandidateCheck
  readonly commit: (candidate: Files, paths: readonly string[]) => Effect.Effect<object, ToolFailure>
}

export interface Editor {
  readonly open: (context: Tool.Context) => Effect.Effect<Workspace, ToolFailure>
  readonly single?: boolean
  readonly description?: string
}

/** A bounded session project for hosts that stage edits in memory. Keep one
 * project per session. Only explicitly editable files can change. */
export function createSourceProject(options: {
  readonly files: Files
  readonly editable: readonly string[]
  readonly validate?: Workspace["validate"]
  readonly integration?: Workspace["integration"]
}) {
  const editable = Object.freeze([...options.editable])
  const state = { files: Object.freeze({ ...options.files }) }
  function open(): Effect.Effect<Workspace> {
    return Effect.sync(() => {
      const files = state.files
      return {
        files,
        editable,
        validate: options.validate,
        integration: options.integration,
        commit: (candidate, paths) =>
          Effect.sync(() => {
            if (state.files !== files) return { saved: false, error: "Stale snapshot. Read files again." }
            state.files = candidate
            return { saved: paths }
          }),
      }
    })
  }
  return { open, read: () => state.files }
}

function response(value: object) {
  const output = JSON.stringify(value)
  return { output, content: output, metadata: {} }
}

function validPath(path: string) {
  return (
    path.length <= 512 &&
    !/[\\:\x00-\x1f]/.test(path) &&
    path.split("/").every((part) => part !== "" && part !== "." && part !== ".." && part !== "__proto__")
  )
}

const save = Effect.fn("SourceEditor.save")(function* (
  ctx: Context,
  editor: Editor,
  context: Tool.Context,
  changes: readonly Change[],
) {
  if (changes.length === 0 || changes.length > 16) return response({ error: "Expected 1-16 files" })
  const paths = changes.map((change) => change.path)
  if (new Set(paths).size !== paths.length) return response({ error: "Duplicate file path" })
  if (changes.some((change) => !change.source.trim() || change.source.length > 6000))
    return response({ error: "Expected source text of 1-6000 characters" })
  if (!paths.every(validPath)) return response({ error: "Expected an editable source path" })
  const workspace = yield* editor.open(context)
  if (paths.some((path) => !workspace.editable.includes(path) || !Object.hasOwn(workspace.files, path)))
    return response({ error: "Expected an editable source path" })

  yield* ctx.permission.assert({
    action: "edit",
    resources: [...paths],
    save: [...paths],
    sessionID: context.sessionID,
    agent: context.agent,
    source: { type: "tool", messageID: context.messageID, id: context.id },
  })
  const candidate = Object.freeze({
    ...workspace.files,
    ...Object.fromEntries(changes.map(({ path, source }) => [path, source])),
  })
  Object.freeze(paths)
  if (workspace.validate) {
    const issue = yield* workspace.validate(candidate, paths)
    if (issue !== undefined) return response({ saved: false, stage: "configuration", error: issue.slice(0, 400) })
  }
  if (workspace.integration) {
    const issue = yield* workspace.integration(candidate, paths)
    if (issue !== undefined) return response({ saved: false, stage: "integration", error: issue.slice(0, 400) })
  }
  return response(yield* workspace.commit(candidate, paths))
})

export function createSourceEditor(editor: Editor): Plugin {
  return {
    id: "redcode.tool.source-editor",
    effect: (ctx) =>
      ctx.tool
        .transform((tools) => {
          const options = { permission: "edit", codemode: false } as const
          if (editor.single) {
            tools.add({
              name: "save_source",
              description: editor.description ?? "Replace one editable source file in this session.",
              options,
              input: Source,
              output: Schema.String,
              execute: (input, context) => save(ctx, editor, context, [input]),
            })
            return
          }
          tools.add({
            name: "save_sources",
            description:
              editor.description ?? "Replace 1-16 editable session files together. Supply full source per path.",
            options,
            input: Batch,
            output: Schema.String,
            execute: (input, context) => save(ctx, editor, context, input.files),
          })
        })
        .pipe(Effect.orDie),
  }
}

export const installSourceEditor = Effect.fn("SourceEditor.install")(function* (editor: Editor) {
  const plugins = yield* SdkPlugins.Service
  yield* plugins.register(createSourceEditor(editor))
})
