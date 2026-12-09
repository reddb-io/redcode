export * as Question from "./question.js"

import { Schema } from "effect"
import { optional } from "./schema.js"

const Option = Schema.Struct({
  label: Schema.String.annotate({ description: "Display text (1-5 words, concise)" }),
  description: Schema.String.annotate({ description: "Explanation of choice" }),
  recommended: Schema.Boolean.pipe(optional).annotate({
    description: "Mark this choice as the recommended default",
  }),
  tradeoff: Schema.String.pipe(optional).annotate({
    description: "Short trade-off or consequence of choosing this option",
  }),
})

const Evidence = Schema.Struct({
  label: Schema.String.annotate({ description: "Short label for the supporting reference" }),
  path: Schema.String.pipe(optional).annotate({ description: "Optional workspace file or symbol reference" }),
  detail: Schema.String.pipe(optional).annotate({ description: "Short factual summary grounding the decision" }),
})

const base = {
  question: Schema.String.annotate({ description: "Complete question" }),
  header: Schema.String.annotate({ description: "Very short label (max 30 chars)" }),
  rationale: Schema.String.pipe(optional).annotate({
    description: "Why this decision matters or what depends on the answer",
  }),
  evidence: Schema.Array(Evidence).pipe(optional).annotate({
    description: "Optional factual references (files, checks, metrics) grounding the options",
  }),
  options: Schema.Array(Option).annotate({ description: "Available choices" }),
  multiple: Schema.Boolean.pipe(optional).annotate({ description: "Allow selecting multiple choices" }),
}

export const Prompt = Schema.Struct(base).annotate({ identifier: "Question.Prompt" })
export interface Prompt extends Schema.Schema.Type<typeof Prompt> {}

export const Answer = Schema.Array(Schema.String).annotate({ identifier: "Question.Answer" })
export type Answer = typeof Answer.Type
