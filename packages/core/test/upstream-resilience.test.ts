import { describe, expect, test } from "bun:test"
import { AIError, RateLimitError } from "@opencode/ai"
import { McpPool } from "../src/mcp/pool"
import { isEncryptedPdf, MEDIA_MIMES } from "../src/tool/read-filesystem"
import { exhausted } from "../src/session/runner/retry"

describe("upstream resilience improvements", () => {
  test("remote MCP connection pooling defaults on and respects pool: false opt-out", () => {
    expect(
      McpPool.eligible({
        type: "remote",
        url: "https://mcp.example.com/sse",
        oauth: false,
        protocol: "2026-07-28",
      } as never),
    ).toBeTrue()

    expect(
      McpPool.eligible({
        type: "remote",
        url: "https://mcp.example.com/sse",
        oauth: false,
        protocol: "2026-07-28",
        pool: false,
      } as never),
    ).toBeFalse()
  })

  test("detects password-protected PDFs and supports Gemini native audio/video MIME types", () => {
    const encrypted = new TextEncoder().encode("%PDF-1.7\n1 0 obj\n<< /Encrypt 2 0 R >>\nendobj\n")
    const plain = new TextEncoder().encode("%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n")
    expect(isEncryptedPdf(encrypted)).toBeTrue()
    expect(isEncryptedPdf(plain)).toBeFalse()
    expect(MEDIA_MIMES.has("audio/mpeg")).toBeTrue()
    expect(MEDIA_MIMES.has("audio/wav")).toBeTrue()
    expect(MEDIA_MIMES.has("video/mp4")).toBeTrue()
    expect(MEDIA_MIMES.has("video/webm")).toBeTrue()
  })

  test("classifies plan limit reset errors as quota exhaustion without retry loops", () => {
    const now = Date.parse("2026-12-12T12:00:00Z")
    const cause = new AIError({
      reason: new RateLimitError({
        message: "You've hit your limit. Your plan resets at 2026-12-12T18:00:00Z",
      }),
    })
    const info = exhausted(cause, now)
    expect(info).toBeDefined()
    expect(info?.quota).toBeTrue()
    expect(info?.until).toBe(Date.parse("2026-12-12T18:00:00Z"))
  })
})
