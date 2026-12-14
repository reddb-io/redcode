import { expect, test } from "bun:test"
import { EventEmitter } from "node:events"
import type { WebContents } from "electron"
import { createKeepAwake } from "./keep-awake"

test.each(["destroyed", "render-process-gone", "did-navigate", "idle", "shutdown"])(
  "a renderer releases its claim once on %s and other windows keep theirs",
  (event) => {
    const first = new EventEmitter() as WebContents
    const second = new EventEmitter() as WebContents
    const active = new Set<number>()
    let started = 0
    const awake = createKeepAwake({
      start(type) {
        expect(type).toBe("prevent-app-suspension")
        active.add(++started)
        return started
      },
      isStarted: (id) => active.has(id),
      stop: (id) => active.delete(id),
    })
    awake.set(true, first)
    awake.set(true, first)
    awake.set(true, second)
    expect(started).toBe(1)
    expect(first.listenerCount("destroyed")).toBe(1)
    if (event === "idle") awake.set(false, first)
    else if (event === "shutdown") awake.releaseAll()
    else first.emit(event)
    expect(first.eventNames()).toEqual([])
    expect(active.size).toBe(event === "shutdown" ? 0 : 1)
    awake.set(false, second)
    expect(active.size).toBe(0)
    expect(second.eventNames()).toEqual([])
  },
)
