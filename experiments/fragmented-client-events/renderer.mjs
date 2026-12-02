import { make } from "./client.mjs"

const encoder = new TextEncoder()

// Generate the wire chunks and the expected payload before timing the subscription.
function prepare(scenario) {
  const small = scenario === "small"
  const count = small ? 16384 : scenario === "medium" ? 8 : 1
  const size = small ? 96 : scenario === "medium" ? 1024 * 1024 : 12 * 1024 * 1024
  const payload = "abcdefghijklmnop".repeat(size / 16)
  if (scenario === "http") return { parts: [], count, payload, http: true }
  const block = encoder.encode(
    `id: bench\r\ndata: ${JSON.stringify({ type: "test.output", data: { output: payload } })}\r\n\r\n`,
  )
  const parts = []
  const chunkBytes = small ? block.length : 64 * 1024
  for (let i = 0; i < block.length; i += chunkBytes) parts.push(block.subarray(i, i + chunkBytes))
  return { parts, count, payload, http: false }
}

function subscription({ parts, count, payload, http }) {
  const chunks = parts.length * count
  let cursor = 0
  let activity = 0
  let received = 0
  let metadata = 0
  const client = make({
    baseUrl: location.origin,
    fetch: http
      ? globalThis.fetch
      : () =>
          Promise.resolve(
            new Response(
              new ReadableStream({
                pull(controller) {
                  if (cursor === chunks) controller.close()
                  else controller.enqueue(parts[cursor++ % parts.length])
                },
              }),
              { headers: { "content-type": "text/event-stream" } },
            ),
          ),
  })
  return async () => {
    let elapsedMs
    let cpuMs
    const cpu = window.rendererCpuMicros()
    const start = performance.now()
    for await (const event of client.event.subscribe({
      onActivity: () => activity++,
      onSseEvent: (fields) => {
        if (fields.id !== "bench") throw Error("Lost event ID")
        metadata++
      },
    })) {
      if (event.type !== "test.output" || event.data.output !== payload) throw Error("Event payload changed")
      if (++received === count) {
        elapsedMs = performance.now() - start
        cpuMs = (window.rendererCpuMicros() - cpu) / 1000
      }
    }
    if (!Number.isFinite(cpuMs) || cpuMs < 0) throw Error("Invalid renderer CPU reading")
    if (received !== count || metadata !== count || (http ? !activity : activity !== chunks))
      throw Error("Unexpected stream counts")
    return { elapsedMs, cpuMs, events: received, activity, payloadBytes: count * payload.length }
  }
}

const warm = prepare("small")
await subscription({ ...warm, count: 256 })()
const input = prepare(new URL(location.href).searchParams.get("scenario"))
const run = subscription(input)
window.gc()
window.measure = async (repeats = 1) => {
  if (repeats === 1) return run()
  const cpu = window.rendererCpuMicros()
  const start = performance.now()
  let activity = 0
  for (let i = 0; i < repeats; i++) {
    const sample = await subscription(input)()
    activity += sample.activity
  }
  return {
    elapsedMs: performance.now() - start,
    cpuMs: (window.rendererCpuMicros() - cpu) / 1000,
    activity,
    events: input.count * repeats,
    payloadBytes: input.count * repeats * input.payload.length,
  }
}
