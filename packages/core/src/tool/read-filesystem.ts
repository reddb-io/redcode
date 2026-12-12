export * as ReadToolFileSystem from "./read-filesystem.js"

import path from "path"
import { pathToFileURL } from "url"
import { makeLocationNode } from "@opencode/util/effect/app-node"
import { Context, Effect, Layer, Schema } from "effect"
import { lookup } from "mime-types"
import { Environment } from "../environment/index.js"
import type { Files } from "../environment/index.js"
import { FileSystem } from "../filesystem.js"
import { Mime } from "../mime.js"
import { AbsolutePath, NonNegativeInt, PositiveInt, RelativePath } from "../schema.js"

export const MAX_READ_LINES = 2_000
export const MAX_READ_BYTES = 50 * 1024
export const MAX_MEDIA_INGEST_BYTES = 20 * 1024 * 1024
const FIRST_CHUNK = 256 * 1024
export const LINE_PREVIEW_LENGTH = 2_000
// Allow a BOM and CRLF bookkeeping in addition to the maximum decoded line size.
const LINE_BYTES = MAX_READ_BYTES + 5
export const MEDIA_MIMES = new Set([
  "image/png",
  "image/jpeg",
  "image/gif",
  "image/webp",
  "application/pdf",
  // Native audio & video formats supported inline by multimodal models (e.g. Gemini).
  "audio/mpeg",
  "audio/mp3",
  "audio/wav",
  "audio/x-wav",
  "audio/ogg",
  "audio/flac",
  "audio/aac",
  "audio/mp4",
  "audio/webm",
  "video/mp4",
  "video/webm",
  "video/quicktime",
  "video/x-msvideo",
  "video/mpeg",
  "video/x-matroska",
  "video/3gpp",
  "video/x-flv",
])

export class EncryptedPdfError extends Schema.TaggedError<EncryptedPdfError>()("ReadTool.EncryptedPdfError", {
  resource: Schema.String,
}) {
  override get message() {
    return `Cannot read password-protected PDF: ${this.resource}`
  }
}

/**
 * Detects PDF encryption dictionaries (`/Encrypt`) in the header/trailer bytes so password-protected
 * PDFs fail cleanly before base64 ingestion and provider submission.
 */
export function isEncryptedPdf(bytes: Uint8Array): boolean {
  if (bytes.byteLength < 8) return false
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, Math.min(bytes.byteLength, 32 * 1024)))
  if (!head.startsWith("%PDF-")) return false
  if (/\/Encrypt\b/u.test(head)) return true
  if (bytes.byteLength > 32 * 1024) {
    const tail = new TextDecoder("latin1").decode(bytes.subarray(Math.max(0, bytes.byteLength - 64 * 1024)))
    if (/\/Encrypt\b/u.test(tail)) return true
  }
  return false
}

export class BinaryFileError extends Schema.TaggedError<BinaryFileError>()("ReadTool.BinaryFileError", {
  resource: Schema.String,
}) {
  override get message() {
    return `Cannot read binary file: ${this.resource}`
  }
}

export class MediaIngestLimitError extends Schema.TaggedError<MediaIngestLimitError>()(
  "ReadTool.MediaIngestLimitError",
  {
    resource: Schema.String,
    maximumBytes: Schema.Number,
  },
) {
  override get message() {
    return `Media exceeds ${this.maximumBytes} byte ingestion limit: ${this.resource}`
  }
}

export class OffsetOutOfRangeError extends Schema.TaggedError<OffsetOutOfRangeError>()(
  "ReadTool.OffsetOutOfRangeError",
  { offset: Schema.Number, lines: Schema.Number },
) {
  override get message() {
    return `Offset ${this.offset} is out of range for this file (${this.lines} ${this.lines === 1 ? "line" : "lines"})`
  }
}

export class PathKindError extends Schema.TaggedError<PathKindError>()("ReadTool.PathKindError", {
  resource: Schema.String,
  expected: Schema.Literals(["a file", "a file or directory"]),
}) {
  override get message() {
    return `Path is not ${this.expected}: ${this.resource}`
  }
}

export type ReadError =
  | Environment.NotFound
  | Environment.Failed
  | BinaryFileError
  | EncryptedPdfError
  | MediaIngestLimitError
  | OffsetOutOfRangeError
  | PathKindError

export const PageInput = Schema.Struct({
  offset: Schema.optionalKey(NonNegativeInt),
  limit: Schema.optionalKey(NonNegativeInt),
})
export type PageInput = typeof PageInput.Type

