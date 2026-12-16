// Keep page text separate from the user's draft until they explicitly copy context.
export const contextLimit = 4096
export const quoteLimit = 2048

export function sourceLabel(url: string) {
  return /^https?:\/\//i.test(url) ? url.split(/[?#]/, 1)[0] : ""
}

function quoted(lines: string) {
  return lines
    .replace(/\r\n?/g, "\n")
    .split("\n")
    .map((line) => "> " + line)
    .join("\n")
}

export function noteCapacity(quotes: string[]) {
  return contextLimit - quotes.reduce((used, text) => used + quoted(text).length + 2, 0)
}

export function contextText(url: string, quotes: string[], note: string) {
  return [sourceLabel(url), ...quotes.map(quoted), note.trim()].filter(Boolean).join("\n\n")
}
