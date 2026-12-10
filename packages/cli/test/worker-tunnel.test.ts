import { describe, expect, test } from "bun:test"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import {
  readTunnelTokenFile,
  startTunnelHealthServer,
  writeTunnelTokenFile,
} from "../src/workers/tunnel-client"

describe("worker tunnel client utilities", () => {
  test("persists and reloads scoped tunnel reconnect credentials atomically", async () => {
    await using dir = await tmpdir()
    const file = path.join(dir.path, "nested", "worker-token.json")
    expect(await readTunnelTokenFile(file)).toBeUndefined()

    await writeTunnelTokenFile(file, {
      coordinator: "https://coord.lan:35555",
      workerId: "rpi-01",
      token: "scoped-token-abc",
    })
    expect(await readTunnelTokenFile(file)).toEqual({
      coordinator: "https://coord.lan:35555",
      workerId: "rpi-01",
      token: "scoped-token-abc",
    })
  })

  test("serves Kubernetes /healthz and /readyz reflecting live tunnel connectivity", async () => {
    const state = { connected: false, workerId: undefined as string | undefined }
    const health = startTunnelHealthServer(0, () => state)
    try {
      const live1 = await fetch(`http://127.0.0.1:${health.port}/healthz`)
      expect(live1.status).toBe(200)
      expect(await live1.json()).toEqual({ ok: true, connected: false, workerId: null })

      const ready1 = await fetch(`http://127.0.0.1:${health.port}/readyz`)
      expect(ready1.status).toBe(503)

      state.connected = true
      state.workerId = "rpi-01"
      const ready2 = await fetch(`http://127.0.0.1:${health.port}/readyz`)
      expect(ready2.status).toBe(200)
      expect(await ready2.json()).toEqual({ ok: true, connected: true, workerId: "rpi-01" })

      const missing = await fetch(`http://127.0.0.1:${health.port}/other`)
      expect(missing.status).toBe(404)
    } finally {
      health.stop()
    }
  })
})
