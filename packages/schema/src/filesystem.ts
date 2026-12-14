export * as FileSystem from "./filesystem.js"

import { Schema } from "effect"
import { optional } from "./schema.js"
import { ephemeral, inventory } from "./event.js"
import { AbsolutePath, NonNegativeInt, PositiveInt, RelativePath } from "./schema.js"

const Changed = ephemeral({
  type: "filesystem.changed",
  schema: {
    file: Schema.String,
    event: Schema.Literals(["add", "change", "unlink"]),
  },
})
export const Event = { Changed, Definitions: inventory(Changed) }

export interface Entry extends Schema.Schema.Type<typeof Entry> {}
export const Entry = Schema.Struct({
  path: RelativePath,
  type: Schema.Literals(["file", "directory"]),
}).annotate({ identifier: "FileSystem.Entry" })

export interface Submatch extends Schema.Schema.Type<typeof Submatch> {}
export const Submatch = Schema.Struct({
  text: Schema.String,
  start: NonNegativeInt,
  end: NonNegativeInt,
}).annotate({ identifier: "FileSystem.Submatch" })

export interface Match extends Schema.Schema.Type<typeof Match> {}
export const Match = Schema.Struct({
  entry: Entry,
  line: PositiveInt,
  offset: NonNegativeInt,
  text: Schema.String,
  submatches: Schema.Array(Submatch),
}).annotate({ identifier: "FileSystem.Match" })

export class FindInput extends Schema.Class<FindInput>("FileSystem.FindInput")({
  query: Schema.String,
  type: Schema.Literals(["file", "directory"]).pipe(optional),
  limit: PositiveInt.pipe(optional),
}) {}

export const EditorSearch = Schema.Struct({
  kind: Schema.Literals(["files", "text", "symbols", "outline", "problems"]),
  query: Schema.String,
  path: Schema.optional(RelativePath),
}).annotate({ identifier: "FileSystem.EditorSearch" })
export type EditorSearch = typeof EditorSearch.Type

export const EditorResults = Schema.Struct({
  status: Schema.Literals(["ready", "unavailable", "no-server"]),
  items: Schema.Array(
    Schema.Struct({
      path: RelativePath,
      line: PositiveInt,
      label: Schema.String,
    }),
  ),
  truncated: Schema.Boolean,
}).annotate({ identifier: "FileSystem.EditorResults" })
export type EditorResults = typeof EditorResults.Type

export const EditorCheck = Schema.Struct({
  path: RelativePath,
  text: Schema.String,
}).annotate({ identifier: "FileSystem.EditorCheck" })
export type EditorCheck = typeof EditorCheck.Type

export const EditorDiagnostics = Schema.Struct({
  status: Schema.Literals(["ready", "unavailable", "no-server"]),
  items: Schema.Array(
    Schema.Struct({
      line: PositiveInt,
      severity: Schema.Literals(["error", "warning", "info"]),
      message: Schema.String,
    }),
  ),
  truncated: Schema.Boolean,
}).annotate({ identifier: "FileSystem.EditorDiagnostics" })
export type EditorDiagnostics = typeof EditorDiagnostics.Type

// Editor lines are one-based. Columns are zero-based UTF-16 code units.
export const EditorNavigate = Schema.Struct({
  path: RelativePath,
  text: Schema.String,
  line: PositiveInt,
  character: NonNegativeInt,
  operation: Schema.Literals(["definition", "references", "hover", "rename"]),
  name: Schema.optional(Schema.String),
}).annotate({ identifier: "FileSystem.EditorNavigate" })
export type EditorNavigate = typeof EditorNavigate.Type

export const EditorNavigation = Schema.Struct({
  status: Schema.Literals(["ready", "no-server", "unavailable", "unsupported"]),
  items: Schema.Array(
    Schema.Struct({
      path: RelativePath,
      line: PositiveInt,
      character: NonNegativeInt,
      label: Schema.String,
    }),
  ),
  hover: Schema.String,
  edits: Schema.Array(
    Schema.Struct({
      path: RelativePath,
      original: Schema.String,
      text: Schema.String,
      count: PositiveInt,
    }),
  ),
  truncated: Schema.Boolean,
}).annotate({ identifier: "FileSystem.EditorNavigation" })
export type EditorNavigation = typeof EditorNavigation.Type

export const ReviewSave = Schema.Struct({
  path: RelativePath,
  original: Schema.String,
  text: Schema.String,
}).annotate({ identifier: "FileSystem.ReviewSave" })
export type ReviewSave = typeof ReviewSave.Type

export const ReviewResult = Schema.Struct({
  status: Schema.Literals(["saved", "conflict", "unavailable"]),
}).annotate({ identifier: "FileSystem.ReviewResult" })
export type ReviewResult = typeof ReviewResult.Type

export interface Write extends Schema.Schema.Type<typeof Write> {}
export const Write = Schema.Struct({
  path: AbsolutePath,
}).annotate({ identifier: "FileSystem.Write" })
