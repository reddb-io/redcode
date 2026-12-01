import { Effect, Stream } from "effect"
import { fromWritable } from "@effect/platform-node/NodeSink"
import { open } from "node:fs/promises"
import type { Writable } from "node:stream"

/** Read the requested file window into one buffer, including when capture has not reached its end. */
export const readOutputRange = (file: string, start: number, length: number) =>
  Effect.promise(async () => {
    if (length <= 0) return Buffer.alloc(0)
    try {
      const handle = await open(file, "r")
      try {
        const buffer = Buffer.allocUnsafe(length)
        let offset = 0
        while (offset < length) {
          const { bytesRead } = await handle.read(buffer, offset, length - offset, start + offset)
          if (bytesRead === 0) break
          offset += bytesRead
        }
        return buffer.subarray(0, offset)
      } finally {
        await handle.close()
      }
    } catch {
      return Buffer.alloc(0)
    }
  })

/** Capture process output without keeping a second copy of its contents in memory. */
export function writeOutput<E>(
  source: Stream.Stream<Uint8Array, E>,
  output: Writable,
  onChunk: (chunk: Uint8Array) => void,
) {
  return source.pipe(
    Stream.tap((chunk) => Effect.sync(() => onChunk(chunk))),
    Stream.run(fromWritable({ evaluate: () => output, onError: (error) => error })),
    Effect.ensuring(Effect.sync(() => output.destroy())),
  )
}
