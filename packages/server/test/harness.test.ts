import { expect, test } from "bun:test"
import { Database } from "bun:sqlite"
import { createHash } from "node:crypto"
import { writeFile, chmod, mkdir } from "node:fs/promises"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { createHarnesses } from "../src/harness"
import { harnessEnvironment } from "../src/harness-wire"
import { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import { Effect, Schema } from "effect"
import { HttpClient, HttpClientResponse } from "effect/unstable/http"
import { App } from "@opencode/core/app"
import { Credential } from "@opencode/core/credential"
import { Integration } from "@opencode/core/integration"
import { codexChatGPT } from "../src/agent-runtime/codex-chatgpt"
import { testEffect } from "../../core/test/lib/effect"
import { PluginTestLayer } from "../../core/test/plugin/fixture"
import { ExecutionCapability } from "@opencode/schema/execution-capability"

const fixture = path.resolve(import.meta.dir, "fixture/harness-process.ts")
async function executable(root: string, driver: Harness.Driver, modelsError = false, source = fixture) {
  const file = path.join(root, driver + (process.platform === "win32" ? ".cmd" : ".sh"))
  await writeFile(
    file,
    process.platform === "win32"
      ? `@"${process.execPath}" "${source}" ${driver} "${path.join(root, "wire.jsonl")}" ${modelsError ? "models-error" : ""} %*\r\n`
      : `#!/bin/sh\nexec '${process.execPath}' '${source}' ${driver} '${path.join(root, "wire.jsonl")}' ${modelsError ? "models-error" : ""} "$@"\n`,
  )
  await chmod(file, 0o700)
  return file
}

testEffect(PluginTestLayer).live("managed Codex resumes after a hard restart with the original account, model, effort and thread", () =>
  Effect.gen(function* () {
    const credentials = yield* Credential.Service
    yield* Effect.promise(async () => {
      await using tmp = await tmpdir("redcode-managed-codex-")
      const state = path.join(tmp.path, "state")
      const source = path.resolve(import.meta.dir, "fixture/codex-multithread-process.ts")
      const app = App.make({ name: "redcode" })
      const model = "gpt-selected"
      const jwt = (sub: string, revision: number) =>
        ["e30", Buffer.from(JSON.stringify({ sub, revision })).toString("base64url"), "fixture"].join(".")
      const hash = (token: string) => createHash("sha256").update(token).digest("hex")
      const value = (sub: string, revision: number, expires = Date.now() + 3600_000) => Credential.OAuth.make({
        type: "oauth",
        methodID: Integration.MethodID.make("chatgpt-token-sharing"),
        access: jwt(sub, revision),
        refresh: "fixture-refresh",
        expires,
        metadata: { clientID: "fixture-client" },
      })
      const save = (sub: string, revision: number, label: string) => Effect.runPromise(credentials.create({
        integrationID: Integration.ID.make("openai"), value: value(sub, revision), label,
      }))
      const original = await save("primary", 1, "Primary")
      let refreshes = 0
      const http = HttpClient.make((request) => Effect.sync(() => {
        if (request.url.endsWith("/token")) {
          refreshes++
          return HttpClientResponse.fromWeb(request, Response.json({ access_token: jwt("primary", 2), refresh_token: "rotated" }))
        }
        return HttpClientResponse.fromWeb(request, Response.json({ models: [{ slug: model, display_name: "Selected", visibility: "list" }] }))
      }))
      const start = () => createHarnesses(state, app, {
        deliver: async () => {}, codexChatGPT: codexChatGPT(credentials, app, http, Effect.runPromise),
      })
      const capture = async () => Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      let service = await start()
      try {
        await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex", false, source) })
        const account = (await service.listWithManaged()).providers.find((provider) => provider.account?.method === "chatgpt-token-sharing")!
        expect(account.label).toBe("ChatGPT · Primary")
        expect((await service.probeInstance(account.id!)).models?.map(({ id }) => id)).toEqual([model])
        const run = await service.open({
          driver: "codex", providerInstanceID: account.id, directory: AbsolutePath.make(tmp.path), model, effort: "high",
        })
        await save("secondary", 1, "Secondary")
        await service.prompt(run.id, { id: "before", text: "before restart", delivery: "queue" })
        await waitForRun(() => service.read(run.id).events.some((event) => event.text.includes("thread-1:before restart")))
        await waitForRun(() => service.read(run.id).run.state === "ready")
        expect(await capture()).toContain(hash(jwt("primary", 1)))
        const busy = await service.open({ driver: "codex", providerInstanceID: account.id, directory: AbsolutePath.make(tmp.path), model })
        await service.prompt(busy.id, { id: "unsettled", text: "hold", delivery: "queue" })
        await waitForRun(() => service.read(busy.id).run.state === "running")

        // Recreate the durable ownership record a Windows service termination leaves behind.
        const database = path.join(state, "harness.sqlite")
        const previous = new Database(database, { readonly: true })
        const owner = previous.query<{ host: string; owner_pid: number; owner_token: string }, [string]>(
          "SELECT host, owner_pid, owner_token FROM harness_process WHERE run=?",
        ).get(run.id)!
        previous.close()
        await service.dispose()
        const lingering = Bun.spawn([process.execPath, "-e", "await Bun.sleep(60000)"])
        try {
          const journal = new Database(database)
          journal.query("DELETE FROM harness_parked WHERE run=?").run(run.id)
          journal.query("INSERT INTO harness_process (run,host,owner_pid,owner_token,child_pid,eligible) VALUES (?,?,?,?,?,0)")
            .run(run.id, owner.host, owner.owner_pid, owner.owner_token, lingering.pid)
          journal.close()
          service = await start()
          const after = { id: "after", text: "after restart", delivery: "queue" } as const
          await expect(service.prompt(run.id, after)).rejects.toThrow("previous Codex process is still exiting")
          expect(service.read(busy.id).run.state).toBe("unknown")
          await expect(service.resume(busy.id)).rejects.toThrow("Confirm that the original process stopped")
          expect(await capture()).not.toContain("after restart")
        } finally {
          lingering.kill()
          await lingering.exited
        }
        await Effect.runPromise(credentials.update(original.id, { value: value("primary", 1, 0) }))
        await service.prompt(run.id, { id: "after", text: "after restart", delivery: "queue" })
        await waitForRun(() => service.read(run.id).events.some((event) => event.text.includes("thread-1:after restart")))
        expect(service.read(run.id).run).toMatchObject({ nativeID: run.nativeID, model, effort: "high", providerInstanceID: account.id })
        expect(refreshes).toBe(1)
        const resumedFrames = (await capture()).trim().split("\n").map((line) => JSON.parse(line))
        const starts = resumedFrames.filter((frame) => frame.method === "thread/start")
        expect(starts).toHaveLength(2)
        expect(starts[0].params.config.model_reasoning_effort).toBe("high")
        expect(starts[1].params.config).not.toHaveProperty("model_reasoning_effort")
        expect(resumedFrames.find((frame) => frame.method === "thread/resume").params).toMatchObject({
          threadId: run.nativeID, model, config: { model_reasoning_effort: "high" },
        })
        const turns = resumedFrames.filter((frame) => frame.method === "turn/start" && frame.params.threadId === run.nativeID)
        expect(turns.map((frame) => frame.params.effort)).toEqual(["high", "high"])
        const inherited = resumedFrames.find((frame) => frame.method === "turn/start" && frame.params.threadId === busy.nativeID)
        expect(inherited.params).toMatchObject({
          effort: "low", collaborationMode: { settings: { reasoning_effort: "low" } },
        })
        expect(service.read(busy.id).run.effort).toBeUndefined()
        expect(resumedFrames.filter((frame) => frame.method === "turn/start").every((frame) => frame.params.model === model)).toBeTrue()
        expect(resumedFrames.filter((frame) => frame.method === "turn/start" && frame.params.input[0].text === "hold")).toHaveLength(1)
        expect(await capture()).toContain(hash(jwt("primary", 2)))
        expect(await capture()).not.toContain(hash(jwt("secondary", 1)))
        expect(await capture()).not.toContain(jwt("primary", 2))
        const homes = resumedFrames.flatMap((frame) => frame.environment?.CODEX_HOME ?? []).filter(Boolean)
        expect(homes.length).toBeGreaterThanOrEqual(2)
        expect(new Set(homes).size).toBe(1)

        await Effect.runPromise(credentials.remove(original.id))
        await service.prompt(run.id, { id: "reconnect", text: "after reconnect", delivery: "queue" })
        await waitForRun(() => service.read(run.id).run.state === "failed")
        expect(service.read(run.id).run.queued).toBe(1)
        expect(await capture()).not.toContain("after reconnect")
        await save("primary", 3, "Primary reconnected")
        await service.resume(run.id)
        await waitForRun(() => service.read(run.id).events.some((event) => event.text.includes("thread-1:after reconnect")))
        expect(await capture()).toContain(hash(jwt("primary", 3)))

        await waitForRun(() => service.read(run.id).run.state === "ready")
        await service.prompt(run.id, { id: "before-stop", text: "hold", delivery: "queue" })
        await service.prompt(run.id, { id: "cancel-me", text: "obsolete request", delivery: "queue" })
        await service.interrupt(run.id)
        await waitForRun(() => service.read(run.id).run.state === "interrupted" && !service.read(run.id).run.wait)
        const follow = { id: "after-stop", text: "continue after stop", delivery: "queue" } as const
        await service.prompt(run.id, follow)
        await service.prompt(run.id, follow)
        await waitForRun(() => service.read(run.id).run.state === "ready" && !service.read(run.id).run.queued)
        expect((await capture()).match(/continue after stop/g)).toHaveLength(1)
        expect(await capture()).not.toContain("obsolete request")
      } finally {
        await service.dispose()
      }
    })
  }),
  25_000,
)

async function waitForRun(condition: () => boolean) {
  const end = Date.now() + 6000
  while (!condition() && Date.now() < end) await Bun.sleep(20)
  expect(condition()).toBeTrue()
}

for (const driver of Harness.Driver.literals) {
  test(`${driver}: Computer Use binds one host, serves MCP and revokes without replay`, async () => {
    await using tmp = await tmpdir(`redcode-harness-computer-use-${driver}-`)
    let calls = 0
    let closes = 0
    const service = await createHarnesses(path.join(tmp.path, "state"), App.make({ name: "redcode" }), {
      deliver: async () => {},
      computerUse: {
        open: async (binding) => {
          expect(binding.hostID).toBe("host-a")
          return {
            tools: [
              {
                name: "observe_desktop",
                description: "Observe the selected desktop",
                inputSchema: { type: "object", additionalProperties: false },
              },
            ],
            call: async (name, args) => {
              calls++
              return { content: [{ type: "text", text: JSON.stringify({ name, args }) }], isError: false }
            },
            close: async () => {
              closes++
            },
          }
        },
      },
    })
    try {
      await service.configure({
        driver,
        executable: await executable(tmp.path, driver),
        ...(driver === "antigravity" ? { environment: { GEMINI_HOME: tmp.path } } : {}),
      })
      const run = await service.open({
        driver,
        directory: AbsolutePath.make(tmp.path),
        computerUse: {
          hostID: "host-a",
          capabilityID: ExecutionCapability.ID.make("agent-tool:computer-use"),
          server: "http://server.test",
        },
      })
      expect(run.computerUse?.hostID).toBe("host-a")
      const claim = service.computerUseTicket(run.id, "host-a")
      const listed = await service.computerUseMessage(run.id, {
        ticket: claim.ticket,
        hostID: "host-a",
        message: { jsonrpc: "2.0", id: 1, method: "tools/list" },
      })
      expect(listed).toEqual({
        jsonrpc: "2.0",
        id: 1,
        result: {
          tools: [
            {
              name: "observe_desktop",
              description: "Observe the selected desktop",
              inputSchema: { type: "object", additionalProperties: false },
            },
          ],
        },
      })
      await expect(
        service.computerUseMessage(run.id, {
          ticket: claim.ticket,
          hostID: "host-a",
          message: { jsonrpc: "2.0", id: 11, method: "tools/list" },
        }),
      ).rejects.toThrow("invalid or expired")
      const callClaim = service.computerUseTicket(run.id, "host-a")
      await service.computerUseMessage(run.id, {
        ticket: callClaim.ticket,
        hostID: "host-a",
        message: {
          jsonrpc: "2.0",
          id: 2,
          method: "tools/call",
          params: { name: "observe_desktop", arguments: { application: "Editor" } },
        },
      })
      expect(calls).toBe(1)

      const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      expect(capture).toContain(driver === "codex" ? "redcode_computer_use__" : "redcode_computer_use")

      // Antigravity also probes a disposable session before opening the run.
      const sessions = capture.trim().split("\n").map((line) => JSON.parse(line))
        .filter((frame) => frame.method === "session/new")
      const desktop = sessions.at(-1)?.params.mcpServers[0]
      const list = (authorization: string) =>
        fetch(desktop.url, {
          method: "POST",
          headers: { authorization, "Content-Type": "application/json" },
          body: JSON.stringify({ jsonrpc: "2.0", id: 12, method: "tools/list" }),
        })
      if (driver === "acp" || driver === "antigravity") {
        for (const probe of sessions.slice(0, -1)) expect(probe.params.mcpServers).toEqual([])
        expect(desktop).toMatchObject({ type: "http", name: "redcode_computer_use" })
        expect(new URL(desktop.url).hostname).toBe("127.0.0.1")
        expect((await list("Bearer invalid")).status).toBe(403)
        expect(await (await list(desktop.headers[0].value)).json()).toMatchObject({
          result: { tools: [{ name: "observe_desktop" }] },
        })
      }
      const revoked = await service.revokeComputerUse(run.id)
      expect(revoked.computerUse).toBeUndefined()
      expect(closes).toBe(1)
      if (desktop) await expect(list(desktop.headers[0].value)).rejects.toThrow()
      await expect(
        service.computerUseMessage(run.id, {
          ticket: callClaim.ticket,
          hostID: "host-a",
          message: { jsonrpc: "2.0", id: 3, method: "tools/list" },
        }),
      ).rejects.toThrow("invalid or expired")
      expect(calls).toBe(1)
    } finally {
      await service.dispose()
    }
  }, 15_000)
}

test("Computer Use binding is refused when the server has no Computer Use provider", async () => {
  await using tmp = await tmpdir("redcode-harness-computer-use-disabled-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    await expect(
      service.open({
        driver: "codex",
        directory: AbsolutePath.make(tmp.path),
        computerUse: {
          hostID: "host-a",
          capabilityID: ExecutionCapability.ID.make("agent-tool:computer-use"),
        },
      }),
    ).rejects.toThrow("unavailable")
  } finally {
    await service.dispose()
  }
}, 15_000)

