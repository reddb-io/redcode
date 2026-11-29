import { expect, test } from "bun:test"
import { ExecutionCapability } from "@opencode/schema/execution-capability"
import { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import path from "node:path"
import { nativeExecutionDetails, operationalCapabilityOptions } from "../src/feature-plugins/system/agent-tools"

test("formats plugin provenance and execution target for the capability dialog", () => {
  const options = operationalCapabilityOptions([
    ExecutionCapability.Info.make({
      id: ExecutionCapability.ID.make("desktop:test"),
      name: "Desktop control",
      kind: "desktop",
      source: "managed",
      status: "ready",
      risk: "privileged",
      target: { type: "worker", id: "worker-1", name: "Build workstation" },
      provider: { type: "plugin", id: "computer-use", name: "Computer Use" },
      operations: ["desktop.observe", "desktop.interact"],
    }),
  ])

  expect(options).toHaveLength(1)
  expect(options[0]).toMatchObject({ title: "Desktop control", category: "desktop", footer: "ready" })
  expect(options[0]?.details).toEqual([
    "worker · Build workstation",
    "Source: managed",
    "Plugin: Computer Use",
    "Operations: desktop.observe, desktop.interact",
  ])
})

test("accepts the empty inventory returned for older servers", () => {
  expect(operationalCapabilityOptions([])).toEqual([])
})

test("shows account, host and elapsed wait alongside a rerouted turn", () => {
  const run = Harness.Run.make({
    id: "run",
    driver: "codex",
    directory: AbsolutePath.make(path.resolve(".")),
    state: "running",
    createdAt: "2026-11-28T00:00:00Z",
    queued: 0,
    capabilities: { steer: true, interrupt: true, resume: true },
    model: "selected-model",
  })
  expect(nativeExecutionDetails(run)).toEqual([])
  expect(
    nativeExecutionDetails(
      {
        ...run,
        account: { label: "Work", method: "chatgpt" },
        host: "host-one",
        wait: { kind: "mcp", since: 1_000, operation: "project tools" },
        modelReroute: { from: "selected-model", to: "fallback-model", turn: "turn-a" },
      },
      undefined,
      4_200,
    ),
  ).toEqual([
    "Work (ChatGPT)",
    "host-one",
    "Waiting for MCP startup · project tools · 3s",
    "Codex used fallback-model. Selected model: selected-model.",
  ])
})
