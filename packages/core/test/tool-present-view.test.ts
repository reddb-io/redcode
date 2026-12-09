import { describe, expect, test } from "bun:test"
import { Schema } from "effect"
import { PresentViewTool } from "../src/tool/plugin/present-view.js"
import { CheckpointTool } from "../src/tool/plugin/checkpoint.js"

describe("present_view tool", () => {
  test("accepts bounded inline HTML and rejects oversized payloads", () => {
    const ok = PresentViewTool.validateHtmlSize("<svg><circle r='10'/></svg>")
    expect(ok.ok).toBe(true)
    expect(ok.bytes).toBeGreaterThan(0)

    const huge = PresentViewTool.validateHtmlSize("x".repeat(PresentViewTool.MAX_HTML_BYTES + 1))
    expect(huge.ok).toBe(false)
    if (!huge.ok) expect(huge.message).toContain(String(PresentViewTool.MAX_HTML_BYTES))
  })

  test("validates height bounds via Effect Schema", () => {
    const valid = Schema.decodeUnknownSync(PresentViewTool.Input)({
      title: "Architecture",
      summary: "Service map",
      html: "<div>ok</div>",
      height: 400,
    })
    expect(valid.height).toBe(400)

    expect(() =>
      Schema.decodeUnknownSync(PresentViewTool.Input)({
        title: "Too tall",
        html: "<div>ok</div>",
        height: 2000,
      }),
    ).toThrow()
  })
})

describe("checkpoint tool", () => {
  test("formats approval, change request, and rejection summaries for the model", () => {
    expect(CheckpointTool.toModelContent("Deploy staging", "approve")).toBe(
      'User approved checkpoint "Deploy staging".',
    )
    expect(CheckpointTool.toModelContent("Deploy staging", "request_changes", "Add rollback step")).toBe(
      'User requested changes on checkpoint "Deploy staging". Note: Add rollback step',
    )
    expect(CheckpointTool.toModelContent("Deploy staging", "reject", "Hold off")).toBe(
      'User rejected checkpoint "Deploy staging". Note: Hold off',
    )
  })
})