test("Antigravity negotiates capabilities and keeps the original turn open through a steer and a question", async () => {
  await using tmp = await tmpdir("redcode-harness-agy-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const driver = "antigravity"
    const source = path.resolve(import.meta.dir, "fixture/antigravity-process.ts")
    const provider = await service.configure({ driver, executable: await executable(tmp.path, driver, false, source) })
    expect(provider).toMatchObject({ installed: true, authenticated: true })
    const unsupported = await service.login(driver)
    expect(unsupported.state).toBe("failed")
    expect(unsupported.detail).toContain("agy acp --login")
    const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
    expect(run.capabilities).toMatchObject({ steer: true, resume: false })
    expect(Harness.supports(run.capabilities, Harness.Feature.resumeAfterRestart)).toBeFalse()
    await service.prompt(run.id, { id: "initial", text: "Pick a color", delivery: "queue" })
    await service.prompt(run.id, { id: "extra", text: "Ask me first", delivery: "steer" })
    await until(() => service.read(run.id).requests.length === 1)
    const answer = (color: string) =>
      service.answer(run.id, { request: "pick", allow: true, answers: { interaction_color: color } })
    expect(() => answer("Bl")).toThrow("Choose one")
    expect(service.read(run.id).run.state).toBe("waiting")
    await answer("Blue")
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).requests).toHaveLength(0)
  } finally {
    await service.dispose()
  }
}, 60_000)

test("Antigravity checks the advertised CLI status before creating a session or loading usage", async () => {
  await using tmp = await tmpdir("redcode-harness-agy-status-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const source = path.resolve(import.meta.dir, "fixture/antigravity-process.ts")
    const probe = await service.configure({
      driver: "antigravity",
      executable: await executable(tmp.path, "antigravity", false, source),
      environment: { REDCODE_FIXTURE_VERSION: "1.5.32" },
    })
    expect(probe.authenticated).toBeFalse()
    expect(probe.models).toBeUndefined()
    expect(probe.limits).toBeUndefined()
    expect(probe.detail).toContain("agy login --status")
    expect(JSON.stringify(probe)).not.toContain("fixture account identity")
  } finally {
    await service.dispose()
  }
}, 60_000)

test("Antigravity delivers a steer once after the outstanding permission and turn settle", async () => {
  await using tmp = await tmpdir("redcode-harness-agy-approval-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const driver = "antigravity"
    const source = path.resolve(import.meta.dir, "fixture/antigravity-process.ts")
    await service.configure({ driver, executable: await executable(tmp.path, driver, false, source) })
    const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
    await service.prompt(run.id, { id: "initial", text: "Approve first", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    expect(service.read(run.id).requests[0]?.kind).toBe("permission")
    const steer = { id: "follow", text: "Follow up", delivery: "steer" as const }
    await service.prompt(run.id, steer)
    await service.prompt(run.id, steer)
    expect(service.read(run.id).run).toMatchObject({ state: "waiting", queued: 1 })
    await service.answer(run.id, { request: "approve", allow: true, answers: {} })
    await until(() => service.read(run.id).run.state === "ready" && !service.read(run.id).run.queued)
    expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toBe("delivered\n")
  } finally {
    await service.dispose()
  }
}, 60_000)

test("Antigravity resumes a confirmed exit with selected MCP servers and only the unsent queue", async () => {
  await using tmp = await tmpdir("redcode-harness-agy-restart-")
  const file = path.join(tmp.path, "wire.jsonl")
  await writeFile(file + ".resume", "")
  const state = path.join(tmp.path, "state")
  const start = () => createHarnesses(state, undefined, {
    deliver: async () => {},
    selectedServers: async (_, names) => names.map((name) => ({
      name, config: { type: "local" as const, command: ["test-server", "--stdio"] },
    })),
  })
  let service = await start()
  try {
    const driver = "antigravity"
    const source = path.resolve(import.meta.dir, "fixture/antigravity-process.ts")
    await service.configure({ driver, executable: await executable(tmp.path, driver, false, source),
      environment: { GEMINI_HOME: tmp.path } })
    const directory = AbsolutePath.make(tmp.path)
    const run = await service.open({ driver, directory, mcpServers: ["docs", "docs"] })
    const other = await service.open({ driver, directory })
    expect(run.capabilities.resume).toBeTrue()
    await service.prompt(run.id, { id: "first", text: "hold", delivery: "queue" })
    await service.prompt(run.id, { id: "second", text: "next", delivery: "queue" })
    await service.prompt(other.id, { id: "third", text: "independent", delivery: "queue" })
    await until(() => service.read(other.id).run.state === "ready")
    expect(service.read(run.id).run.queued).toBe(1)
    const observer = await start()
    try {
      expect(observer.read(run.id).run.state).toBe("running")
      await expect(observer.resume(run.id)).rejects.toThrow("owned by another server")
    } finally {
      await observer.dispose()
    }
    await service.dispose()
    service = await start()
    expect(service.read(run.id).run.state).toBe("interrupted")
    await service.resume(run.id)
    await until(() => service.read(run.id).run.state === "ready" && !service.read(run.id).run.queued)
    const messages = (await Bun.file(file).text()).trim().split("\n").map((s) => JSON.parse(s))
    const servers = [{ name: "docs", command: "test-server", args: ["--stdio"], env: [] }]
    expect(messages.filter((m) => m.method === "session/new" && m.params.mcpServers.length)
      .map((m) => m.params.mcpServers)).toEqual([servers])
    expect(messages.find((m) => m.method === "session/resume")?.params).toMatchObject({ sessionId: run.nativeID, mcpServers: servers })
    expect(messages.filter((m) => m.method === "session/prompt" && m.params.sessionId === run.nativeID)
      .map((m) => m.params.prompt[0].text)).toEqual(["hold", "next"])
  } finally {
    await service.dispose()
  }
}, 60_000)

test("Codex shares one initialized app-server while isolating native threads", async () => {
  await using tmp = await tmpdir("redcode-harness-codex-pool-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const source = path.resolve(import.meta.dir, "fixture/codex-multithread-process.ts")
    const provider = await service.configure({
      driver: "codex",
      executable: await executable(tmp.path, "codex", false, source),
    })
    // A Codex release without usage windows still passes the check.
    expect(provider).toMatchObject({ authenticated: true, limits: undefined })
    expect(provider.detail).toBeUndefined()
    const first = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    const second = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    expect(first.nativeID).not.toBe(second.nativeID)

    const ownership = new Database(path.join(tmp.path, "state", "harness.sqlite"))
    const processes = ownership
      .query<{ run: string; child_pid: number }, []>("SELECT run,child_pid FROM harness_process ORDER BY rowid")
      .all()
    ownership.close()
    expect(processes).toHaveLength(2)
    expect(new Set(processes.map((item) => item.child_pid)).size).toBe(1)

    const memory = service.memoryOwners()
    // Assert the live owners and their individual states, including which thread stayed busy.
    const states = () => Object.fromEntries(service.memoryOwners().map(({ id }) => [id, service.read(id).run.state]))
    expect(states()).toEqual({ [first.id]: "ready", [second.id]: "ready" })
    expect(memory.filter((item) => item.shared)).toHaveLength(1)
    expect(new Set(memory.map((item) => item.rootPID)).size).toBe(1)

    await service.prompt(first.id, { id: "first-hold", text: "hold", delivery: "queue" })
    await until(() => service.read(first.id).run.state === "running")
    await service.prompt(second.id, { id: "second-permission", text: "permission", delivery: "queue" })
    await until(() => service.read(second.id).run.state === "waiting")
    expect(service.read(first.id).requests).toEqual([])
    const request = service.read(second.id).requests[0]!
    await service.answer(second.id, { request: request.id, allow: true, answers: {} })
    await until(() => service.read(second.id).run.state === "ready")
    expect(service.read(first.id).run.state).toBe("running")
    expect(states()).toEqual({ [first.id]: "running", [second.id]: "ready" })

    await service.prompt(second.id, { id: "snapshot", text: "snapshot", delivery: "queue" })
    const recovered = `${second.nativeID}:recovered`
    await until(() => service.read(second.id).events.some((event) => event.text === recovered))
    expect(service.read(second.id).events.filter((event) => event.text === recovered)).toHaveLength(1)
    expect(service.read(first.id).events.some((event) => event.text === recovered)).toBeFalse()
    await service.interrupt(first.id)
    await until(() => service.read(first.id).run.state === "interrupted")
    await service.close(first.id)
    await service.prompt(second.id, { id: "second-follow-up", text: "again", delivery: "queue" })
    await until(() => service.read(second.id).run.state === "ready")
    expect(service.read(second.id).events.some((event) => event.text === `${second.nativeID}:again`)).toBeTrue()

    const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
    expect(capture.match(/"method":"initialize"/g)).toHaveLength(2)
  } finally {
    await service.dispose()
  }
}, 30_000)

test("Codex reports its per-thread wait and reroute without rewriting the selected model", async () => {
  await using tmp = await tmpdir("redcode-codex-execution-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const source = path.resolve(import.meta.dir, "fixture/codex-multithread-process.ts")
    const directory = AbsolutePath.make(tmp.path)
    await service.configure({ driver: "codex", label: "Work", executable: await executable(tmp.path, "codex", false, source) })
    const first = await service.open({ driver: "codex", directory, model: "selected-model" })
    const second = await service.open({ driver: "codex", directory, model: "second-model" })
    await service.prompt(first.id, { id: "reroute", text: "reroute", delivery: "queue" })
    await until(() => service.read(first.id).run.wait?.kind === "mcp")
    expect(service.read(first.id).run).toMatchObject({
      host: expect.any(String), account: { label: "Work", method: "chatgpt" }, model: "selected-model",
      modelReroute: { from: "selected-model", to: "fallback-model", turn: expect.any(String) },
      wait: { kind: "mcp", operation: "project tools", since: expect.any(Number) },
    })
    expect(service.read(second.id).run.wait).toBeUndefined()
    expect(service.read(second.id).run.modelReroute).toBeUndefined()
    await service.interrupt(first.id)
    await until(() => service.read(first.id).run.state === "interrupted" && !service.read(first.id).run.wait)
    expect(service.read(first.id).run.model).toBe("selected-model")
  } finally {
    await service.dispose()
  }
}, 15_000)

test("Codex records each compaction once and settles a missing result when the turn ends", async () => {
  await using tmp = await tmpdir("redcode-codex-compact-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const run = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), model: "selected-model" })
    for (const [id, status] of [["compact-success", "succeeded"], ["compact-without-result", "failed"]]) {
      await service.prompt(run.id, { id, text: id, delivery: "queue" })
      const items = () => service.read(run.id).events.flatMap((event) => event.tool?.id === id ? [event.tool] : [])
      await until(() => items().some((item) => item.status === status))
      expect(items()).toHaveLength(1)
      expect(service.read(run.id).run).toMatchObject({ model: "selected-model", nativeID: run.nativeID })
    }
  } finally {
    await service.dispose()
  }
}, 15_000)

test("Claude Agent SDK streams instructions and preserves approvals and the native thread", async () => {
  await using tmp = await tmpdir("redcode-claude-sdk-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({
      driver: "claude", executable: await executable(tmp.path, "claude"),
      environment: { REDCODE_FIXTURE_VERSION: "2.1.327 (Claude Code)" },
    })
    const run = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path), model: "opus", effort: "high", backgroundWait: true })
    await service.prompt(run.id, { id: crypto.randomUUID(), text: "permission", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "waiting")
    const permission = service.read(run.id).requests[0]!
    expect(permission).toMatchObject({ title: "Bash", kind: "permission" })
    await service.answer(run.id, { request: permission.id, allow: true, answers: {} })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).run.nativeID).toBe("claude-fixture")
    expect(service.read(run.id).events.some((event) => event.text === "fixture response")).toBeTrue()
    await service.prompt(run.id, { id: crypto.randomUUID(), text: "wait-invalid", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).events.some((event) => event.text.startsWith("WAIT_RESULT ") && event.text.includes("Expected taskID"))).toBeTrue()
    await service.close(run.id)
    expect((await service.resume(run.id)).nativeID).toBe("claude-fixture")
    await service.prompt(run.id, {
      id: "resumed-image-input",
      text: "Review the latest screenshot",
      images: [{ mediaType: "image/png", data: "iVBORw0KGgo=" }],
      delivery: "queue",
    })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).run.nativeID).toBe("claude-fixture")
    const wire = (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line))
    expect(wire.filter((frame) => frame.uuid === "resumed-image-input")).toEqual([
      expect.objectContaining({
        message: {
          role: "user",
          content: [
            { type: "image", source: { type: "base64", media_type: "image/png", data: "iVBORw0KGgo=" } },
            { type: "text", text: "Review the latest screenshot" },
          ],
        },
      }),
    ])
    const copy = await service.fork(run.id)
    await service.prompt(copy.id, { id: crypto.randomUUID(), text: "Continue the fork", delivery: "queue" })
    await until(() => service.read(copy.id).run.state === "ready")
    expect(service.read(copy.id).run.nativeID).toBe("claude-fork")
  } finally {
    await service.dispose()
  }
}, 50_000)

