export * as Review from "./review.js"

import { Schema } from "effect"
import { optional } from "./schema.js"

export const Severity = Schema.Literals(["critical", "high", "medium", "low", "info"]).annotate({
  identifier: "Review.Severity",
})
export type Severity = typeof Severity.Type

export const Verdict = Schema.Literals(["approve", "request_changes", "comment"]).annotate({
  identifier: "Review.Verdict",
})
export type Verdict = typeof Verdict.Type

export const Finding = Schema.Struct({
  severity: Severity,
  file: Schema.String.check(Schema.isMinLength(1)),
  line: optional(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
  title: Schema.String.check(Schema.isMinLength(1)),
  detail: Schema.String.check(Schema.isMinLength(1)),
  suggestion: optional(Schema.String),
}).annotate({ identifier: "Review.Finding" })
export interface Finding extends Schema.Schema.Type<typeof Finding> {}

export const Report = Schema.Struct({
  target: Schema.String.check(Schema.isMinLength(1)),
  verdict: Verdict,
  risk: Severity,
  summary: Schema.String.check(Schema.isMinLength(1)),
  findings: Schema.Array(Finding),
  testsVerified: optional(Schema.Boolean),
}).annotate({ identifier: "Review.Report" })
export interface Report extends Schema.Schema.Type<typeof Report> {}
