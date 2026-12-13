import { sessionSearchText, sessionWords } from "@opencode/util/session-search"
import { sessionLabel } from "@/session/title"
import { looksLikeSessionID } from "@/session/search"
import type { HomeSessionRecord } from "./records"

function index(record: HomeSessionRecord) {
  return sessionSearchText(record.session, sessionLabel(record.session), record.projectName)
}

// Prepare the loaded rows once per index revision. Do not let a slower server response
// resurrect a stale title, move the highlighted row or hide a locally known match.
export function homeSearchIndex(records: readonly HomeSessionRecord[]) {
  const local = new Map(records.map((row) => [row.session.id, { row, text: index(row) }]))
  return (query: string, history: readonly HomeSessionRecord[]) => {
    const words = sessionWords(query)
    if (!words.length) return []
    const exact = words.length === 1 && looksLikeSessionID(words[0]!)
    const matches = (row: HomeSessionRecord, text: string) =>
      exact ? row.session.id.toLowerCase() === words[0] : words.every((term) => text.includes(term))
    const result: HomeSessionRecord[] = []
    for (const { row, text } of local.values()) if (matches(row, text)) result.push(row)
    for (const row of history) {
      if (!local.has(row.session.id) && matches(row, index(row))) result.push(row)
    }
    return result
  }
}

export function scheduleHistorySearch<T>(
  load: (signal: AbortSignal) => Promise<T[]>,
  complete: (items: T[], failed: boolean) => void,
  exact: boolean,
) {
  const request = new AbortController()
  const timer = setTimeout(
    async () => {
      try {
        const items = await load(request.signal)
        if (!request.signal.aborted) complete(items, false)
      } catch {
        if (!request.signal.aborted) complete([], true)
      }
    },
    exact ? 0 : 180,
  )
  return () => {
    clearTimeout(timer)
    request.abort()
  }
}