test("provider instances isolate account homes, pools and credential revisions", async () => {
  await using tmp = await tmpdir("redcode-harness-provider-instance-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  const source = path.resolve(import.meta.dir, "fixture/codex-multithread-process.ts")
  const file = await executable(tmp.path, "codex", false, source)
  try {
    const work = await service.configure({
      id: "codex-work",
      driver: "codex",
      label: "Work",
      executable: file,
      home: AbsolutePath.make(path.join(tmp.path, "codex-work")),
    })
    const personal = await service.configure({
      id: "codex-personal",
      driver: "codex",
      label: "Personal",
      executable: file,
      home: AbsolutePath.make(path.join(tmp.path, "codex-personal")),
    })
    expect(work.credentialRevision).toBe(1)
    expect(personal.credentialRevision).toBe(1)

    const first = await service.open({
      driver: "codex",
      providerInstanceID: work.id,
      directory: AbsolutePath.make(tmp.path),
    })
    const second = await service.open({
      driver: "codex",
      providerInstanceID: personal.id,
      directory: AbsolutePath.make(tmp.path),
    })
    expect(first.providerInstanceID).toBe("codex-work")
    expect(second.providerInstanceID).toBe("codex-personal")
    const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
    const homes = capture
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line) as { environment?: { CODEX_HOME?: string } })
      .flatMap((line) => (line.environment?.CODEX_HOME ? [line.environment.CODEX_HOME] : []))
    expect(homes).toContain(path.join(tmp.path, "codex-work"))
    expect(homes).toContain(path.join(tmp.path, "codex-personal"))

    const ownership = new Database(path.join(tmp.path, "state", "harness.sqlite"))
    const pids = ownership
      .query<{ child_pid: number }, []>("SELECT child_pid FROM harness_process ORDER BY rowid")
      .all()
      .map((item) => item.child_pid)
    ownership.close()
    expect(new Set(pids).size).toBe(2)
    await expect(
      service.configure({
        id: "codex-work",
        driver: "codex",
        label: "Work",
        executable: file,
        home: AbsolutePath.make(path.join(tmp.path, "codex-work-next")),
      }),
    ).rejects.toThrow("Close this provider instance")

    await service.close(first.id)
    expect(service.memoryOwners().some((owner) => owner.title === "codex · Work · idle")).toBeTrue()
    const reused = await service.open({
      driver: "codex",
      providerInstanceID: work.id,
      directory: AbsolutePath.make(tmp.path),
    })
    const reusedOwnership = new Database(path.join(tmp.path, "state", "harness.sqlite"))
    expect(
      reusedOwnership
        .query<{ child_pid: number }, [string]>("SELECT child_pid FROM harness_process WHERE run=?")
        .get(reused.id)?.child_pid,
    ).toBe(pids[0])
    reusedOwnership.close()
    await service.close(reused.id)
    const revised = await service.configure({
      id: "codex-work",
      driver: "codex",
      label: "Work",
      executable: file,
      home: AbsolutePath.make(path.join(tmp.path, "codex-work-next")),
    })
    expect(revised.credentialRevision).toBe(2)
    expect(service.list().providers.map((provider) => provider.id)).toEqual(
      expect.arrayContaining(["codex-default", "codex-work", "codex-personal"]),
    )
    await service.close(second.id)
  } finally {
    await service.dispose()
  }
}, 30_000)

test("legacy driver configuration migrates to the default provider instance", async () => {
  await using tmp = await tmpdir("redcode-harness-provider-migration-")
  const directory = path.join(tmp.path, "state")
  await mkdir(directory, { recursive: true })
  const database = new Database(path.join(directory, "harness.sqlite"), { create: true })
  database.exec("CREATE TABLE config (driver TEXT PRIMARY KEY, executable TEXT NOT NULL)")
  const file = await executable(tmp.path, "codex")
  database.query("INSERT INTO config VALUES (?,?)").run("codex", file)
  database.close()

  const service = await createHarnesses(directory)
  try {
    expect(service.list().providers.find((provider) => provider.id === "codex-default")).toMatchObject({
      driver: "codex",
      executable: file,
      label: "Default",
      credentialRevision: 1,
    })
    const run = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    expect(run.providerInstanceID).toBe("codex-default")
    await service.close(run.id)
  } finally {
    await service.dispose()
  }
})
async function until(check: () => boolean | Promise<boolean>) {
  const end = Date.now() + 5000
  while (!(await check())) {
    if (Date.now() > end) throw new Error("Protocol did not settle")
    await Bun.sleep(10)
  }
}

for (const parentDriver of ["codex", "claude"] as const) {
  test(`${parentDriver} exposes opt-in delegation through its native tool transport`, async () => {
    await using tmp = await tmpdir("redcode-harness-delegation-tool-")
    const service = await createHarnesses(path.join(tmp.path, "state"))
    const target = parentDriver === "codex" ? "claude" : "codex"
    try {
      await service.configure({ driver: parentDriver, executable: await executable(tmp.path, parentDriver) })
      await service.configure({ driver: target, executable: await executable(tmp.path, target) })
      const parent = await service.open({
        driver: parentDriver,
        directory: AbsolutePath.make(tmp.path),
        delegation: true,
      })
      await service.prompt(parent.id, { id: "delegate-tool-input", text: `delegate:${target}`, delivery: "queue" })
      await until(() => service.read(parent.id).run.state === "ready")
      const response = service.read(parent.id).events.find((event) => event.text.startsWith("DELEGATE_RESULT "))
      expect(response).toBeDefined()
      await until(() => service.delegationStatus(parent.id, "fixture-delegation").status === "completed")
      const overview = service.list()
      expect(overview.activity.map((row) => [row.depth, row.parentRunID])).toEqual([[0, undefined], [1, parent.id]])
      expect(overview.activity[0].runID).toBe(parent.id)
      expect(service.delegationStatus(parent.id, "fixture-delegation")).toMatchObject({
        driver: target,
        status: "completed",
      })
      await until(() => service.read(parent.id).events.filter((event) => event.text === "fixture response").length >= 2)
      const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      expect(capture).toContain(parentDriver === "codex" ? '"redcode_delegate_task"' : '"sdkMcpServers":["redcode"]')
      if (parentDriver === "claude") {
        // Deferred MCP tools need a pointer in the system prompt, appended without replacing Claude Code's own.
        const initialize = capture
          .split("\n")
          .filter(Boolean)
          .map((line) => JSON.parse(line))
          .find((frame) => frame.request?.subtype === "initialize" && frame.request.sdkMcpServers)
        expect(initialize.request.appendSystemPrompt).toContain("`redcode_delegate_task`")
        expect(initialize.request.appendSystemPrompt).not.toContain("redcode_background_wait")
        expect(initialize.request.systemPrompt).toBeUndefined()
      }
      expect(capture).toContain("redcode_task_status")
      expect(capture).toContain("<delegated_task_result>")
    } finally {
      await service.dispose()
    }
  }, 30_000)

  test(`${parentDriver} delegates to the other configured harness and retains ownership`, async () => {
    await using tmp = await tmpdir("redcode-harness-delegation-")
    const directory = path.join(tmp.path, "state")
    const service = await createHarnesses(directory)
    const target = parentDriver === "codex" ? "claude" : "codex"
    let parentID = ""
    try {
      await service.configure({ driver: parentDriver, executable: await executable(tmp.path, parentDriver) })
      const parent = await service.open({ driver: parentDriver, directory: AbsolutePath.make(tmp.path) })
      parentID = parent.id
      await service.prompt(parent.id, { id: "parent-hold", text: "hold", delivery: "queue" })
      await until(() => service.read(parent.id).run.state === "running")
      await expect(
        service.delegate(parent.id, { requestID: "unconfigured", driver: target, task: "review" }),
      ).rejects.toThrow("not configured")
      await service.configure({ driver: target, executable: await executable(tmp.path, target) })
      const launched = await service.delegate(parent.id, { requestID: "review-1", driver: target, task: "review" })
      await until(() => service.delegationStatus(parent.id, "review-1").status === "completed")
      expect(service.delegationStatus(parent.id, "review-1")).toMatchObject({
        taskID: "review-1",
        childID: launched.childID,
        driver: target,
        status: "completed",
        events: expect.arrayContaining([expect.objectContaining({ kind: "text", text: "fixture response" })]),
      })
      const initial = service.delegationStatus(parent.id, "review-1")
      const nativeID = service.read(launched.childID).run.nativeID
      if (target === "claude") {
        using lifecycle = new Database(path.join(directory, "harness.sqlite"), { readonly: true })
        await until(() => !!lifecycle.query("SELECT run FROM harness_parked WHERE run=?").get(launched.childID))
        expect(lifecycle.query("SELECT run FROM harness_process WHERE run=?").get(launched.childID)).toBeNull()
        expect(service.memoryOwners().every((owner) => owner.id !== launched.childID)).toBe(true)
        expect(service.read(launched.childID).run.state).toBe("ready")
      }
      await service.prompt(launched.childID, { id: "later-follow-up", text: "review again", delivery: "queue" })
      await until(() => service.read(launched.childID).run.state === "ready")
      expect(service.read(launched.childID).run.nativeID).toBe(nativeID)
      expect(service.delegationStatus(parent.id, "review-1")).toEqual(initial)
      const retried = await service.delegate(parent.id, {
        requestID: "review-1",
        driver: parentDriver,
        task: "different",
      })
      expect(retried.childID).toBe(launched.childID)
      expect(service.list().runs.filter((run) => run.id === launched.childID)).toHaveLength(1)
      expect(() => service.delegationStatus("foreign-parent", "review-1")).toThrow("not found")
      const held = await service.delegate(parent.id, { requestID: "hold-1", driver: target, task: "hold" })
      await until(() => service.delegationStatus(parent.id, "hold-1").status === "running")
      expect((await service.cancelDelegation(parent.id, "hold-1")).status).toBe("interrupted")
      expect(held.childID).not.toBe(launched.childID)
      await service.delegate(parent.id, { requestID: "restart-1", driver: target, task: "hold" })
      await until(() => service.delegationStatus(parent.id, "restart-1").status === "running")
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).not.toContain("<delegated_task_result>")
      await service.interrupt(parent.id)
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).not.toContain("<delegated_task_result>")
      await service.resume(parent.id)
      await until(() => service.read(parent.id).events.some((event) => event.text === "fixture response"))
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toContain("<delegated_task_result>")
    } finally {
      await service.dispose()
    }
    const recovered = await createHarnesses(directory)
    try {
      expect(recovered.delegationStatus(parentID, "review-1")).toMatchObject({ status: "completed", driver: target })
      expect(recovered.delegationStatus(parentID, "restart-1")).toMatchObject({ status: "unknown", driver: target })
      expect(() => recovered.delegationStatus("foreign-parent", "review-1")).toThrow("not found")
    } finally {
      await recovered.dispose()
    }
  }, 30_000)
}

