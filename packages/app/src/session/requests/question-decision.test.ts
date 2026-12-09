import { describe, expect, test } from "bun:test"
import { replyToQuestionDecisions } from "./question-decision"

describe("replyToQuestionDecisions", () => {
  test("validates and delivers selected options directly through DS DecisionInteraction without A2UI", async () => {
    const delivered: Array<Record<string, unknown>> = []
    await replyToQuestionDecisions({
      formID: "frm_decision",
      fields: [
        {
          index: 0,
          optionId: "slot-queue",
          field: {
            key: "q0",
            type: "string",
            title: "Workers",
            description: "How should worker jobs be scheduled?",
            options: [
              { value: "slot-queue", label: "Slot queue" },
              { value: "single-batch", label: "Single batch" },
            ],
          },
        },
      ],
      answer: { q0: "slot-queue" },
      submitLabel: "Submit",
      errorLabel: "Request failed",
      deliver: async (value) => {
        delivered.push(value)
      },
    })
    expect(delivered).toEqual([{ q0: "slot-queue" }])
  })

  test("rejects an option that is not part of the decision contract", async () => {
    await expect(
      replyToQuestionDecisions({
        formID: "frm_decision",
        fields: [
          {
            index: 0,
            optionId: "unknown-choice",
            field: {
              key: "q0",
              type: "string",
              title: "Workers",
              description: "How should worker jobs be scheduled?",
              options: [
                { value: "slot-queue", label: "Slot queue" },
                { value: "single-batch", label: "Single batch" },
              ],
            },
          },
        ],
        answer: { q0: "unknown-choice" },
        submitLabel: "Submit",
        errorLabel: "Request failed",
        deliver: async () => {},
      }),
    ).rejects.toThrow("Request failed")
  })
})
