// Keep session lookup literal. In particular, "_" and "%" are common in identifiers and file names.
export function sessionWords(value: string) {
  return [...new Set(normalize(value).split(/\s+/).filter(Boolean))]
}

function normalize(value: string) {
  return value.toLowerCase().replace(/[‘’]/g, "'").replaceAll("\\", "/")
}

type Searchable = {
  id: string
  agent?: string
  location: { directory: string }
  metadata?: Record<string, unknown>
}

export function sessionSearchText(session: Searchable, title: string, project?: string) {
  const group = session.metadata?.["redcode.threadGroup"]
  return normalize(
    [
      title,
      project,
      session.location.directory,
      session.agent,
      typeof group === "string" ? group : "",
      session.id,
    ].join("\n"),
  )
}

export function sessionMatches(words: readonly string[], session: Searchable, title: string, project?: string) {
  if (words.length === 1 && words[0]!.startsWith("ses_") && words[0]!.length > 20)
    return session.id.toLowerCase() === words[0]
  const text = sessionSearchText(session, title, project)
  return words.every((word) => text.includes(word))
}