for (const driver of ["codex", "claude"] as const)
  test(`${driver} keeps a cancelled attempt interrupted when its success races the interrupt and delivery resumes after restart`, async () => {
    await using tmp = await tmpdir("redcode-cancel-retry-")
    const directory = path.join(tmp.path, "state")
    const parent = "ses_cancel_retry"
    const app = App.make({ name: "redcode" })
    const second = { requestID: "attempt-2", driver, task: "review" }
    const first = await createHarnesses(directory, app, {
      deliver: async () => { throw new Error("Parent offline") },
    })
    let cancelled: string
    let replacement: string
    try {
      await first.configure({ driver, executable: await executable(tmp.path, driver) })
      const child = await first.delegateFromSession(parent, tmp.path, {
        requestID: "attempt-1", driver, task: "finish on interrupt",
      })
      cancelled = child.childID
      await until(() => first.sessionDelegationStatus(parent, "attempt-1").status === "running")
      const stopped = await first.cancelSessionDelegation(parent, "attempt-1")
      expect(stopped.status).toBe("interrupted")
      expect(stopped).toMatchObject({ cancelledAt: expect.any(Number) })
      expect(first.sessionDelegationResponse(parent, "attempt-1")?.text).not.toContain("fixture response")
      expect(first.sessionDelegationResponse("ses_another", "attempt-1")).toBeNull()
      expect(first.read(cancelled).events.some((event) => event.text === "fixture response")).toBe(true)
      replacement = (await first.delegateFromSession(parent, tmp.path, second)).childID
      expect(replacement).not.toBe(cancelled)
      await until(() => first.sessionDelegationStatus(parent, second.requestID).status === "completed")
    } finally {
      await first.dispose()
    }
    const deliveries: Array<{ session: string; id: string; result: string }> = []
    const restarted = await createHarnesses(directory, app, {
      deliver: async (session, id, result) => { deliveries.push({ session, id, result }) },
    })
    try {
      await until(() => deliveries.length === 2)
      const outcomes = deliveries.map((entry) => ({ session: entry.session, id: entry.id, ...JSON.parse(entry.result) }))
      expect(outcomes).toMatchObject([
        { session: parent, id: "attempt-1", taskID: "attempt-1", childID: cancelled, status: "interrupted" },
        { session: parent, id: second.requestID, taskID: second.requestID, childID: replacement, status: "completed" },
      ])
      expect(deliveries[0]!.result).not.toContain("fixture response")
      expect(deliveries[1]!.result).toContain("fixture response")
      expect((await restarted.delegateFromSession(parent, tmp.path, second)).childID).toBe(replacement)
      expect(restarted.sessionDelegationResponse(parent, second.requestID)?.text).toContain("fixture response")
      expect(restarted.sessionDelegationResponse(parent, "attempt-1")?.text).not.toContain("fixture response")
      expect((await restarted.cancelSessionDelegation(parent, second.requestID)).status).toBe("completed")
      expect(restarted.list().runs).toHaveLength(2)
    } finally {
      await restarted.dispose()
    }
    // Both receipts survived a second restart. A parent re-subscribing sees the existing
    // child answers and cannot wake again for either the stale attempt or the accepted one.
    const reloaded = await createHarnesses(directory, app, {
      deliver: async (session, id, result) => { deliveries.push({ session, id, result }) },
    })
    try {
      expect(reloaded.sessionDelegationStatus(parent, "attempt-1")).toMatchObject({ childID: cancelled, status: "interrupted" })
      expect(reloaded.sessionDelegationStatus(parent, second.requestID)).toMatchObject({ childID: replacement, status: "completed" })
      expect(reloaded.sessionDelegationResponse(parent, second.requestID)?.text).toContain("fixture response")
    } finally {
      await reloaded.dispose()
    }
    expect(deliveries.map((entry) => entry.id)).toEqual(["attempt-1", second.requestID])
  }, 30_000)

test("native parent receives a durable external result and retries failed delivery after restart", async () => {
  await using tmp = await tmpdir("redcode-native-delegation-")
  const directory = path.join(tmp.path, "state")
  const delivered: Array<{ session: string; request: string; result: string }> = []
  const service = await createHarnesses(directory, App.make({ name: "redcode" }), {
    deliver: async (session, request, result) => {
      if (request === "retry") throw new Error("delivery unavailable")
      delivered.push({ session, request, result })
    },
  })
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    const signal = AbortSignal.timeout(12_000)
    const empty = await service.delegationActivity("ses_parent", undefined, signal)
    const admission = service.delegationActivity("ses_parent", empty.cursor, signal)
    const pending = await service.delegateFromSession("ses_parent", tmp.path, {
      requestID: "retry", driver: "claude", task: "permission",
    })
    const first = await service.delegateFromSession("ses_parent", tmp.path, {
      requestID: "first",
      driver: "codex",
      task: "review",
    })
    await until(() => service.sessionDelegationStatus("ses_parent", "first").status === "completed")
    await until(() => delivered.length === 1)
    expect(delivered[0]).toMatchObject({ session: "ses_parent", request: "first" })
    expect(delivered[0].result).toContain("fixture response")
    expect(service.sessionDelegationStatus("ses_parent", "first").childID).toBe(first.childID)
    expect(() => service.sessionDelegationStatus("ses_other", "first")).toThrow("not found")
    await until(() => service.sessionDelegationStatus("ses_parent", "retry").status === "waiting")
    expect((await admission).children[0]?.taskID).toBe("retry")
    const waiting = await service.delegationActivity("ses_parent", undefined, signal)
    expect(waiting.children).toMatchObject([{ taskID: "retry", driver: "claude", requests: [{ kind: "permission" }] }])
    expect((await service.delegationActivity("ses_other", undefined, signal)).children).toEqual([])
    const cleared = service.delegationActivity("ses_parent", waiting.cursor, signal)
    expect(service.read(first.childID).requests).toHaveLength(0)
    const request = service.read(pending.childID).requests[0]!
    expect(request.kind).toBe("permission")
    await service.answer(pending.childID, { request: request.id, allow: true, answers: {} })
    expect((await cleared).children.flatMap((child) => child.requests)).toEqual([])
    await until(() => service.sessionDelegationStatus("ses_parent", "retry").status === "completed")
  } finally {
    await service.dispose()
  }
  const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), {
    deliver: async (session, request, result) => {
      delivered.push({ session, request, result })
    },
  })
  try {
    await until(() => delivered.length === 2)
    expect(delivered.map((entry) => entry.request)).toEqual(["first", "retry"])
    expect(recovered.recoverySessions()).toContain("ses_parent")
  } finally {
    await recovered.dispose()
  }
}, 30_000)

for (const driver of ["codex", "claude"] as const)
  test(`${driver} delegates to the native adapter and receives its result`, async () => {
    await using tmp = await tmpdir("redcode-harness-native-child-")
    const started: string[] = []
    const service = await createHarnesses(path.join(tmp.path, "state"), App.make({ name: "redcode" }), {
      deliver: async () => {},
      start: async (parent, child, directory, task) => {
        started.push(JSON.stringify({ parent, child, directory, task }))
      },
      run: async () => ({ status: "completed", text: "native review complete" }),
      interrupt: async () => true,
    })
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const parent = await service.open({ driver, directory: AbsolutePath.make(tmp.path), delegation: true })
      await service.prompt(parent.id, { id: "native-child-input", text: "delegate:redcode", delivery: "queue" })
      await until(() => service.read(parent.id).events.some((event) => event.text.startsWith("DELEGATE_RESULT ")))
      await until(() => service.delegationStatus(parent.id, "fixture-delegation").status === "completed")
      await until(() => service.read(parent.id).events.filter((event) => event.text === "fixture response").length >= 2)
      const result = service.delegationStatus(parent.id, "fixture-delegation")
      expect(result).toMatchObject({
        driver: "redcode",
        status: "completed",
        events: [expect.objectContaining({ text: "native review complete" })],
      })
      expect(result.childID).toStartWith("ses_")
      expect(started).toHaveLength(1)
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toContain("native review complete")
    } finally {
      await service.dispose()
    }
  }, 30_000)

test("a native child returning after restart cannot settle its replacement when the cancel acknowledgment was lost", async () => {
  await using tmp = await tmpdir("redcode-native-late-result-")
  const directory = path.join(tmp.path, "state")
  const app = App.make({ name: "redcode" })
  const late = Promise.withResolvers<{ status: "completed"; text: string }>()
  const retry = Promise.withResolvers<{ status: "completed"; text: string }>()
  const recovered: string[] = []
  const started: string[] = []
  const native = {
    deliver: async () => {},
    start: async (_parent: string, child: string) => { started.push(child) },
    run: (child: string) => child === started[0] ? late.promise : retry.promise,
    recover: (child: string) => {
      recovered.push(child)
      return retry.promise
    },
    interrupt: async () => { throw new Error("acknowledgment lost") },
  }
  const start = () => createHarnesses(directory, app, native)
  const first = await start()
  let parent: string
  let original: string
  let replacement: string
  try {
    await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    parent = (await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })).id
    await first.prompt(parent, { id: "parent-hold", text: "hold", delivery: "queue" })
    original = (await first.delegate(parent, { requestID: "old", driver: "redcode", task: "review" })).childID
    await expect(first.cancelDelegation(parent, "old")).rejects.toThrow(/was withdrawn.*acknowledgment lost/)
    expect(first.delegationStatus(parent, "old").status).toBe("interrupted")
    replacement = (await first.delegate(parent, { requestID: "new", driver: "redcode", task: "review" })).childID
    expect(replacement).not.toBe(original)
  } finally {
    await first.dispose()
  }
  const second = await start()
  try {
    second.recoverDelegations()
    expect(recovered).toEqual([replacement])
    expect(started).toEqual([original, replacement])
    late.resolve({ status: "completed", text: "obsolete success" })
    await late.promise
    expect(second.delegationStatus(parent, "old")).toMatchObject({ childID: original, status: "interrupted", events: [] })
    expect(second.delegationStatus(parent, "new")).toMatchObject({ childID: replacement, status: "running" })
    retry.resolve({ status: "completed", text: "current success" })
    await until(() => second.delegationStatus(parent, "new").status === "completed")
    expect(second.delegationStatus(parent, "new").events).toEqual([expect.objectContaining({ text: "current success" })])
  } finally {
    await second.dispose()
  }
}, 30_000)

