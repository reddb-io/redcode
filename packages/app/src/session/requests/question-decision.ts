import { createDecisionInteraction } from "@reddb-io/design-system/agents"
import type { FormAnswer, FormStringField } from "@opencode/client/promise"

export async function replyToQuestionDecisions(input: {
  formID: string
  fields: readonly { field: FormStringField; index: number; optionId: string }[]
  answer: FormAnswer
  submitLabel: string
  errorLabel: string
  deliver: (answer: FormAnswer) => Promise<void>
}) {
  const answer = { ...input.answer }
  for (const selection of input.fields) {
    const interaction = createDecisionInteraction(
      {
        id: `${input.formID}_${selection.index}`,
        question: selection.field.description?.trim() || selection.field.title?.trim() || input.submitLabel,
        options: (selection.field.options ?? []).map((option) => ({ id: option.value, label: option.label })),
        submitLabel: input.submitLabel,
      },
      (reply) => {
        answer[selection.field.key] = reply.optionId
      },
    )
    try {
      interaction.select(selection.optionId)
      if (!(await interaction.submit())) throw new Error(input.errorLabel)
    } finally {
      interaction.close()
    }
  }
  return input.deliver(answer)
}