export const FileContent = Schema.Struct({
  type: Schema.Literal("file"),
  ...FileSystem.Content.fields,
}).annotate({ identifier: "ReadTool.FileContent" })
export type FileContent = typeof FileContent.Type

export class TextPage extends Schema.Class<TextPage>("ReadTool.TextPage")({
  type: Schema.Literal("text-page"),
  content: Schema.String,
  mime: Schema.String,
  offset: PositiveInt,
  truncated: Schema.Boolean,
  next: Schema.optionalKey(PositiveInt),
  oversizedPreview: Schema.optionalKey(Schema.String),
}) {}

export interface ListEntry extends Schema.Schema.Type<typeof ListEntry> {}
export const ListEntry = Schema.Struct({
  path: RelativePath,
  type: Schema.Literals(["file", "directory", "symlink"]),
}).annotate({ identifier: "ReadTool.ListEntry" })

export class ListPage extends Schema.Class<ListPage>("ReadTool.ListPage")({
  type: Schema.Literal("list-page"),
  entries: Schema.Array(ListEntry),
  truncated: Schema.Boolean,
  next: Schema.optionalKey(PositiveInt),
}) {}

export interface Interface {
  readonly list: (path: AbsolutePath) => ReturnType<Files["list"]>
  readonly read: (
    path: AbsolutePath,
    resource: string,
    page?: PageInput,
  ) => Effect.Effect<FileContent | TextPage | ListPage, ReadError>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/ReadToolFileSystem") {}

const mimeType = (value: string) => lookup(value) || "application/octet-stream"

export const read = Effect.fn("ReadTool.read")(function* (
  files: Files,
  input: AbsolutePath,
  resource: string,
  page: PageInput = {},
) {
  const virtual = resource.startsWith("skill://")
  const first = yield* files.read(input, { offset: 0, length: FIRST_CHUNK }).pipe(
    Effect.catchTag("Environment.WrongKind", (error) => {
      if (error.actual !== "directory")
        return Effect.fail(new PathKindError({ resource, expected: "a file or directory" }))
      return files.list(input).pipe(
        Effect.map((entries) => list(entries, page, virtual ? "/" : path.sep)),
        Effect.catchTag("Environment.WrongKind", () =>
          Effect.fail(new PathKindError({ resource, expected: "a file or directory" })),
        ),
      )
    }),
  )
  if (first instanceof ListPage) return first

  const detected = Mime.detect(first.bytes)
  const fallbackMime = mimeType(input)
  const media = MEDIA_MIMES.has(detected) ? detected : MEDIA_MIMES.has(fallbackMime) ? fallbackMime : detected
  if (MEDIA_MIMES.has(media)) {
    if (first.info.size > MAX_MEDIA_INGEST_BYTES)
      return yield* new MediaIngestLimitError({ resource, maximumBytes: MAX_MEDIA_INGEST_BYTES })
    const whole = yield* readFile(files, input, resource)
    if (media === "application/pdf" && isEncryptedPdf(whole.bytes))
      return yield* new EncryptedPdfError({ resource })
    return {
      type: "file" as const,
      uri: virtual ? resource : pathToFileURL(input).href,
      name: virtual ? path.posix.basename(input) : path.basename(input),
      content: Buffer.from(whole.bytes).toString("base64"),
      encoding: "base64" as const,
      mime: media,
    }
  }

  const paged = first.info.size > MAX_READ_BYTES || page.offset !== undefined || page.limit !== undefined
  if (!paged) {
    if (first.bytes.includes(0)) return yield* new BinaryFileError({ resource })
    return {
      type: "file" as const,
      uri: virtual ? resource : pathToFileURL(input).href,
      name: virtual ? path.posix.basename(input) : path.basename(input),
      content: new TextDecoder().decode(first.bytes),
      encoding: "utf8" as const,
      mime: mimeType(input),
    }
  }

  return yield* readTextPage(files, input, resource, first, page)
})

const readFile = (
  files: Files,
  input: AbsolutePath,
  resource: string,
  range?: { readonly offset: number; readonly length: number },
) =>
  files
    .read(input, range)
    .pipe(
      Effect.catchTag("Environment.WrongKind", () => Effect.fail(new PathKindError({ resource, expected: "a file" }))),
    )

const readTextPage = Effect.fnUntraced(function* (
  files: Files,
  input: AbsolutePath,
  resource: string,
  first: { bytes: Uint8Array; info: { size: number } },
  page: PageInput,
) {
  const offset = page.offset || 1
  const limit = Math.min(page.limit || MAX_READ_LINES, MAX_READ_LINES)
  const entries: string[] = []
  const prefix = new Uint8Array(LINE_BYTES)
  const decoder = new TextDecoder("utf-8", { ignoreBOM: true })
  let prefixLength = 0
  let outputBytes = 0
  let position = 0
  let line = 1
  let lineHasBytes = false
  let next: number | undefined
  let oversizedPreview: string | undefined
  let binary = false

  const finishLine = (hasFollowingLine: boolean) => {
    if (line < offset) return true
    if (entries.length >= limit || outputBytes >= MAX_READ_BYTES) {
      next = line
      return false
    }

    let text = decoder.decode(prefix.subarray(0, prefixLength))
    if (line === 1 && text.startsWith("\uFEFF")) text = text.slice(1)
    if (text.endsWith("\r")) text = text.slice(0, -1)
    const bytes = Buffer.byteLength(text, "utf8")
    if (prefixLength === LINE_BYTES || bytes > MAX_READ_BYTES) {
      if (entries.length > 0) next = line
      else {
        oversizedPreview = linePreview(text)
        if (hasFollowingLine) next = line + 1
      }
      return false
    }
    const cost = bytes + (entries.length > 0 ? 1 : 0)
    if (outputBytes + cost > MAX_READ_BYTES) {
      next = line
      return false
    }
    entries.push(text)
    outputBytes += cost
    return true
  }

  let chunk = first.bytes
  while (chunk.length > 0) {
    for (const byte of chunk) {
      position++
      if (byte === 0) binary = true
      if (byte === 10) {
        if (!finishLine(position < first.info.size)) break
        line++
        lineHasBytes = false
        prefixLength = 0
        if (entries.length >= limit && position < first.info.size) {
          next = line
          break
        }
        continue
      }

      lineHasBytes = true
      if (line >= offset && prefixLength < prefix.length) prefix[prefixLength++] = byte
      if (entries.length > 0 && prefixLength === prefix.length) {
        next = line
        break
      }
    }

    if (next !== undefined || oversizedPreview !== undefined || position >= first.info.size) break
    const more = yield* readFile(files, input, resource, { offset: position, length: FIRST_CHUNK })
    if (more.bytes.length === 0) break
    chunk = more.bytes
  }

  if (next === undefined && oversizedPreview === undefined && lineHasBytes) finishLine(false)
  const lines = lineHasBytes ? line : line - 1

  if (binary) return yield* new BinaryFileError({ resource })
  if (entries.length === 0 && oversizedPreview === undefined && offset !== 1)
    return yield* new OffsetOutOfRangeError({ offset, lines })
  return new TextPage({
    type: "text-page",
    content: entries.join("\n"),
    mime: mimeType(input),
    offset,
    truncated: next !== undefined || oversizedPreview !== undefined,
    ...(next === undefined ? {} : { next }),
    ...(oversizedPreview === undefined ? {} : { oversizedPreview }),
  })
})

const list = (items: ReadonlyArray<Environment.DirEntry>, page: PageInput, sep = path.sep) => {
  const offset = page.offset || 1
  const limit = Math.min(page.limit || MAX_READ_LINES, MAX_READ_LINES)
  const visible = items
    .flatMap((item) =>
      item.type === "other"
        ? []
        : [
            ListEntry.make({
              path: RelativePath.make(item.name + (item.type === "directory" ? sep : "")),
              type: item.type,
            }),
          ],
    )
    .sort((a, b) =>
      a.type === "directory"
        ? b.type === "directory"
          ? a.path.localeCompare(b.path)
          : -1
        : b.type === "directory"
          ? 1
          : a.path.localeCompare(b.path),
    )
  const selected = visible.slice(offset - 1, offset - 1 + limit)
  const truncated = offset - 1 + selected.length < visible.length
  return new ListPage({
    type: "list-page",
    entries: selected,
    truncated,
    ...(truncated ? { next: offset + selected.length } : {}),
  })
}

export const linePreview = (line: string) => {
  if (line.length <= LINE_PREVIEW_LENGTH) return line
  const code = line.charCodeAt(LINE_PREVIEW_LENGTH - 1)
  const end = code >= 0xd800 && code <= 0xdbff ? LINE_PREVIEW_LENGTH - 1 : LINE_PREVIEW_LENGTH
  return line.slice(0, end)
}

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const environment = yield* Environment.Service
    return Service.of({
      list: environment.files.list,
      read: (path, resource, page) => read(environment.files, path, resource, page),
    })
  }),
)

export const node = makeLocationNode({ service: Service, layer, deps: [Environment.node] })
