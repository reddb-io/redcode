import type { FileEditorNavigateInput } from "@opencode/client/promise"
import { createSignal } from "solid-js"

export type At = Pick<FileEditorNavigateInput, "path" | "line" | "character">

export function navigationHistory(open: (at: At) => void) {
  const [previous, setPrevious] = createSignal<At[]>([])
  const [next, setNext] = createSignal<At[]>([])
  return {
    previous: () => previous().length > 0,
    next: () => next().length > 0,
    visit(from: At, to: At) {
      setPrevious([...previous().slice(-63), from])
      setNext([])
      open(to)
    },
    move(from: At, forward: boolean) {
      const source = forward ? next() : previous()
      const to = source.at(-1)
      if (!to) return
      if (forward) {
        setNext(source.slice(0, -1))
        setPrevious([...previous(), from])
      } else {
        setPrevious(source.slice(0, -1))
        setNext([...next(), from])
      }
      open(to)
    },
  }
}
