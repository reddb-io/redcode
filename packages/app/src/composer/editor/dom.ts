function getNodeLength(node: Node): number {
  if (node.nodeType === Node.ELEMENT_NODE && (node as HTMLElement).tagName === "BR") return 1

  return (node.textContent ?? "").replace(/\u200B/g, "").length
}

export function getTextLength(node: Node): number {
  if (node.nodeType === Node.TEXT_NODE) return (node.textContent ?? "").replace(/\u200B/g, "").length

  if (node.nodeType === Node.ELEMENT_NODE && (node as HTMLElement).tagName === "BR") return 1
  let length = 0

  for (const child of Array.from(node.childNodes)) {
    length += getTextLength(child)
  }

  return length
}

export function getCursorPosition(parent: HTMLElement): number {
  const selection = window.getSelection()

  if (!selection || selection.rangeCount === 0) return 0
  const range = selection.getRangeAt(0)

  if (!parent.contains(range.startContainer)) return 0
  const preCaretRange = range.cloneRange()
  preCaretRange.selectNodeContents(parent)
  preCaretRange.setEnd(range.startContainer, range.startOffset)

  return getTextLength(preCaretRange.cloneContents())
}

// A selection belongs to this exact draft. Replacing the prompt (history, send,
// undo or a different tab) automatically invalidates its endpoints.
const selections = new WeakMap<object, { start: number; end: number; backwards: boolean }>()

export function rememberSelection(parent: HTMLElement, prompt: object) {
  const selection = window.getSelection()
  if (!selection?.rangeCount || !parent.contains(selection.anchorNode) || !parent.contains(selection.focusNode)) return
  if (selection.isCollapsed) {
    selections.delete(prompt)
    return
  }
  const range = selection.getRangeAt(0)
  const before = range.cloneRange()
  before.selectNodeContents(parent)
  before.setEnd(range.startContainer, range.startOffset)
  const start = getTextLength(before.cloneContents())
  selections.set(prompt, {
    start,
    end: start + getTextLength(range.cloneContents()),
    backwards: selection.anchorNode === range.endContainer && selection.anchorOffset === range.endOffset,
  })
}

// File chips are rendered outside the editable text. Adding one leaves both
// offsets valid even though the draft store creates a new prompt array.
export function carrySelection(previous: object, next: object) {
  const saved = selections.get(previous)
  if (saved) selections.set(next, saved)
}

export function restoreSelection(parent: HTMLElement, prompt: object, cursor: number) {
  const saved = selections.get(prompt)
  if (!saved) return setCursorPosition(parent, cursor)
  const start = pointAt(parent, saved.start)
  const end = pointAt(parent, saved.end)
  const [anchor, focus] = saved.backwards ? [end, start] : [start, end]
  window.getSelection()?.setBaseAndExtent(anchor.startContainer, anchor.startOffset, focus.startContainer, focus.startOffset)
}

export function setCursorPosition(parent: HTMLElement, position: number) {
  const selection = window.getSelection()
  const range = pointAt(parent, position)
  selection?.removeAllRanges()
  selection?.addRange(range)
}

function pointAt(parent: HTMLElement, position: number) {
  let remaining = position
  let node = parent.firstChild

  while (node) {
    const length = getNodeLength(node)
    const isText = node.nodeType === Node.TEXT_NODE
    const isPill = node.nodeType === Node.ELEMENT_NODE && !!(node as HTMLElement).dataset.mention
    const isBreak = node.nodeType === Node.ELEMENT_NODE && (node as HTMLElement).tagName === "BR"

    if (isText && remaining <= length) {
      const range = document.createRange()
      range.setStart(node, remaining)
      range.collapse(true)
      return range
    }

    if ((isPill || isBreak) && remaining <= length) {
      const range = document.createRange()

      if (remaining === 0) {
        range.setStartBefore(node)
      }

      if (remaining > 0 && isPill) {
        range.setStartAfter(node)
      }

      if (remaining > 0 && isBreak) {
        const next = node.nextSibling

        if (next && next.nodeType === Node.TEXT_NODE) {
          range.setStart(next, 0)
        }

        if (!next || next.nodeType !== Node.TEXT_NODE) {
          range.setStartAfter(node)
        }
      }

      range.collapse(true)
      return range
    }

    remaining -= length
    node = node.nextSibling
  }

  const fallbackRange = document.createRange()
  const last = parent.lastChild

  if (last && last.nodeType === Node.TEXT_NODE) {
    const len = last.textContent ? last.textContent.length : 0
    fallbackRange.setStart(last, len)
  }

  if (!last || last.nodeType !== Node.TEXT_NODE) {
    fallbackRange.selectNodeContents(parent)
  }

  fallbackRange.collapse(false)
  return fallbackRange
}
