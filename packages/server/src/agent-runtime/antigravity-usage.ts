import { type Harness } from "@opencode/schema/harness"
import { z } from "zod"

/** The first `agy` release that supports `agy usage --json`. */
export const ANTIGRAVITY_USAGE_MIN_VERSION = "1.5.22"
/** The first `agy acp` release that opens every model to all ACP clients. */
export const ANTIGRAVITY_OPEN_MODEL_ACCESS_VERSION = "1.5.1"
/** The first `agy acp` release that natively steers a running turn with a follow-up prompt. */
export const ANTIGRAVITY_PROMPT_STEERING_VERSION = "1.5.0"

export function parseAntigravityVersion(version: string | null | undefined): readonly [number, number, number] | undefined {
  const match = /(?:^|[^0-9])(?:v|agy_acp_server_)?(\d+)\.(\d+)\.(\d+)/u.exec(version?.trim() ?? "")
  if (!match) return undefined
  return [Number(match[1]), Number(match[2]), Number(match[3])]
}

export function compareAntigravityVersion(
  left: string | null | undefined,
  right: string,
): number | undefined {
  const parsedLeft = parseAntigravityVersion(left)
  const parsedRight = parseAntigravityVersion(right)
  if (!parsedLeft || !parsedRight) return undefined
  for (let index = 0; index < 3; index++) {
    const diff = parsedLeft[index]! - parsedRight[index]!
    if (diff !== 0) return diff
  }
  return 0
}

export function antigravityVersionAtLeast(version: string | null | undefined, minimum: string): boolean {
  const cmp = compareAntigravityVersion(version, minimum)
  return cmp !== undefined && cmp >= 0
}

const UsageBucketSchema = z.object({
  id: z.string(),
  name: z.string().optional(),
  window: z.string().optional(),
  remaining_fraction: z.number().optional(),
  reset_time: z.string().optional(),
})

const UsageOutputSchema = z.object({
  status: z.string(),
  command: z.object({
    name: z.literal("usage"),
    data: z.object({
      groups: z.array(
        z.object({
          name: z.string().optional(),
          buckets: z.array(UsageBucketSchema).optional(),
        }),
      ),
    }),
  }),
})

const WINDOW_LABELS: Record<string, { label: string; fallbackWindow: "five_hour" | "seven_day" }> = {
  "5h": { label: "5-hour", fallbackWindow: "five_hour" },
  weekly: { label: "Weekly", fallbackWindow: "seven_day" },
}

function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.max(0, Math.min(100, Math.round(value * 10) / 10))
}

function normalizeResetIso(raw: string | undefined): string {
  if (!raw) return new Date(0).toISOString()
  const ms = Date.parse(raw)
  // An untouched bucket reports the Unix epoch: keep valid ISO without crashing UI formatters.
  if (!Number.isFinite(ms) || ms <= 0) return ""
  return new Date(ms).toISOString()
}

/**
 * Parses official `agy usage --json` output into Redcode's `Harness.Provider["limits"]`.
 * Groups such as Gemini and Claude/GPT are metered separately by Antigravity.
 */
export function parseAntigravityUsageLimits(stdout: string): NonNullable<Harness.Provider["limits"]> | undefined {
  let raw: unknown
  try {
    raw = JSON.parse(stdout.trim())
  } catch {
    return undefined
  }
  const parsed = UsageOutputSchema.safeParse(raw)
  if (!parsed.success || parsed.data.status !== "SUCCESS") return undefined

  const limits: Array<NonNullable<Harness.Provider["limits"]>[number]> = []
  for (const group of parsed.data.command.data.groups) {
    const groupName = group.name?.trim()
    for (const bucket of group.buckets ?? []) {
      const fraction = bucket.remaining_fraction
      if (fraction === undefined || !Number.isFinite(fraction)) continue
      const windowMeta = WINDOW_LABELS[bucket.window ?? ""]
      const used = clampPercent((1 - fraction) * 100)
      const resetsAt = normalizeResetIso(bucket.reset_time) || new Date().toISOString()
      if (groupName) {
        const label = windowMeta?.label ?? (bucket.name?.trim() || "Quota")
        limits.push({
          window: "model",
          model: `${groupName} · ${label}`,
          used,
          resetsAt,
        })
      } else if (windowMeta) {
        limits.push({
          window: windowMeta.fallbackWindow,
          used,
          resetsAt,
        })
      } else {
        limits.push({
          window: "model",
          model: bucket.name?.trim() || bucket.id,
          used,
          resetsAt,
        })
      }
    }
  }
  return limits.length > 0 ? limits : undefined
}