test("a native child reconnects after host shutdown without replaying admission", async () => {
  await using tmp = await tmpdir("redcode-native-child-restart-")
  const directory = path.join(tmp.path, "state")
  const starts: string[] = []
  const service = await createHarnesses(directory, App.make({ name: "redcode" }), {
    deliver: async () => {},
    start: async (_parent, child) => {
      starts.push(child)
    },
    run: async (_child, signal) =>
      new Promise((_, reject) => {
        if (signal.aborted) return reject(new Error("shutdown"))
        signal.addEventListener("abort", () => reject(new Error("shutdown")), { once: true })
      }),
    interrupt: async () => true,
  })
  await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const active = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
  await service.prompt(active.id, { id: "hold-native-parent", text: "hold", delivery: "queue" })
  await until(() => service.read(active.id).run.state === "running")
  const child = await service.delegate(active.id, { requestID: "native-restart", driver: "redcode", task: "review" })
  expect(child.status).toBe("running")
  await service.dispose()
  const observed: string[] = []
  const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), {
    deliver: async () => {},
    start: async (_parent, child) => {
      starts.push(child)
    },
    run: async () => {
      throw new Error("must not start a new execution")
    },
    recover: async (child) => {
      observed.push(child)
      return { status: "completed", text: "recovered result" }
    },
    interrupt: async () => true,
  })
  try {
    recovered.recoverDelegations()
    recovered.recoverDelegations()
    await until(() => recovered.delegationStatus(active.id, "native-restart").status === "completed")
    expect(recovered.delegationStatus(active.id, "native-restart")).toMatchObject({
      childID: child.childID,
      status: "completed",
      events: [expect.objectContaining({ text: "recovered result" })],
    })
    expect(starts).toHaveLength(1)
    expect(observed).toEqual([child.childID])
  } finally {
    await recovered.dispose()
  }
  const again = await createHarnesses(directory)
  try {
    expect(again.delegationStatus(active.id, "native-restart")).toMatchObject({
      status: "completed",
      events: [expect.objectContaining({ text: "recovered result" })],
    })
  } finally {
    await again.dispose()
  }
}, 30_000)

for (const driver of ["codex", "claude"] as const) {
  test(`${driver} parent automatically resumes and receives a recovered child result`, async () => {
    await using tmp = await tmpdir("redcode-parent-autoresume-")
    const directory = path.join(tmp.path, "state")
    const native = {
      deliver: async () => {},
      start: async () => {},
      run: async (_child: string, signal: AbortSignal): Promise<{ status: "completed"; text: string }> =>
        new Promise((_, reject) =>
          signal.addEventListener("abort", () => reject(new Error("shutdown")), { once: true }),
        ),
      recover: async () => ({ status: "completed" as const, text: "restored child result" }),
      interrupt: async () => true,
    }
    const first = await createHarnesses(directory, App.make({ name: "redcode" }), native)
    await first.configure({ driver, executable: await executable(tmp.path, driver) })
    const parent = await first.open({ driver, directory: AbsolutePath.make(tmp.path), delegation: true })
    await first.prompt(parent.id, { id: "parent-original", text: "hold", delivery: "queue" })
    await until(() => first.read(parent.id).run.state === "running" && !!first.read(parent.id).run.nativeID)
    const child = await first.delegate(parent.id, { requestID: "recovered-child", driver: "redcode", task: "review" })
    await first.dispose()
    const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), native)
    try {
      recovered.recoverDelegations()
      recovered.recoverDelegations()
      await until(() => recovered.delegationStatus(parent.id, "recovered-child").status === "completed")
      await until(async () =>
        (await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).includes("restored child result"),
      )
      const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      expect(capture.match(/restored child result/g)).toHaveLength(1)
      expect(recovered.delegationStatus(parent.id, "recovered-child").childID).toBe(child.childID)
      expect(recovered.read(parent.id).run.nativeID).toBe(driver === "codex" ? "thread-fixture" : "claude-fixture")
      expect(capture.match(/"hold"/g)).toHaveLength(1)
    } finally {
      await recovered.dispose()
    }
  }, 30_000)
}

test("automatic recovery waits for the previously owned harness process to exit", async () => {
  await using tmp = await tmpdir("redcode-parent-live-process-")
  const directory = path.join(tmp.path, "state")
  const native = {
    deliver: async () => {},
    start: async () => {},
    interrupt: async () => true,
    run: async (_child: string, signal: AbortSignal): Promise<{ status: "completed"; text: string }> =>
      new Promise((_, reject) => signal.addEventListener("abort", () => reject(new Error("shutdown")), { once: true })),
    recover: async () => ({ status: "completed" as const, text: "waited result" }),
  }
  const first = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const parent = await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), delegation: true })
  await first.prompt(parent.id, { id: "live-parent", text: "hold", delivery: "queue" })
  await until(() => first.read(parent.id).run.state === "running")
  await first.delegate(parent.id, { requestID: "live-child", driver: "redcode", task: "review" })
  await first.dispose()
  const db = new Database(path.join(directory, "harness.sqlite"))
  const original = db
    .query<{ child_pid: number }, [string]>("SELECT child_pid FROM harness_process WHERE run=?")
    .get(parent.id)!
  db.query("UPDATE harness_process SET child_pid=? WHERE run=?").run(process.pid, parent.id)
  const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  try {
    recovered.recoverDelegations()
    await until(() => recovered.delegationStatus(parent.id, "live-child").status === "completed")
    await Bun.sleep(100)
    expect(recovered.read(parent.id).run.state).toBe("unknown")
    expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).not.toContain("waited result")
    db.query("UPDATE harness_process SET child_pid=? WHERE run=?").run(original.child_pid, parent.id)
    recovered.recoverDelegations()
    await until(async () => (await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).includes("waited result"))
  } finally {
    db.close()
    await recovered.dispose()
  }
}, 30_000)

test("automatic recovery does not resume a parent explicitly interrupted by the user", async () => {
  await using tmp = await tmpdir("redcode-parent-stopped-")
  const directory = path.join(tmp.path, "state")
  const native = {
    deliver: async () => {},
    start: async () => {},
    interrupt: async () => true,
    run: async (_child: string, signal: AbortSignal): Promise<{ status: "completed"; text: string }> =>
      new Promise((_, reject) => signal.addEventListener("abort", () => reject(new Error("shutdown")), { once: true })),
    recover: async () => ({ status: "completed" as const, text: "parked result" }),
  }
  const first = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const parent = await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), delegation: true })
  await first.prompt(parent.id, { id: "stopped-parent", text: "hold", delivery: "queue" })
  await until(() => first.read(parent.id).run.state === "running")
  await first.delegate(parent.id, { requestID: "stopped-child", driver: "redcode", task: "review" })
  await first.interrupt(parent.id)
  await first.dispose()
  const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  try {
    recovered.recoverDelegations()
    await until(() => recovered.delegationStatus(parent.id, "stopped-child").status === "completed")
    expect(recovered.read(parent.id).run.state).toBe("interrupted")
    expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).not.toContain("parked result")
  } finally {
    await recovered.dispose()
  }
}, 30_000)

test("automatic recovery does not replay a result whose delivery was ambiguous", async () => {
  await using tmp = await tmpdir("redcode-ambiguous-result-")
  const directory = path.join(tmp.path, "state")
  const native = {
    deliver: async () => {},
    start: async () => {},
    interrupt: async () => true,
    run: async (_child: string, signal: AbortSignal): Promise<{ status: "completed"; text: string }> =>
      new Promise((_, reject) => signal.addEventListener("abort", () => reject(new Error("shutdown")), { once: true })),
    recover: async () => ({ status: "completed" as const, text: "ambiguous result" }),
  }
  const first = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const parent = await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), delegation: true })
  await first.prompt(parent.id, { id: "ambiguous-parent", text: "hold", delivery: "queue" })
  await until(() => first.read(parent.id).run.state === "running")
  await first.delegate(parent.id, { requestID: "ambiguous-child", driver: "redcode", task: "review" })
  await first.dispose()
  const db = new Database(path.join(directory, "harness.sqlite"))
  try {
    const receipt = createHash("sha256").update("ambiguous-child").digest("hex")
    db.query("INSERT INTO prompt(id,run,text,status) VALUES (?,?,?,?)").run(
      `delegation-result:${receipt}`,
      parent.id,
      "possibly delivered",
      "admitted",
    )
  } finally {
    db.close()
  }
  const recovered = await createHarnesses(directory, App.make({ name: "redcode" }), native)
  try {
    recovered.recoverDelegations()
    await until(() => recovered.delegationStatus(parent.id, "ambiguous-child").status === "completed")
    await until(() => recovered.read(parent.id).run.state === "ready")
    await Bun.sleep(100)
    expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).not.toContain("ambiguous result")
  } finally {
    await recovered.dispose()
  }
}, 30_000)

test("a real foreground server resumes a parent and delivers its pending result", async () => {
  await using tmp = await tmpdir("redcode-foreground-process-")
  const state = path.join(tmp.path, "xdg-state", "opencode", "harnesses")
  const first = await createHarnesses(state, App.make({ name: "redcode" }), {
    deliver: async () => {},
    start: async () => {},
    interrupt: async () => true,
    run: async () => ({ status: "completed", text: "foreground delivery" }),
  })
  await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const parent = await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), delegation: true })
  await first.prompt(parent.id, { id: "foreground-parent", text: "hold", delivery: "queue" })
  await until(() => first.read(parent.id).run.state === "running")
  await first.delegate(parent.id, { requestID: "foreground-child", driver: "redcode", task: "review" })
  await until(() => first.delegationStatus(parent.id, "foreground-child").status === "completed")
  await first.dispose()
  // The setup ran in this test process; model a stopped previous server process
  // using the already-reaped fixture PID before starting the new server process.
  const ownership = new Database(path.join(state, "harness.sqlite"))
  ownership.query("UPDATE harness_process SET owner_pid=child_pid WHERE run=?").run(parent.id)
  ownership.close()
  const server = Bun.spawn(
    [
      process.execPath,
      path.resolve(import.meta.dir, "fixture/foreground-restart-server.ts"),
      path.join(tmp.path, "sessions.sqlite"),
    ],
    {
      env: {
        PATH: process.env.PATH,
        SystemRoot: process.env.SystemRoot,
        TEMP: process.env.TEMP,
        TMP: process.env.TMP,
        XDG_STATE_HOME: path.join(tmp.path, "xdg-state"),
        XDG_DATA_HOME: path.join(tmp.path, "xdg-data"),
        XDG_CACHE_HOME: path.join(tmp.path, "xdg-cache"),
        XDG_CONFIG_HOME: path.join(tmp.path, "xdg-config"),
        REDCODE_TEST_HOME: path.join(tmp.path, "home"),
      },
      stdin: "ignore",
      stdout: "ignore",
      stderr: "pipe",
    },
  )
  try {
    const deadline = Date.now() + 20_000
    while (!(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).includes("foreground delivery")) {
      if (server.exitCode !== null)
        throw new Error(`Foreground server exited: ${await new Response(server.stderr).text()}`)
      if (Date.now() > deadline) throw new Error("Foreground server did not deliver the pending result")
      await Bun.sleep(50)
    }
    const trace = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
    expect(trace.match(/foreground delivery/g)).toHaveLength(1)
    expect(trace.match(/"hold"/g)).toHaveLength(1)
  } finally {
    server.kill()
    await server.exited
  }
}, 30_000)

test("Codex reads every model page and identifies the running Redcode version", async () => {
  await using tmp = await tmpdir("redcode-codex-models-")
  const service = await createHarnesses(path.join(tmp.path, "state"), App.make({ name: "redcode", version: "9.8.7" }))
  try {
    const provider = await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    expect(provider.models).toEqual([
      { id: "fixture-model", label: "Fixture model", recommended: true },
      { id: "fixture-second", label: "Second model", recommended: false },
    ])
    const captured = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
    expect(captured).toContain('"cursor":"models-second-page"')
    expect(captured).toContain('"clientInfo":{"name":"redcode","title":"Redcode","version":"9.8.7"}')
    expect(captured).not.toContain('"method":"turn/start"')
  } finally {
    await service.dispose()
  }
})

test("Codex reports a later model-page failure without presenting a partial catalog as complete", async () => {
  await using tmp = await tmpdir("redcode-codex-model-error-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const provider = await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex", true) })
    expect(provider.installed).toBe(true)
    expect(provider.authenticated).toBe(true)
    expect(provider.models).toBeUndefined()
    expect(provider.detail).toContain("The model catalog is temporarily unavailable")
  } finally {
    await service.dispose()
  }
})

