import { batch, untrack, type Accessor } from "solid-js"
import type { SetStoreFunction, Store } from "solid-js/store"
import type {
  ComposerAgentPart,
  ComposerFilePart,
  ComposerSkillPart,
  ComposerPersistedState,
  ComposerPrompt,
} from "../types"
import { clonePrompt, isAttachment, promptLength } from "../prompt-parts"

type UndoSnapshot = {
  readonly prompt: ComposerPrompt
  readonly cursor?: number
}

const MAX_UNDO_HISTORY = 64
// Keyed on the per-tab/session store setter so undo/redo survives tab switches and GCs on close.
const undoHistoryByStore = new WeakMap<object, { undo: UndoSnapshot[]; redo: UndoSnapshot[] }>()

function promptSignature(prompt: ComposerPrompt): string {
  return prompt.map((part) => (part.type === "text" ? `t:${part.content}` : `${part.type}:${JSON.stringify(part)}`)).join("\0")
}

function getUndoStacks(key: object) {
  let entry = undoHistoryByStore.get(key)
  if (!entry) {
    entry = { undo: [], redo: [] }
    undoHistoryByStore.set(key, entry)
  }
  return entry
}

export type ComposerStateStore = [
  Store<ComposerPersistedState> | Accessor<Store<ComposerPersistedState>>,
  SetStoreFunction<ComposerPersistedState>,
]

export type ComposerStateStoreInput = ComposerStateStore | Accessor<ComposerStateStore>

export function createComposerEditorActions(input: ComposerStateStoreInput) {
  const tuple = () => (typeof input === "function" ? input() : input)

  const store = () => {
    const value = tuple()[0]

    return typeof value === "function" ? value() : value
  }

  const setStore = () => tuple()[1]

  const clearRetry = () => {
    if (untrack(() => store().retry) !== undefined) setStore()("retry", undefined)
  }

  const recordUndo = (previousPrompt: ComposerPrompt, previousCursor: number | undefined, nextPrompt: ComposerPrompt) => {
    if (promptSignature(previousPrompt) === promptSignature(nextPrompt)) return
    const stacks = getUndoStacks(setStore())
    const last = stacks.undo.at(-1)
    if (!last || promptSignature(last.prompt) !== promptSignature(previousPrompt)) {
      stacks.undo.push({ prompt: clonePrompt(previousPrompt), cursor: previousCursor })
      if (stacks.undo.length > MAX_UNDO_HISTORY) stacks.undo.shift()
    }
    stacks.redo.length = 0
  }

  return {
    get state() {
      return store()
    },
    setPrompt(prompt: ComposerPrompt, cursor?: number) {
      const prev = untrack(() => ({ prompt: store().prompt, cursor: store().cursor }))
      recordUndo(prev.prompt, prev.cursor, prompt)
      // Persisted setters encode on every call, even inside a reactive batch.
      batch(() => setStore()({ prompt, ...(cursor !== undefined ? { cursor } : {}), retry: undefined }))
    },
    undo(): boolean {
      const stacks = getUndoStacks(setStore())
      const prev = stacks.undo.pop()
      if (!prev) return false
      const current = untrack(() => ({ prompt: clonePrompt(store().prompt), cursor: store().cursor }))
      stacks.redo.push(current)
      if (stacks.redo.length > MAX_UNDO_HISTORY) stacks.redo.shift()
      batch(() =>
        setStore()({
          prompt: clonePrompt(prev.prompt),
          cursor: prev.cursor ?? promptLength(prev.prompt),
          retry: undefined,
        }),
      )
      return true
    },
    redo(): boolean {
      const stacks = getUndoStacks(setStore())
      const next = stacks.redo.pop()
      if (!next) return false
      const current = untrack(() => ({ prompt: clonePrompt(store().prompt), cursor: store().cursor }))
      stacks.undo.push(current)
      if (stacks.undo.length > MAX_UNDO_HISTORY) stacks.undo.shift()
      batch(() =>
        setStore()({
          prompt: clonePrompt(next.prompt),
          cursor: next.cursor ?? promptLength(next.prompt),
          retry: undefined,
        }),
      )
      return true
    },
    setCursor(cursor: number) {
      if (untrack(() => store().cursor) === cursor) return
      setStore()("cursor", cursor)
    },
    setMode(mode: "normal" | "shell") {
      if (untrack(() => store().mode === mode && store().retry === undefined)) return
      setStore()({ mode, retry: undefined })
    },
    setText(content: string) {
      const prev = untrack(() => ({ prompt: store().prompt, cursor: store().cursor }))
      const nextPrompt: ComposerPrompt = [
        { type: "text", content, start: 0, end: content.length },
        ...prev.prompt.filter(isAttachment),
      ]
      recordUndo(prev.prompt, prev.cursor, nextPrompt)
      batch(() =>
        setStore()({
          prompt: nextPrompt,
          cursor: content.length,
          retry: undefined,
        }),
      )
    },
    addText(content: string) {
      const prev = untrack(() => ({ prompt: store().prompt, cursor: store().cursor }))
      const cursor = prev.cursor ?? promptLength(prev.prompt)
      const nextPrompt = insertText(prev.prompt, cursor, content)
      recordUndo(prev.prompt, prev.cursor, nextPrompt)
      batch(() =>
        setStore()({
          prompt: nextPrompt,
          cursor: cursor + content.length,
          retry: undefined,
        }),
      )
    },
    // Removes `content` only when it occurs immediately before the cursor, preserving mentions and later text.
    removeTextBefore(content: string) {
      const prev = untrack(() => ({ prompt: store().prompt, cursor: store().cursor }))
      const cursor = prev.cursor ?? promptLength(prev.prompt)
      const prompt = removeTextBefore(prev.prompt, cursor, content)

      if (!prompt) return
      recordUndo(prev.prompt, prev.cursor, prompt)
      batch(() => setStore()({ prompt, cursor: cursor - content.length, retry: undefined }))
    },
    removeContext(key: string) {
      setStore()("context", "items", (items) => items.filter((item) => item.key !== key))
      clearRetry()
    },
    addMention(
      mention: ComposerFilePart | ComposerAgentPart | ComposerSkillPart,
      range?: { start: number; end: number },
    ) {
      const text = store()
        .prompt.map((part) => ("content" in part ? part.content : ""))
        .join("")

      const end = range?.end ?? store().cursor ?? text.length
      const start = range?.start ?? text.slice(0, end).lastIndexOf("@")
      setStore()("prompt", insertMention(store().prompt, start < 0 ? end : start, end, mention))
      setStore()("cursor", (start < 0 ? end : start) + mention.content.length + 1)
      clearRetry()
    },
    removeAttachment(id: string) {
      setStore()("prompt", (parts) => parts.filter((part) => !isAttachment(part) || part.id !== id))
      clearRetry()
    },
  }
}

