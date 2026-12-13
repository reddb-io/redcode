export * as Config from "./config"

import { Global } from "@opencode/util/global"
import { Flock } from "@opencode/util/flock"
import { Context, Effect, FileSystem, Layer, Option, Schema } from "effect"
import { produce, type Draft } from "immer"
import { applyEdits, modify, parse, parseTree, type Node, type ParseError } from "jsonc-parser"
import path from "path"
import { Info, SchemaURL } from "./schema"

export * from "./schema"

export interface Interface {
  readonly path: string
  readonly get: () => Effect.Effect<Info>
  readonly update: (update: (draft: Draft<Info>) => void) => Effect.Effect<Info, Error>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/cli/config/Config") {}

const decode = Schema.decodeUnknownOption(Info, { onExcessProperty: "error" })
const decodeRecord = Schema.decodeUnknownOption(Schema.Record(Schema.String, Schema.Unknown))
const empty: Info = {}
class SchemaMismatch extends Error {}

export const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const global = yield* Global.Service
    const file = path.join(global.config, "cli.json")
    const content = process.env.OPENCODE_CLI_CONFIG_CONTENT
      ? Option.getOrUndefined(decode(parseRecord(process.env.OPENCODE_CLI_CONFIG_CONTENT)))
      : undefined

    let last: Info | undefined
    const read = fs.readFileString(file).pipe(Effect.catchReason("PlatformError", "NotFound", () => Effect.undefined))

    const write = Effect.fnUntraced(function* (text: string) {
      const temp = file + ".tmp"
      yield* fs.makeDirectory(path.dirname(file), { recursive: true })
      yield* fs.writeFileString(temp, text, { mode: 0o600 })
      yield* fs.rename(temp, file)
    })

    const withLock = <A, E, R>(effect: Effect.Effect<A, E, R>) =>
      Effect.scoped(
        Effect.uninterruptibleMask((restore) =>
          Effect.gen(function* () {
            const lock = yield* restore(
              Effect.promise((signal) => Flock.acquire(file, { dir: path.join(global.state, "locks"), signal })),
            )
            yield* Effect.addFinalizer(() => Effect.promise(() => lock.release()))
            return yield* restore(effect)
          }),
        ),
      )
    const load = Effect.fnUntraced(function* () {
      const text = yield* read
      if (text === undefined) return { text, info: merge(content) }
      const raw = parseRecord(text)
      if (!raw) return yield* Effect.fail(new Error("Cannot parse cli.json"))
      const info = Option.getOrUndefined(decode(raw))
      if (!info)
        return yield* Effect.fail(
          new SchemaMismatch(
            "CLI configuration does not match the current schema. Use redcode migrate inspect --kind display.",
          ),
        )
      return { text, info: merge(info, content) }
    })

    // A failed reload must not reset a live connection. A missing file is a valid reset.
    const get = Effect.fn("cli.config.get")(() =>
      withLock(
        load().pipe(
          Effect.map(({ info }) => (last = info)),
          Effect.catch((error) => {
            if (last) return Effect.succeed(last)
            if (error instanceof SchemaMismatch) return Effect.die(error)
            return Effect.succeed(merge(content))
          }),
        ),
      ),
    )

    const update = Effect.fn("cli.config.update")((update: (draft: Draft<Info>) => void) =>
      withLock(
        Effect.gen(function* () {
          const snapshot = yield* load()
          const current = snapshot.info
          last = current
          const next = produce(current, update)
          const edits = changes(current, next)
          if (!edits.length) return current
          const text = snapshot.text ?? JSON.stringify({ $schema: SchemaURL }, null, 2)
          const updated = edits.reduce((text, edit) => applyChange(text, edit), text)
          const errors: ParseError[] = []
          const config = Option.getOrUndefined(decode(parse(updated, errors, { allowTrailingComma: true })))
          if (errors.length || config === undefined) return yield* Effect.fail(new Error("Invalid CLI config update"))
          yield* write(updated.endsWith("\n") ? updated : updated + "\n")
          last = merge(config, content)
          return last
        }),
      ).pipe(Effect.mapError((cause) => new Error("Failed to update CLI config", { cause }))),
    )

    return Service.of({ path: file, get, update })
  }),
)

type Edit = { readonly path: (string | number)[]; readonly value: any }

function applyChange(text: string, edit: Edit) {
  const root = parseTree(text, [], { allowTrailingComma: true })
  const parent = edit.path
    .slice(0, -1)
    .reduce<
      Node | undefined
    >((node, key) => (node?.type === "object" ? node.children?.findLast((property) => property.children?.[0]?.value === key)?.children?.[1] : node?.children?.[Number(key)]), root)
  const property =
    parent?.type === "object"
      ? parent.children?.findLast((property) => property.children?.[0]?.value === edit.path.at(-1))
      : undefined
  const value = property?.children?.[1]
  // JSONC resolves duplicate keys to the last occurrence; modify() edits the first one.
  if (value && edit.value !== undefined)
    return text.slice(0, value.offset) + JSON.stringify(edit.value) + text.slice(value.offset + value.length)
  return applyEdits(
    text,
    modify(text, edit.path, edit.value, { formattingOptions: { tabSize: 2, insertSpaces: true } }),
  )
}

function merge(...values: readonly (Info | undefined)[]) {
  return Option.getOrElse(
    decode(values.reduce<Record<string, unknown>>((result, value) => mergeRecords(result, value ?? {}), {})),
    () => empty,
  )
}

function mergeRecords(base: object, overlay: object) {
  return Object.entries(overlay).reduce<Record<string, unknown>>(
    (result, [key, value]) => {
      result[key] = isRecord(result[key]) && isRecord(value) ? mergeRecords(result[key], value) : value
      return result
    },
    { ...base },
  )
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

function parseRecord(text: string) {
  const errors: ParseError[] = []
  const value: unknown = parse(text, errors, { allowTrailingComma: true })
  if (errors.length) return undefined
  return Option.getOrUndefined(decodeRecord(value))
}

function changes(before: any, after: any, path: (string | number)[] = []): Edit[] {
  if (Object.is(before, after)) return []
  if (
    before !== null &&
    after !== null &&
    typeof before === "object" &&
    typeof after === "object" &&
    !Array.isArray(before) &&
    !Array.isArray(after)
  ) {
    return [...new Set([...Object.keys(before), ...Object.keys(after)])].flatMap((key) => {
      if (!(key in after)) return [{ path: [...path, key], value: undefined }]
      if (!(key in before)) return [{ path: [...path, key], value: after[key] }]
      return changes(before[key], after[key], [...path, key])
    })
  }
  return [{ path, value: after }]
}