test("claude: shows a proposed plan and records leaving plan mode once it is approved", async () => {
  await using tmp = await tmpdir("redcode-harness-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    const run = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path), permissionMode: "plan" })
    await service.prompt(run.id, { id: "plan-input", text: "plan", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    expect(service.read(run.id).requests[0]).toMatchObject({ kind: "plan", detail: "# Plan\n\n1. Ship it" })
    expect(service.read(run.id).run.permissionMode).toBe("plan")
    await service.answer(run.id, { request: service.read(run.id).requests[0]!.id, allow: true, answers: {} })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).run.permissionMode).toBe("default")
  } finally {
    await service.dispose()
  }
})

for (const driver of ["codex", "claude"] as const) {
  test(`${driver}: a queued instruction keeps its images until they reach the agent`, async () => {
    await using tmp = await tmpdir("redcode-harness-images-")
    const service = await createHarnesses(path.join(tmp.path, "state"))
    const db = new Database(path.join(tmp.path, "state", "harness.sqlite"))
    const stored = () =>
      db.query<{ images: string | null }, [string]>("SELECT images FROM prompt WHERE id=?").get("image-input")?.images
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      await expect(service.prompt(run.id, { id: "empty-input", text: " ", delivery: "queue" })).rejects.toThrow(
        "text or an image",
      )
      await service.prompt(run.id, { id: "image-hold", text: "permission", delivery: "queue" })
      await until(() => service.read(run.id).requests.length === 1)
      const image = { mediaType: "image/png" as const, data: "iVBORw0KGgo=" }
      await service.prompt(run.id, { id: "image-input", text: "", images: [image], delivery: "queue" })
      expect(stored()).toBe(JSON.stringify([image]))
      service.answer(run.id, { request: service.read(run.id).requests[0]!.id, allow: true, answers: {} })
      await until(() => stored() === null)
      await until(() => service.read(run.id).run.state === "ready")
      const inputs = service.read(run.id).events.filter((event) => event.kind === "input")
      expect(inputs.map((event) => event.text)).toEqual(["permission", "[image]"])
      // An image-only instruction reaches the agent as image content alone.
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toContain(
        driver === "codex"
          ? `"input":[{"type":"image","url":"data:image/png;base64,iVBORw0KGgo="}]`
          : `"content":[{"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgo="}}]`,
      )
    } finally {
      db.close()
      await service.dispose()
    }
  }, 30_000)

  test(`${driver}: a decline can tell the agent why`, async () => {
    await using tmp = await tmpdir("redcode-harness-decline-")
    const service = await createHarnesses(path.join(tmp.path, "state"))
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      await service.prompt(run.id, { id: "decline-input", text: "permission", delivery: "queue" })
      await until(() => service.read(run.id).requests.length === 1)
      const request = service.read(run.id).requests[0]!
      expect(() => service.answer(run.id, { request: request.id, allow: true, answers: {}, message: "fine" })).toThrow(
        "Only a decline",
      )
      await service.answer(run.id, { request: request.id, allow: false, answers: {}, message: " Read the docs first " })
      await until(() => service.read(run.id).run.state === "ready")
      const inputs = service.read(run.id).events.filter((event) => event.kind === "input")
      expect(inputs.map((event) => event.text)).toEqual(["permission", "Read the docs first"])
      const frames = (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
      if (driver === "claude") {
        // Claude Code reads the reason with the denied call itself, in its own rejection wording.
        const denial = frames.find((frame) => frame.response?.response?.behavior === "deny")?.response.response.message
        expect(denial).toStartWith("The user doesn't want to proceed with this tool use.")
        expect(denial).toEndWith("To tell you how to proceed, the user said:\nRead the docs first")
        expect(frames.filter((frame) => frame.type === "user")).toHaveLength(1)
        // Without a reason, Claude Code's own wording tells Claude to wait for the user.
        await service.prompt(run.id, { id: "plain-decline-input", text: "permission", delivery: "queue" })
        await until(() => service.read(run.id).requests.length === 1)
        service.answer(run.id, { request: service.read(run.id).requests[0]!.id, allow: false, answers: {} })
        await until(() => service.read(run.id).run.state === "ready")
        const denials = (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
          .trim()
          .split("\n")
          .map((line) => JSON.parse(line))
          .filter((frame) => frame.response?.response?.behavior === "deny")
        expect(denials.at(-1).response.response.message).toEndWith(
          "STOP what you are doing and wait for the user to tell you how to proceed.",
        )
        return
      }
      // Codex's decline carries no reason, so the reason joins the continuing turn right after it.
      const decline = frames.findIndex((frame) => frame.result?.decision === "decline")
      const steer = frames.findIndex((frame) => frame.method === "turn/steer")
      expect(decline).toBeGreaterThan(-1)
      expect(steer).toBeGreaterThan(decline)
      // The fixture names each turn after the request that started it.
      const start = frames.find((frame) => frame.method === "turn/start")
      expect(frames[steer].params).toMatchObject({
        expectedTurnId: `turn-${start.id}`,
        input: [{ type: "text", text: "Read the docs first" }],
      })
    } finally {
      await service.dispose()
    }
  }, 30_000)

  test(`${driver}: tool calls show their results and the agent's task list`, async () => {
    await using tmp = await tmpdir("redcode-harness-tools-")
    const service = await createHarnesses(path.join(tmp.path, "state"))
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      const controller = new AbortController()
      const initial = await service.toolActivity(undefined, undefined, controller.signal)
      const next = service.toolActivity(undefined, initial.cursor, controller.signal)
      await service.prompt(run.id, { id: "tools-input", text: "tools", delivery: "queue" })
      await until(() => service.read(run.id).run.state === "ready")
      const started = await next
      expect(started.events[0]?.tool.status).toBe("running")
      expect(started.events[0]?.runID).toBe(run.id)
      const latest = await service.toolActivity(run.id, started.cursor, controller.signal)
      expect(latest.cursor).not.toBe(started.cursor)
      expect(latest.events[0]?.cursor).toBe(started.events[0]?.cursor)
      expect(latest.events[0]?.tool.status).not.toBe("running")
      for (const event of latest.events) expect(Object.keys(event.tool).sort()).toEqual(["id", "name", "status"])
      const waiting = service.toolActivity(run.id, latest.cursor, controller.signal)
      controller.abort()
      await expect(waiting).rejects.toBe(controller.signal.reason)
      const detail = service.read(run.id)
      // Each call shows once and its result updates it; task list calls show as the list instead.
      const tools = detail.events
        .filter((event) => event.kind === "tool")
        .map((event) => ({ text: event.text, tool: event.tool }))
      expect(tools).toEqual(
        driver === "claude"
          ? [
              { text: "Bash · echo hi", tool: { id: "bash-1", name: "Bash", status: "succeeded", output: "hi" } },
              {
                text: "Read · /missing.txt",
                tool: { id: "read-1", name: "Read", status: "failed", output: "File does not exist." },
              },
              // A path inside the checkout reads relative to it.
              {
                text: "Read · notes.txt",
                tool: { id: "read-2", name: "Read", status: "succeeded", output: "1\tnotes" },
              },
              // A declined call stops without the rejection Claude Code writes for Claude.
              { text: "Bash · rm -rf build", tool: { id: "denied-1", name: "Bash", status: "stopped" } },
              // An edit shows the hunks it applied.
              {
                text: "Edit · /a.txt",
                tool: {
                  id: "edit-1",
                  name: "Edit",
                  status: "succeeded",
                  diff: "@@ -1,1 +1,1 @@\n-a\n+b",
                },
              },
              // A new file is all added lines.
              { text: "Write · /b.txt", tool: { id: "write-1", name: "Write", status: "succeeded", diff: "+x\n+y" } },
            ]
          : [
              { text: "Command · echo hi", tool: { id: "cmd-1", name: "Command", status: "succeeded", output: "hi" } },
              { text: "Edit · a.txt", tool: { id: "edit-1", name: "Edit", status: "stopped", diff: "a.txt\n+one" } },
            ],
      )
      expect(detail.events.some((event) => event.kind === "activity")).toBe(false)
      expect(detail.todos).toEqual([
        { id: "1", content: "Write tests", status: "completed" },
        { id: "2", content: "Ship", status: "in_progress" },
      ])
      // Claude Code offers its task list in print mode only when the client asks for it.
      if (driver === "claude") expect(detail.events.map((event) => event.text)).toContain("TODO_TOOLS 1")
    } finally {
      await service.dispose()
    }
  }, 30_000)

  test(`${driver}: structured permissions, questions, idempotent admission and native resume`, async () => {
    await using tmp = await tmpdir("redcode-harness-")
    const service = await createHarnesses(path.join(tmp.path, "state"))
    try {
      expect(await service.configure({ driver, executable: await executable(tmp.path, driver) })).toMatchObject({
        installed: true,
        authenticated: true,
      })
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      await service.prompt(run.id, { id: "permission-input", text: "permission", delivery: "queue" })
      await until(() => service.read(run.id).requests.length === 1)
      const request = service.read(run.id).requests[0]
      expect(request.kind).toBe("permission")
      if (driver === "claude") {
        // A steer while approval is pending joins the turn and leaves the approval answerable.
        await service.prompt(run.id, { id: "approval-steer", text: "also check docs", delivery: "steer" })
        await until(() => service.read(run.id).events.some((event) => event.text === "STEERED also check docs"))
        expect(service.read(run.id).run.state).toBe("waiting")
      }
      expect(request.session).toBe(true)
      service.answer(run.id, { request: request.id, allow: true, answers: {}, session: true })
      await until(() => service.read(run.id).run.state === "ready")
      expect(service.read(run.id).events.some((event) => event.text === "fixture response")).toBe(true)
      // Each delivered instruction opens its turn in the output, before the agent's reply.
      const events = service.read(run.id).events
      expect(events.findIndex((event) => event.kind === "input" && event.text === "permission")).toBeLessThan(
        events.findIndex((event) => event.text === "fixture response"),
      )
      expect(events.find((event) => event.kind === "input")).toMatchObject({ kind: "input", text: "permission" })
      // The provider keeps allowing matching calls itself; Claude's grant stays in the native session.
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toContain(
        driver === "codex"
          ? `"decision":"acceptForSession"`
          : `"updatedPermissions":[{"type":"addRules","rules":[{"toolName":"Bash"}],"behavior":"allow","destination":"session"}]`,
      )
      const metrics = service.metrics()
      expect(JSON.stringify(metrics)).not.toContain("fixture response")
      expect(JSON.stringify(metrics)).not.toContain("echo fixture")
      const usage = metrics.find((item) => item.tokens !== null)!
      expect(usage).toMatchObject({
        source: driver,
        tokens: { input: 20, cache: { read: 80 } },
        sessionID: run.id,
        nativeSessionID: driver === "codex" ? "thread-fixture" : "claude-fixture",
      })
      expect(usage.scope).toBe(driver === "codex" ? "session" : "interaction")
      expect(metrics.filter((item) => item.tokens !== null)).toHaveLength(driver === "codex" ? 1 : 2)
      if (driver === "claude") {
        expect(usage.cost).toBeNull()
        expect(metrics.find((item) => item.scope === "session")).toMatchObject({
          cost: 0.002,
          pricingBasis: "estimated",
          coverage: "session_tree",
        })
      }
      service.acknowledgeMetric(usage.id)
      expect(service.metrics().some((item) => item.id === usage.id)).toBe(false)
      expect(() => service.answer(run.id, { request: request.id, allow: true, answers: {} })).toThrow(
        "no longer pending",
      )
      await service.prompt(run.id, { id: "question-input", text: "question", delivery: "queue" })
      await until(() => service.read(run.id).requests.length === 1)
      const question = service.read(run.id).requests[0]
      expect(question.kind).toBe("question")
      expect(() => service.answer(run.id, { request: question.id, allow: true, answers: {} })).toThrow("Answer every")
      expect(question.session).toBeUndefined()
      expect(() =>
        service.answer(run.id, {
          request: question.id,
          allow: true,
          answers: { [question.questions[0].id]: "Small" },
          session: true,
        }),
      ).toThrow("cannot be allowed for the session")
      service.answer(run.id, { request: question.id, allow: true, answers: { [question.questions[0].id]: "Small" } })
      await until(() => service.read(run.id).run.state === "ready")
      const before = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      expect(before).not.toContain("redcode_background_wait")
      expect(before).not.toContain("redcode_delegate_task")
      if (driver === "claude") {
        expect(
          service
            .metrics()
            .filter((item) => item.scope === "session")
            .map((item) => item.cost),
        ).toEqual([0.002, 0.004])
        expect(
          service
            .metrics()
            .filter((item) => item.scope === "interaction")
            .every((item) => item.cost === null),
        ).toBe(true)
      }
      await service.prompt(run.id, { id: "permission-input", text: "different payload", delivery: "steer" })
      expect(await Bun.file(path.join(tmp.path, "wire.jsonl")).text()).toBe(before)
      const other = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      await expect(
        service.prompt(other.id, { id: "permission-input", text: "permission", delivery: "queue" }),
      ).rejects.toThrow("another run")
      await service.close(other.id)
      expect(service.read(run.id).run.nativeID).toBe(driver === "codex" ? "thread-fixture" : "claude-fixture")
      await service.close(run.id)
      expect((await service.resume(run.id)).nativeID).toBe(driver === "codex" ? "thread-fixture" : "claude-fixture")
      await service.prompt(run.id, { id: "hold-input", text: "hold", delivery: "queue" })
      await service.prompt(run.id, { id: "queued-input", text: "later", delivery: "queue" })
      expect(service.list().runs.find((item) => item.id === run.id)?.queued).toBe(1)
      expect(service.read(run.id).run.queued).toBe(1)
      if (driver === "claude") {
        // A steer joins the active turn: it is sent at once and the held turn stays open.
        await service.prompt(run.id, { id: "steer-input", text: "now", delivery: "steer" })
        await until(() => service.read(run.id).events.some((event) => event.text === "STEERED now"))
        expect(service.read(run.id).run.state).toBe("running")
        expect(service.read(run.id).run.queued).toBe(1)
      }
      await service.interrupt(run.id)
      expect(service.list().runs.find((item) => item.id === run.id)?.queued).toBe(0)
      await service.close(run.id)
    } finally {
      await service.dispose()
    }
  }, 30_000)
}

