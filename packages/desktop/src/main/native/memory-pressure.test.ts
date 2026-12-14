import { expect, test } from "bun:test"
import { memoryPressure } from "./memory-pressure"

test.each([
  [{ total: 1000, free: 101 }, false],
  [{ total: 1000, free: 100 }, true],
  [{ total: 1000, free: 0, available: 450 }, false],
  [{ total: 1000, free: 5, available: 99 }, true],
  [{ total: 0, free: 0 }, false],
] as const)("inactive previews use available RAM and a ten percent threshold for %j", (sample, pressure) => {
  expect(memoryPressure(sample)).toBe(pressure)
})
