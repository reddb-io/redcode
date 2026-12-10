export * as AutonomousReview from "./autonomous.js"

import { Review } from "@opencode/schema/review"
import { Option, Schema } from "effect"

export type Target =
  | { readonly kind: "uncommitted" }
  | { readonly kind: "pr_url"; readonly value: string }
  | { readonly kind: "pr_number"; readonly value: string }
  | { readonly kind: "commit"; readonly value: string }
  | { readonly kind: "branch"; readonly value: string }

export function parseReviewTarget(raw?: string): Target {
  const value = raw?.trim() ?? ""
  if (!value) return { kind: "uncommitted" }
  if (/^https?:\/\/[^/\s]+\/.+\/pull\/\d+/i.test(value)) return { kind: "pr_url", value }
  if (/^#?\d+$/.test(value)) return { kind: "pr_number", value: value.replace(/^#/, "") }
  if (/^[0-9a-f]{7,40}$/i.test(value)) return { kind: "commit", value }
  return { kind: "branch", value }
}

function targetInspectionSteps(target: Target, repo?: string) {
  const repoFlag = repo ? ` --repo ${repo}` : ""
  if (target.kind === "uncommitted") {
    return [
      "1. Run `git diff` (unstaged), `git diff --cached` (staged), and `git status --short` (untracked files).",
      "2. Read the full contents of every modified or new file before forming conclusions.",
    ].join("\n")
  }
  if (target.kind === "pr_url" || target.kind === "pr_number") {
    return [
      `1. Run \`gh pr view ${target.value}${repoFlag} --json number,title,body,author,baseRefName,headRefName,headRefOid,files,statusCheckRollup\`.`,
      `2. Run \`gh pr diff ${target.value}${repoFlag}\` to inspect all changed hunks.`,
      "3. Read full surrounding files in the checkout (or inspect base/head context) before flagging any bug.",
    ].join("\n")
  }
  if (target.kind === "commit") {
    return [
      `1. Run \`git show ${target.value}\` to inspect commit metadata and diff.`,
      "2. Read the full modified files to verify surrounding invariants.",
    ].join("\n")
  }
  return [
    `1. Run \`git diff ${target.value}...HEAD\` and \`git log --oneline ${target.value}...HEAD\`.`,
    "2. Read the full modified files before flagging any bug.",
  ].join("\n")
}

export function buildReviewPrompt(input: {
  readonly target: Target
  readonly repo?: string
  readonly post?: boolean
  readonly interactive?: boolean
  readonly focus?: string
}) {
  const targetLabel = input.target.kind === "uncommitted" ? "uncommitted changes" : input.target.value
  const sections = [
    `Perform an autonomous, evidence-backed code review for: ${targetLabel}.`,
    "",
    "## Step 1 — Gather Full Context",
    targetInspectionSteps(input.target, input.repo),
    "",
    "## Step 2 — Evaluate Rigorously",
    "- Primary focus: real bugs, logic/edge-case errors, race conditions, broken error handling, and security issues.",
    "- Only report issues you have verified against the full file context. Never invent hypothetical problems or nitpick formatting.",
    "- Check behavioral regressions and missing verification for risky changes.",
    ...(input.focus ? [`- Additional focus requested: ${input.focus}`] : []),
    "",
    "## Step 3 — Structured Output & Human Controls",
    ...(input.interactive
      ? [
          "- When reviewing multiple files or reporting findings, consider using `present_view` to show a compact HTML summary card (verdict badge, risk level, and findings table) alongside your markdown response.",
        ]
      : []),
    ...(input.post
      ? [
          "- Before posting ANY comment or review externally to GitHub (`gh pr review` / `gh pr comment`), you MUST call `checkpoint` with the exact verdict, checklist, files, and proposed review body so a human approves before publishing. Only publish if the checkpoint decision is `approve`.",
        ]
      : [
          "- Do NOT modify files or post external GitHub reviews/comments automatically; keep this review strictly read-only.",
        ]),
    "- End your response with a single fenced `review-report` JSON block matching this exact shape:",
    "```json review-report",
    JSON.stringify(
      {
        target: targetLabel,
        verdict: "approve | request_changes | comment",
        risk: "critical | high | medium | low | info",
        summary: "Concise 1-3 sentence review summary",
        findings: [
          {
            severity: "high",
            file: "path/to/file.ts",
            line: 42,
            title: "Short bug title",
            detail: "Concrete scenario and why it fails",
            suggestion: "Specific minimal fix",
          },
        ],
        testsVerified: true,
      },
      null,
      2,
    ),
    "```",
  ]
  return sections.join("\n")
}

export function buildWatchPrompt(input: { readonly repo?: string; readonly post?: boolean; readonly focus?: string }) {
  const repoFlag = input.repo ? ` --repo ${input.repo}` : ""
  return [
    `Autonomous PR Review Watch${input.repo ? ` (${input.repo})` : ""}:`,
    "",
    `1. Run \`gh pr list${repoFlag} --state open --json number,title,url,headRefOid,isDraft,updatedAt --limit 20\`.`,
    "2. Ignore draft PRs and ignore any PR whose `(number, headRefOid)` was already reviewed earlier in this conversation.",
    "3. If no new or updated PRs require review, reply concisely: `No new or updated pull requests to review.` and stop.",
    "4. For each new or updated PR, inspect `gh pr view` + `gh pr diff` and read full modified files in the checkout.",
    "5. Produce concrete, high-signal findings (bugs, security, edge cases, regressions) and a fenced `review-report` JSON block.",
    ...(input.focus ? [`6. Extra focus: ${input.focus}`] : []),
    ...(input.post
      ? [
          "7. Before running `gh pr review` or `gh pr comment`, ALWAYS pause with `checkpoint` summarizing the verdict and exact comment body so the user approves first.",
        ]
      : ["7. Keep this run strictly read-only (do not post to GitHub unless the user explicitly asks)."]),
  ].join("\n")
}

const REPORT_BLOCK = /```(?:json\s+review-report|review-report)\s*([\s\S]*?)```/i

export function extractReviewReport(text: string): Review.Report | undefined {
  const match = REPORT_BLOCK.exec(text)
  if (!match?.[1]) return undefined
  const parsed = (() => {
    try {
      return JSON.parse(match[1].trim()) as unknown
    } catch {
      return undefined
    }
  })()
  if (parsed === undefined) return undefined
  const decoded = Schema.decodeUnknownOption(Review.Report)(parsed)
  return Option.isSome(decoded) ? decoded.value : undefined
}

export function reviewExitCode(report: Review.Report | undefined): number {
  if (!report) return 0
  if (report.verdict === "request_changes") return 2
  if (report.findings.some((finding) => finding.severity === "critical")) return 2
  return 0
}