for (const driver of ["codex", "claude"] as const) {
  test(`${driver}: explicit background waits stay bounded, owned and separate from task success`, async () => {
    await using tmp = await tmpdir("redcode-harness-wait-")
    const directory = path.join(tmp.path, "state")
    const service = await createHarnesses(directory)
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const other = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      await service.prompt(other.id, { id: "other-tasks", text: "native-tasks", delivery: "queue" })
      await until(() => service.read(other.id).run.state === "ready")
      await service.close(other.id)
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path), backgroundWait: true })
      expect(run.backgroundWait).toBe(true)
      for (const mode of ["wait-success", "wait-timeout", "wait-foreign", "wait-invalid"]) {
        const before = service.read(run.id).events.length
        await service.prompt(run.id, { id: mode, text: mode, delivery: "queue" })
        await until(() => service.read(run.id).run.state === "ready")
        const result = service
          .read(run.id)
          .events.slice(before)
          .find((event) => event.text?.startsWith("WAIT_RESULT "))
        expect(result).toBeDefined()
        const text = result!.text!.slice("WAIT_RESULT ".length)
        if (mode === "wait-foreign" || mode === "wait-invalid") {
          expect(text).toContain(mode === "wait-foreign" ? "this harness run" : "Expected taskID")
          expect(service.read(run.id).tasks?.find((task) => task.title === mode)?.wait).toBeUndefined()
          continue
        }
        const output = Schema.decodeUnknownSync(
          Schema.fromJsonString(
            Schema.Struct({
              state: Schema.Literals(["settled", "timed_out"]),
              task: Harness.Task,
            }),
          ),
        )(text)
        expect(output.state).toBe(mode === "wait-success" ? "settled" : "timed_out")
        expect(output.task.status).toBe(mode === "wait-success" ? "failed" : "running")
        expect(output.task.wait?.state).toBe(output.state)
        expect(output.task.wait?.endedAt).toBeDefined()
      }
      const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
      expect(capture).toContain("redcode_background_wait")
      expect(capture).toContain(driver === "codex" ? '"experimentalApi":true' : '"sdkMcpServers":["redcode_wait"]')
      expect(capture).toContain(driver === "codex" ? '"dynamicTools"' : '"readOnlyHint":true')
      if (driver === "codex") {
        await service.prompt(run.id, { id: "foreign-thread-wait", text: "wait-foreign-thread", delivery: "queue" })
        await until(() => service.read(run.id).run.state === "ready")
        expect(service.read(run.id).tasks?.find((task) => task.title === "wait-foreign-thread")?.wait).toBeUndefined()
      }
      await service.prompt(run.id, { id: "cancel-wait", text: "wait-cancel", delivery: "queue" })
      await until(() => service.read(run.id).tasks?.some((task) => task.wait?.state === "waiting") === true)
      await service.interrupt(run.id)
      expect(service.read(run.id).tasks?.find((task) => task.title === "wait-cancel")).toMatchObject({
        status: "running",
        wait: { state: "cancelled" },
      })
      expect(service.read(run.id).requests).toHaveLength(0)
      await service.close(run.id)
      await service.resume(run.id)
      await service.prompt(run.id, { id: "close-wait", text: "wait-close", delivery: "queue" })
      await until(() => service.read(run.id).tasks?.some((task) => task.wait?.state === "waiting") === true)
      await service.close(run.id)
      expect(service.read(run.id).tasks?.find((task) => task.title === "wait-close")?.wait?.state).toBe("cancelled")
      await service.resume(run.id)
      await service.prompt(run.id, { id: "shutdown-wait", text: "wait-shutdown", delivery: "queue" })
      await until(() => service.read(run.id).tasks?.some((task) => task.wait?.state === "waiting") === true)
      await service.dispose()
      const recovered = await createHarnesses(directory)
      try {
        expect(recovered.read(run.id).tasks?.find((task) => task.title === "wait-shutdown")).toMatchObject({
          status: "unknown",
          wait: { state: "unavailable" },
        })
      } finally {
        await recovered.dispose()
      }
    } finally {
      await service.dispose()
    }
  }, 30_000)
}

test("a Claude subagent's calls nest under the Agent call, which settles with the subagent's report", async () => {
  await using tmp = await tmpdir("redcode-harness-subagent-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    const run = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(run.id, { id: "subagent-input", text: "subagent", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "ready")
    const detail = service.read(run.id)
    expect(detail.events.filter((event) => event.kind === "tool").map((event) => event.tool)).toEqual([
      { id: "agent-1", name: "Agent", status: "succeeded", output: "Found a.txt" },
      { id: "glob-1", name: "Glob", status: "succeeded", output: "a.txt", parent: "agent-1" },
      { id: "agent-2", name: "Agent", status: "succeeded", output: "b.txt" },
    ])
    // A subagent's own tasks stay out of the run's task list.
    expect(detail.todos).toEqual([])
  } finally {
    await service.dispose()
  }
})

test("an instance passes its own variables and arguments, never credentials or Redcode's own flags", async () => {
  await using tmp = await tmpdir("redcode-harness-instance-settings-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    const executablePath = await executable(tmp.path, "claude")
    const configure = (input: Partial<Harness.Config>) =>
      service.configure({ driver: "claude", executable: executablePath, ...input })
    await expect(configure({ environment: { ANTHROPIC_API_KEY: "secret" } })).rejects.toThrow(
      "does not store credentials",
    )
    await expect(configure({ environment: { CLAUDE_CONFIG_DIR: "/elsewhere" } })).rejects.toThrow("managed by Redcode")
    await expect(configure({ arguments: ["--system-prompt", "replace it"] })).rejects.toThrow(
      "--system-prompt is set by Redcode",
    )
    await expect(configure({ arguments: ["--output-format=text"] })).rejects.toThrow(
      "--output-format is set by Redcode",
    )
    const provider = await configure({
      // The instance's own choice wins over the task list Redcode turns on by default.
      environment: { FIXTURE_SETTING: "on", CLAUDE_CODE_ENABLE_TODO_TOOLS: "0" },
      arguments: ["--append-system-prompt-file", "notes.md"],
    })
    expect(provider).toMatchObject({
      environment: { FIXTURE_SETTING: "on", CLAUDE_CODE_ENABLE_TODO_TOOLS: "0" },
      arguments: ["--append-system-prompt-file", "notes.md"],
    })
    const run = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(run.id, { id: "settings-input", text: "settings", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).events.map((event) => event.text)).toContain(
      "SETTINGS on TODO 0 ARGS --append-system-prompt-file notes.md",
    )
    await service.close(run.id)
    // Saving without the settings keeps them; empty settings clear them.
    expect(await configure({ label: "Renamed" })).toMatchObject({ environment: { FIXTURE_SETTING: "on" } })
    const cleared = await configure({ environment: {}, arguments: [] })
    expect(cleared.environment).toBeUndefined()
    expect(cleared.arguments).toBeUndefined()
  } finally {
    await service.dispose()
  }
})

