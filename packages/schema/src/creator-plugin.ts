export * as CreatorPlugin from "./creator-plugin.js"

import { Schema } from "effect"
import { Design } from "./design.js"
import { Session } from "./session.js"
import { ephemeral, inventory } from "./event.js"
import { optional } from "./schema.js"

export const ID = Schema.String.check(Schema.isPattern(/^cplugin_[a-f0-9-]{36}$/)).pipe(
  Schema.brand("CreatorPlugin.ID"),
)
export type ID = typeof ID.Type
const Version = Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))
export const Source = Schema.Struct({ sessionID: Session.ID, designID: Design.ID, revision: Schema.NonEmptyString })
export interface Source extends Schema.Schema.Type<typeof Source> {}
export const Scope = Schema.Literals(["project", "server"])
export const Install = Schema.Struct({ ...Source.fields, scope: Scope.pipe(optional) })
export type Install = typeof Install.Type
const Label = Schema.NonEmptyString.check(Schema.isMaxLength(80))
export const shortcuts = ["text", "icon", "both", "hidden"] as const
export const icons = ["grid-plus", "search", "folder", "terminal", "globe"] as const
export const colors = ["neutral", "accent", "red", "green", "amber"] as const
export const placements = ["right", "center", "workspace"] as const
export const Presentation = Schema.Struct({
  shortcut: Schema.Literals(shortcuts).pipe(optional),
  icon: Schema.Literals(icons).pipe(optional),
  color: Schema.Literals(colors).pipe(optional),
  placement: Schema.Literals(placements).pipe(optional),
})
export type Presentation = typeof Presentation.Type
export const Panel = Schema.Struct({
  presentation: Presentation.pipe(optional),
  title: Label,
  actions: Schema.Array(
    Schema.Struct({
      label: Label,
      input: Schema.Record(Schema.String, Schema.Json),
      row: Schema.Struct({
        from: Schema.Int.check(Schema.isGreaterThanOrEqualTo(0)),
        list: Label,
        key: Label,
        parameter: Label,
      }).pipe(optional),
    }),
  ).check(Schema.isMinLength(1), Schema.isMaxLength(24)),
})
export type Panel = typeof Panel.Type
export const Candidate = Schema.Struct({
  ...Source.fields,
  name: Schema.String,
  entry: Schema.String,
  capabilities: Schema.Array(Schema.String),
})
export const Report = Schema.Struct({
  passed: Schema.Boolean,
  time: Schema.Number,
  message: Schema.String,
  pluginID: Schema.String.pipe(optional),
  tools: Schema.Array(Schema.String),
})
export interface Report extends Schema.Schema.Type<typeof Report> {}
export const Info = Schema.Struct({
  ...Candidate.fields,
  id: ID,
  packageName: Schema.String,
  packageVersion: Schema.String,
  enabled: Schema.Boolean,
  version: Version,
  created: Schema.Number,
  report: Report.pipe(optional),
  scope: Scope.pipe(optional),
  panel: Panel.pipe(optional),
})
export interface Info extends Schema.Schema.Type<typeof Info> {}
export const Entry = Schema.Struct({
  ...Info.fields,
  runtime: Schema.Literals(["disabled", "pending", "active", "failed"]),
  error: Schema.String.pipe(optional),
})
export const Review = Schema.Struct({
  ...Candidate.fields,
  packageName: Schema.String,
  packageVersion: Schema.String,
  files: Schema.Array(Schema.String),
  bytes: Schema.Number,
  panel: Panel.pipe(optional),
  supportsServerScope: Schema.Boolean.pipe(optional),
  dependencies: Schema.Array(Schema.String),
})
export const Control = Schema.Struct({ expectedVersion: Version, enabled: Schema.Boolean })
export const Expected = Schema.Struct({ expectedVersion: Version })
const Updated = ephemeral({ type: "creator.plugin.updated", schema: { pluginID: ID } })
export const Event = { Updated, Definitions: inventory(Updated) }
