import type { HarnessProvider } from "@opencode/client/promise"

type Limit = NonNullable<HarnessProvider["limits"]>[number]
export type LimitTarget = {
  driver: HarnessProvider["driver"]
  provider: string
  window: Limit["window"]
  model?: string
}

export type UsageSettings = {
  days?: number
  project?: string
  hiddenActivity?: readonly string[]
  hiddenCosts?: readonly string[]
  limits?: boolean
  target?: LimitTarget
}

export function limitTarget(provider: HarnessProvider, limit: Limit): LimitTarget {
  return {
    driver: provider.driver,
    provider: provider.id ?? provider.driver,
    window: limit.window,
    model: limit.model,
  }
}

export function limitName(limit: Limit) {
  switch (limit.window) {
    case "five_hour":
      return "5-hour limit"
    case "seven_day":
      return "Weekly limit"
    case "seven_day_opus":
      return "Weekly Opus limit"
    case "seven_day_sonnet":
      return "Weekly Sonnet limit"
    case "model":
      return limit.model ? limit.model + " limit" : "Model limit"
  }
}

export function limitReset(value: string) {
  const time = Date.parse(value)
  if (!Number.isFinite(time)) return "Reset time unavailable"
  return "Resets " + new Date(time).toISOString().slice(0, 16).replace("T", " ") + " UTC"
}

export function limitRows(providers: readonly HarnessProvider[], target?: LimitTarget) {
  const rows = providers.flatMap((provider) =>
    (provider.limits ?? []).map((limit) => {
      const key = limitTarget(provider, limit)
      return {
        ...key,
        label: provider.label || key.provider,
        name: limitName(limit),
        reset: limitReset(limit.resetsAt),
        used: Math.max(0, Math.min(100, limit.used)),
        selected:
          target?.driver === key.driver &&
          target.provider === key.provider &&
          target.window === key.window &&
          target.model === key.model,
      }
    }),
  )
  return rows.sort((a, b) => Number(b.selected) - Number(a.selected))
}