test("a Claude background command runs until its task reports the end", async () => {
  await using tmp = await tmpdir("redcode-harness-background-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    const run = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })
    const call = () => service.read(run.id).events.find((event) => event.tool?.id === "bg-1")?.tool
    await service.prompt(run.id, { id: "background-input", text: "background", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "ready")
    expect(call()).toEqual({ id: "bg-1", name: "Bash", status: "running" })
    await service.prompt(run.id, { id: "background-done-input", text: "background-done", delivery: "queue" })
    await until(() => call()?.status !== "running")
    expect(call()).toEqual({
      id: "bg-1",
      name: "Bash",
      status: "succeeded",
      output: 'Background command "sleep 5" completed (exit code 0)',
    })
    // Closing the run stops a call still running; it never reports a result.
    const second = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(second.id, { id: "background-close-input", text: "background", delivery: "queue" })
    await until(() => service.read(second.id).run.state === "ready")
    const pending = () => service.read(second.id).events.find((event) => event.tool?.id === "bg-1")?.tool?.status
    expect(pending()).toBe("running")
    await service.close(second.id)
    expect(pending()).toBe("stopped")
  } finally {
    await service.dispose()
  }
})

test("Codex takes the run's effort, asks for its plan tool and maps its permission mode onto approvals and the sandbox", async () => {
  await using tmp = await tmpdir("redcode-harness-codex-modes-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const frames = async () =>
      (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
    const cases = [
      [undefined, { approvalPolicy: "on-request", sandbox: "workspace-write" }],
      ["plan", { approvalPolicy: "on-request", sandbox: "workspace-write" }],
      ["auto", { approvalPolicy: "on-request", sandbox: "workspace-write", approvalsReviewer: "auto_review" }],
      [
        "bypassPermissions",
        {
          approvalPolicy: {
            granular: {
              mcp_elicitations: true,
              request_permissions: false,
              rules: false,
              sandbox_approval: false,
              skill_approval: false,
            },
          },
          sandbox: "danger-full-access",
        },
      ],
    ] as const
    for (const [permissionMode, expected] of cases) {
      const run = await service.open({
        driver: "codex",
        directory: AbsolutePath.make(tmp.path),
        effort: "high",
        ...(permissionMode ? { permissionMode } : {}),
      })
      await service.prompt(run.id, { id: `modes-${permissionMode}`, text: "hello", delivery: "queue" })
      await until(() => service.read(run.id).run.state === "ready")
      const start = (await frames()).findLast((frame) => frame.method === "thread/start")
      expect(start.params).toMatchObject(expected)
      // Codex leaves its plan tool off unless the thread asks for it.
      expect(start.params.config).toMatchObject({ "tools.update_plan.enabled": true, model_reasoning_effort: "high" })
      if (!permissionMode) expect(start.params.approvalsReviewer).toBeUndefined()
      const turn = (await frames()).findLast((frame) => frame.method === "turn/start").params
      expect(turn.effort).toBe("high")
      expect(turn.summary).toBe("auto")
      // Every turn names its collaboration mode, with the model Codex reported, so leaving plan mode clears it.
      expect(turn.collaborationMode).toEqual({
        mode: permissionMode === "plan" ? "plan" : "default",
        settings: { model: "fixture-model", reasoning_effort: "high" },
      })
    }
    // Older app-servers can omit reasoningEffort when loading a thread.
    const implicit = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(implicit.id, { id: "implicit", text: "hello", delivery: "queue" })
    await until(() => service.read(implicit.id).run.state === "ready")
    const turn = (await frames()).findLast((frame) => frame.method === "turn/start").params
    expect(turn).not.toHaveProperty("effort")
    expect(turn.collaborationMode.settings).not.toHaveProperty("reasoning_effort")
  } finally {
    await service.dispose()
  }
})

test("Codex asks for extra network and file access, granted for the session or declined", async () => {
  await using tmp = await tmpdir("redcode-harness-codex-permissions-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const run = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    const responses = async () =>
      (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
        .filter((frame) => frame.id === 81 && frame.result)
    await service.prompt(run.id, { id: "permissions-grant", text: "permissions", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    const request = service.read(run.id).requests[0]!
    expect(request).toMatchObject({
      kind: "permission",
      session: true,
      detail: "Fetch the docs\nNetwork access\nwrite /repo/../cache",
    })
    service.answer(run.id, { request: request.id, allow: true, answers: {}, session: true })
    await until(() => service.read(run.id).run.state === "ready")
    await service.prompt(run.id, { id: "permissions-decline", text: "permissions", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    service.answer(run.id, { request: service.read(run.id).requests[0]!.id, allow: false, answers: {} })
    await until(() => service.read(run.id).run.state === "ready")
    expect((await responses()).map((frame) => frame.result)).toEqual([
      { permissions: { network: { enabled: true }, fileSystem: { write: ["/repo/../cache"] } }, scope: "session" },
      { permissions: {}, scope: "turn" },
    ])
  } finally {
    await service.dispose()
  }
})

test("a Codex decline reason that misses its turn becomes the next instruction", async () => {
  await using tmp = await tmpdir("redcode-harness-codex-late-reason-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const run = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(run.id, { id: "late-input", text: "permission", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    const request = service.read(run.id).requests[0]!
    await service.answer(run.id, { request: request.id, allow: false, answers: {}, message: "too late" })
    const frames = async () =>
      (await Bun.file(path.join(tmp.path, "wire.jsonl")).text())
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line))
    await until(() => service.read(run.id).events.some((event) => event.kind === "input" && event.text === "too late"))
    await until(() => service.read(run.id).run.state === "ready")
    const starts = (await frames()).filter((frame) => frame.method === "turn/start")
    expect(starts.at(-1).params.input).toMatchObject([{ type: "text", text: "too late" }])
    expect(service.read(run.id).events.filter((event) => event.text === "too late")).toHaveLength(1)
  } finally {
    await service.dispose()
  }
})

test("Codex rejects unsupported approvals and ignores foreign thread requests", async () => {
  await using tmp = await tmpdir("redcode-harness-boundary-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const run = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(run.id, { id: "unsupported-input", text: "unsupported", delivery: "queue" })
    await until(() => service.read(run.id).requests.length === 1)
    const request = service.read(run.id).requests[0]
    expect(request.kind).toBe("unsupported")
    expect(() => service.answer(run.id, { request: request.id, allow: true, answers: {} })).toThrow(
      "cannot be approved",
    )
    service.answer(run.id, { request: request.id, allow: false, answers: {} })
    await until(() => service.read(run.id).run.state === "ready")
    await service.prompt(run.id, { id: "foreign-input", text: "foreign", delivery: "queue" })
    await until(() => service.read(run.id).run.state === "ready")
    expect(service.read(run.id).requests).toHaveLength(0)
    await service.close(run.id)
  } finally {
    await service.dispose()
  }
})

test("restart requires reconciliation and does not replay ambiguously admitted instructions", async () => {
  await using tmp = await tmpdir("redcode-harness-restart-")
  const directory = path.join(tmp.path, "state")
  const first = await createHarnesses(directory)
  await first.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
  const run = await first.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
  await first.prompt(run.id, { id: "restart-input", text: "hold", delivery: "queue" })
  await first.dispose()
  const capture = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
  const recovered = await createHarnesses(directory)
  try {
    expect(recovered.read(run.id).run.state).toBe("unknown")
    await expect(recovered.resume(run.id)).rejects.toThrow("original process stopped")
    await expect(recovered.close(run.id)).rejects.toThrow("No owned process")
    recovered.reconcile(run.id)
    await recovered.resume(run.id)
    const after = await Bun.file(path.join(tmp.path, "wire.jsonl")).text()
    expect(after.slice(capture.length)).not.toContain("turn/start")
    await recovered.close(run.id)
  } finally {
    await recovered.dispose()
  }
})

test("Claude installation check warns about a CLI older than the tested contract", async () => {
  await using tmp = await tmpdir("redcode-harness-version-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  const inherited = process.env.REDCODE_FIXTURE_VERSION
  try {
    process.env.REDCODE_FIXTURE_VERSION = "2.0.1 (Claude Code)"
    const old = await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    expect(old.detail).toContain("Run `claude update`")
    await expect(service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })).rejects.toThrow("claude update")
    process.env.REDCODE_FIXTURE_VERSION = "9.0.0 (Claude Code)"
    expect((await service.probe("claude")).detail).toBeUndefined()
  } finally {
    if (inherited === undefined) delete process.env.REDCODE_FIXTURE_VERSION
    else process.env.REDCODE_FIXTURE_VERSION = inherited
    await service.dispose()
  }
})

test("Claude checks SDK eligibility again at launch without falling back to subscription access", async () => {
  await using tmp = await tmpdir("redcode-claude-auth-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  const inherited = process.env.REDCODE_FIXTURE_METHOD
  try {
    process.env.REDCODE_FIXTURE_METHOD = "api_key"
    const ready = await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    expect(ready.authenticated).toBeTrue()
    for (const method of ["claude.ai", "oauth_token", "none", "unknown"]) {
      process.env.REDCODE_FIXTURE_METHOD = method
      await expect(service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })).rejects.toThrow("API key")
      const blocked = await service.probe("claude")
      expect(blocked.authenticated).toBeFalse()
      expect(blocked.models).toBeUndefined()
      expect(blocked.limits).toBeUndefined()
    }
  } finally {
    if (inherited === undefined) delete process.env.REDCODE_FIXTURE_METHOD
    else process.env.REDCODE_FIXTURE_METHOD = inherited
    await service.dispose()
  }
})

test("Claude forks a finished run into a new native session and Codex refuses", async () => {
  await using tmp = await tmpdir("redcode-harness-fork-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  try {
    await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") })
    await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })
    const source = await service.open({ driver: "claude", directory: AbsolutePath.make(tmp.path) })
    await service.prompt(source.id, { id: "fork-source", text: "plain", delivery: "queue" })
    await until(() => service.read(source.id).run.state === "ready")
    expect(service.read(source.id).run.nativeID).toBe("claude-fixture")
    const fork = await service.fork(source.id)
    expect(fork).toMatchObject({ nativeID: "claude-fixture", fork: true })
    await service.prompt(fork.id, { id: "fork-input", text: "plain", delivery: "queue" })
    await until(() => service.read(fork.id).run.state === "ready")
    // The forked native identity replaces the source's, so a later resume continues the fork.
    expect(service.read(fork.id).run).toMatchObject({ nativeID: "claude-fork", fork: false })
    expect(service.read(source.id).run.nativeID).toBe("claude-fixture")
    const codex = await service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path) })
    await expect(service.fork(codex.id)).rejects.toThrow("cannot fork")
  } finally {
    await service.dispose()
  }
})

test("harness processes never inherit the identity or credentials of a Claude Code host session", () => {
  const environment = harnessEnvironment({
    CLAUDE_CODE_BRIDGE_SESSION_ID: "host-bridge",
    CLAUDE_CODE_SESSION_ACCESS_TOKEN: "host-token",
    CLAUDE_CODE_CHILD_NOTES_DIR: "/host/notes",
    CLAUDE_CODE_ENTRYPOINT: "redcode",
    CLAUDE_CODE_USE_BEDROCK: "1",
  })
  // Redcode never labels itself as the CLI's entrypoint, nor inherits a host's label.
  expect(environment.CLAUDE_CODE_ENTRYPOINT).toBeUndefined()
  expect(environment.CLAUDE_CODE_BRIDGE_SESSION_ID).toBeUndefined()
  expect(environment.CLAUDE_CODE_SESSION_ACCESS_TOKEN).toBeUndefined()
  expect(environment.CLAUDE_CODE_CHILD_NOTES_DIR).toBeUndefined()
  // Provider settings the user chose still reach the CLI.
  expect(environment.CLAUDE_CODE_USE_BEDROCK).toBe("1")
})

test("provider sign-in keeps Codex completion authoritative and leaves Claude sign-in to its own terminal flow", async () => {
  await using tmp = await tmpdir("redcode-harness-login-")
  const service = await createHarnesses(path.join(tmp.path, "state"))
  const inherited = process.env.CLAUDECODE
  process.env.CLAUDECODE = "1"
  try {
    // Codex names its windows by length; a model-scoped bucket keeps its name.
    expect(
      (await service.configure({ driver: "codex", executable: await executable(tmp.path, "codex") })).limits,
    ).toEqual([
      { window: "five_hour", used: 20, resetsAt: "2026-11-20T00:00:00.000Z" },
      { window: "seven_day", used: 100, resetsAt: "2026-11-20T14:25:30.000Z" },
      // A model's windows share one label, so its fullest window stands for it.
      { window: "model", model: "Fable", used: 40, resetsAt: "2026-11-20T14:25:30.000Z" },
    ])
    expect(
      await service.configure({ driver: "claude", executable: await executable(tmp.path, "claude") }),
    ).toMatchObject({
      authenticated: true,
      account: { method: "api_key" },
      models: [{ id: "opus", label: "Opus", recommended: false }],
    })
    await service.login("codex")
    await until(() => service.loginStatus("codex").state === "complete")
    await expect(service.login("claude")).rejects.toThrow("Claude Agent SDK")
    await expect(
      service.open({ driver: "codex", directory: AbsolutePath.make(tmp.path), permissionMode: "acceptEdits" }),
    ).rejects.toThrow("codex has no acceptEdits permission mode")
    expect(service.loginStatus("claude").state).toBe("failed")
    expect(service.list().runs).toHaveLength(0)
  } finally {
    if (inherited === undefined) delete process.env.CLAUDECODE
    else process.env.CLAUDECODE = inherited
    await service.dispose()
  }
})

for (const driver of ["codex", "claude"] as const) {
  test(`${driver}: native task observations retain identity, classification and terminal state across restart`, async () => {
    await using tmp = await tmpdir("redcode-harness-tasks-")
    const directory = path.join(tmp.path, "state")
    const service = await createHarnesses(directory)
    const saved = { id: "" }
    try {
      await service.configure({ driver, executable: await executable(tmp.path, driver) })
      const run = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      saved.id = run.id
      await service.prompt(run.id, { id: "task-observation", text: "native-tasks", delivery: "queue" })
      await until(() => service.read(run.id).tasks?.length === 3 && service.read(run.id).run.state === "ready")
      const tasks = service.read(run.id).tasks!
      expect(tasks.some((task) => task.id === "foreign-task")).toBe(false)
      expect(tasks.find((task) => task.id === "native-unknown")?.status).toBe("unknown")
      const finished = tasks.find((task) => task.id === (driver === "claude" ? "native-monitor" : "native-command"))!
      expect(finished.status).toBe("succeeded")
      expect(finished.output).toBe(driver === "claude" ? "deployment healthy" : "checks passed")
      expect(finished.kind).toBe(driver === "claude" ? "monitor" : "command")
      if (driver === "claude") {
        expect(finished).toMatchObject({
          parentTaskID: "native-parent",
          toolUseID: "monitor-call",
          outputFile: "/native/task-output.txt",
        })
        expect(tasks.find((task) => task.id === "native-active")?.kind).toBe("command")
        expect(tasks.find((task) => task.id === "native-unknown")?.kind).toBe("unknown")
      }
      if (driver === "codex") {
        expect(finished.processID).toBe("pty-42")
        expect(tasks.find((task) => task.id === "native-active")).toMatchObject({ truncated: true, status: "running" })
        expect(tasks.find((task) => task.id === "native-active")?.output).toEndWith("tail")
        expect(tasks.find((task) => task.id === "native-active")?.output.length).toBe(64000)
      }
      const other = await service.open({ driver, directory: AbsolutePath.make(tmp.path) })
      expect(service.read(other.id).tasks).toEqual([])
      await service.close(other.id)
    } finally {
      await service.dispose()
    }
    const recovered = await createHarnesses(directory)
    try {
      expect(recovered.read(saved.id).tasks?.find((task) => task.id === "native-active")?.status).toBe("unknown")
      expect(recovered.read(saved.id).tasks?.find((task) => task.status === "succeeded")?.output).toBe(
        driver === "claude" ? "deployment healthy" : "checks passed",
      )
      expect(recovered.read(saved.id).run.state).toBe("unknown")
    } finally {
      await recovered.dispose()
    }
  }, 30000)
}
