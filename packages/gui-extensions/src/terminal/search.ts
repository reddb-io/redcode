export type TerminalHit = { row: number; start: number; end: number }

export function findInTerminal(buffer: {
  readonly length: number
  getLine(row: number): { translateToString(trim: boolean): string } | undefined
}, query: string) {
  const hits: TerminalHit[] = []
  if (!query) return hits
  const pattern = new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "giu")
  for (let row = 0; row < buffer.length; row++) {
    const text = buffer.getLine(row)?.translateToString(true)
    if (!text) continue
    for (const match of text.matchAll(pattern)) {
      hits.push({ row, start: match.index, end: match.index + match[0].length })
    }
  }
  return hits
}

export function nextHit(count: number, position: number, direction: number) {
  return count ? (position + direction + count) % count : -1
}