function insertText(prompt: ComposerPrompt, cursor: number, content: string): ComposerPrompt {
  let position = 0
  let inserted = false

  const parts = prompt.flatMap<ComposerPrompt[number]>((part) => {
    if (isAttachment(part)) return [part]
    const start = position
    position += part.content.length

    if (inserted) return [part]

    if (part.type === "text" && cursor >= start && cursor <= position) {
      inserted = true
      const offset = cursor - start

      return [{ ...part, content: part.content.slice(0, offset) + content + part.content.slice(offset) }]
    }

    if (cursor > start) return [part]
    inserted = true

    return [{ type: "text", content, start: 0, end: 0 }, part]
  })

  if (!inserted) parts.push({ type: "text", content, start: 0, end: 0 })

  return withOffsets(parts)
}

function removeTextBefore(prompt: ComposerPrompt, cursor: number, content: string): ComposerPrompt | undefined {
  const parts = withOffsets(prompt)
  const index = parts.findIndex((item) => item.type === "text" && cursor > item.start && cursor <= item.end)
  const part = parts[index]

  if (!part || isAttachment(part) || !part.content.slice(0, cursor - part.start).endsWith(content)) return
  const offset = cursor - part.start
  const next = { ...part, content: part.content.slice(0, offset - content.length) + part.content.slice(offset) }

  return withOffsets(parts.map((item, position) => (position === index ? next : item)))
}

function insertMention(
  prompt: ComposerPrompt,
  start: number,
  end: number,
  mention: ComposerFilePart | ComposerAgentPart | ComposerSkillPart,
): ComposerPrompt {
  if (start === 0 && end === 0) {
    return withOffsets([mention, { type: "text", content: " ", start: 0, end: 0 }, ...prompt])
  }

  let position = 0

  const parts = prompt.flatMap<ComposerPrompt[number]>((part) => {
    if (isAttachment(part)) return [part]
    const partStart = position
    position += part.content.length

    if (part.type !== "text" || start < partStart || end > position) return [part]
    const before = part.content.slice(0, start - partStart)
    const after = part.content.slice(end - partStart)

    return [
      ...(before ? [{ type: "text" as const, content: before, start: 0, end: 0 }] : []),
      mention,
      { type: "text" as const, content: ` ${after}`, start: 0, end: 0 },
    ]
  })

  return withOffsets(parts)
}

function withOffsets(prompt: ComposerPrompt): ComposerPrompt {
  let offset = 0

  return prompt.map((part) => {
    if (isAttachment(part)) return part
    const next = { ...part, start: offset, end: offset + part.content.length }
    offset = next.end

    return next
  })
}
