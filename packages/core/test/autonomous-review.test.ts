import { describe, expect, test } from "bun:test"
import { AutonomousReview } from "../src/review/autonomous.js"

describe("AutonomousReview", () => {
  test("classifies uncommitted, PR URL, PR number, commit SHA, and branch targets", () => {
    expect(AutonomousReview.parseReviewTarget()).toEqual({ kind: "uncommitted" })
    expect(AutonomousReview.parseReviewTarget("   ")).toEqual({ kind: "uncommitted" })
    expect(AutonomousReview.parseReviewTarget("https://github.com/reddb-io/redcode/pull/42")).toEqual({
      kind: "pr_url",
      value: "https://github.com/reddb-io/redcode/pull/42",
    })
    expect(AutonomousReview.parseReviewTarget("#128")).toEqual({ kind: "pr_number", value: "128" })
    expect(AutonomousReview.parseReviewTarget("128")).toEqual({ kind: "pr_number", value: "128" })
    expect(AutonomousReview.parseReviewTarget("a1b2c3d4")).toEqual({ kind: "commit", value: "a1b2c3d4" })
    expect(AutonomousReview.parseReviewTarget("origin/main")).toEqual({ kind: "branch", value: "origin/main" })
  })

  test("gates GitHub publishing behind checkpoint when post=true and stays read-only otherwise", () => {
    const readOnly = AutonomousReview.buildReviewPrompt({
      target: { kind: "pr_number", value: "77" },
      repo: "reddb-io/redcode",
      post: false,
    })
    expect(readOnly).toContain("gh pr view 77 --repo reddb-io/redcode")
    expect(readOnly).toContain("strictly read-only")
    expect(readOnly).not.toContain("MUST call `checkpoint`")

    const withPost = AutonomousReview.buildReviewPrompt({
      target: { kind: "pr_number", value: "77" },
      post: true,
      interactive: true,
      focus: "SQLite concurrency",
    })
    expect(withPost).toContain("MUST call `checkpoint`")
    expect(withPost).toContain("present_view")
    expect(withPost).toContain("SQLite concurrency")
  })

  test("builds recurring PR watch prompts with checkpoint gating and draft filtering", () => {
    const prompt = AutonomousReview.buildWatchPrompt({ repo: "reddb-io/redcode", post: true })
    expect(prompt).toContain("gh pr list --repo reddb-io/redcode")
    expect(prompt).toContain("Ignore draft PRs")
    expect(prompt).toContain("checkpoint")
  })

  test("extracts and validates fenced review-report JSON and computes CI exit codes", () => {
    const output = [
      "Found 1 critical bug in the tunnel auth path.",
      "```json review-report",
      JSON.stringify({
        target: "#42",
        verdict: "request_changes",
        risk: "critical",
        summary: "Missing constant-time comparison on token check.",
        findings: [
          {
            severity: "critical",
            file: "packages/server/src/workers.ts",
            line: 552,
            title: "Timing side-channel",
            detail: "String equality leaks token prefix timing.",
            suggestion: "Use crypto.timingSafeEqual.",
          },
        ],
        testsVerified: true,
      }),
      "```",
    ].join("\n")

    const report = AutonomousReview.extractReviewReport(output)
    expect(report).toBeDefined()
    expect(report?.verdict).toBe("request_changes")
    expect(report?.findings).toHaveLength(1)
    expect(AutonomousReview.reviewExitCode(report)).toBe(2)

    const clean = AutonomousReview.extractReviewReport(
      '```json review-report\n{"target":"#43","verdict":"approve","risk":"low","summary":"Looks solid.","findings":[]}\n```',
    )
    expect(clean?.verdict).toBe("approve")
    expect(AutonomousReview.reviewExitCode(clean)).toBe(0)
    expect(AutonomousReview.extractReviewReport("no json block here")).toBeUndefined()
  })
})
