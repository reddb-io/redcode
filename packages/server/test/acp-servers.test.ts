import { expect, test } from "bun:test"
import { mkdir, writeFile } from "node:fs/promises"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { acpServers, sessionServers, withoutProfileServers } from "../src/agent-runtime/acp-servers"
import { resumeSession } from "../src/agent-runtime/acp-resume"

test("a missing resume method permits load, while an uncertain outcome must not retry", async () => {
  for (const code of [-32601, -32000]) {
    const calls: string[] = []
    const loading = new Set<string>()
    const result = resumeSession({
      wire: {
        async request(method, params) {
          calls.push(method)
          if (method === "session/resume") throw Object.assign(new Error("Request failed"), { code })
          expect(loading.has("run")).toBeTrue()
          expect(params).toEqual({ sessionId: "native", cwd: "/repo", mcpServers: [] })
          return { models: { currentModelId: "selected" } }
        },
      },
      driver: "antigravity", runID: "run", sessionId: "native", cwd: "/repo", mcpServers: [],
      capabilities: { resumeSession: true, loadSession: true }, loading,
    })
    if (code === -32601) {
      expect(await result).toEqual({ nativeID: "native", effectiveModel: "selected" })
      expect(calls).toEqual(["session/resume", "session/load"])
    } else {
      await expect(result).rejects.toThrow("Request failed")
      expect(calls).toEqual(["session/resume"])
    }
    expect(loading.size).toBe(0)
  }
})

test("ACP only receives supported transports and explicit public configuration", () => {
  const config = { type: "remote" as const, url: "https://example.org/mcp", oauth: false as const }
  const servers = acpServers(".", [{ name: "test", config }])
  expect(() => sessionServers(servers)).toThrow("does not support HTTP")
  expect(sessionServers(servers, true)).toEqual([{ name: "test", type: "http", url: config.url, headers: [] }])
  for (const extra of [{ url: config.url + "?token=x" }, { headers: { Authorization: "x" } }, { oauth: undefined }]) {
    expect(() => acpServers(".", [{ name: "test", config: { ...config, ...extra } }])).toThrow("private connection")
  }
  const local = { type: "local" as const, command: ["example"] }
  expect(() => acpServers(".", [{ name: "test", config: { ...local, environment: { KEY: "value" } } }])).toThrow("private environment")
  expect(() => acpServers(".", [{ name: "test", config: { ...local, cwd: "elsewhere" } }])).toThrow("workspace")
})

test("Antigravity keeps active profile entries and accepts explicit replacements for disabled entries", async () => {
  await using temp = await tmpdir("redcode-profile-")
  await mkdir(path.join(temp.path, "config"))
  await writeFile(path.join(temp.path, "config", "mcp_config.json"),
    JSON.stringify({ mcpServers: { docs: {}, tools: { disabled: true } } }))
  expect(await withoutProfileServers([{ name: "docs" }, { name: "tools" }], temp.path)).toEqual([{ name: "tools" }])
})
