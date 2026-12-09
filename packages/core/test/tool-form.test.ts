import { describe, expect, test } from "bun:test"
import { FormTool } from "../src/tool/plugin/form.js"

describe("FormTool", () => {
  test("rejects fields that appear to ask for credentials or secrets", () => {
    const hit = FormTool.hasCredentialField([
      { key: "workers", type: "integer", title: "Workers" },
      { key: "github_token", type: "string", title: "GitHub Token" },
    ])
    expect(hit?.key).toBe("github_token")
    expect(
      FormTool.hasCredentialField([
        { key: "concurrency", type: "integer", title: "Concurrency", minimum: 1, maximum: 8 },
        { key: "dry_run", type: "boolean", title: "Dry run", default: true },
      ]),
    ).toBeUndefined()
  })

  test("formats submitted typed answers into concise model-readable lines", () => {
    const content = FormTool.toModelContent(
      "K8s PR Reviewer",
      [
        { key: "concurrency", type: "integer", title: "Max parallel reviews" },
        { key: "post_comments", type: "boolean", title: "Post inline comments" },
        {
          key: "targets",
          type: "multiselect",
          title: "Worker tags",
          options: [
            { value: "k8s-pi", label: "K8s Raspberry Pi" },
            { value: "heavy-pc", label: "Heavy PC" },
          ],
        },
      ],
      {
        concurrency: 4,
        post_comments: true,
        targets: ["k8s-pi"],
      },
    )
    expect(content).toBe(
      [
        'User submitted form "K8s PR Reviewer":',
        "- Max parallel reviews (concurrency): 4",
        "- Post inline comments (post_comments): true",
        "- Worker tags (targets): k8s-pi",
      ].join("\n"),
    )
  })
})
