import { expect, test } from "bun:test"
import { mkdir, writeFile } from "node:fs/promises"
import path from "node:path"
import { AbsolutePath } from "@opencode/schema/schema"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { createHarnesses } from "../src/harness"

const executable = process.env.REDCODE_TEST_CODEX_EXECUTABLE

test.skipIf(!executable)(
  "installed Codex sends the thread effort to the model across a host restart",
  async () => {
    await using tmp = await tmpdir("redcode-codex-effort-")
    const directory = AbsolutePath.make(path.join(tmp.path, "workspace"))
    const home = AbsolutePath.make(path.join(tmp.path, "profile"))
    await Promise.all([mkdir(directory), mkdir(home)])

    const efforts: unknown[] = []
    using provider = Bun.serve({
      hostname: "127.0.0.1",
      port: 0,
      async fetch(request) {
        if (request.method !== "POST" || new URL(request.url).pathname !== "/v1/responses")
          return new Response(null, { status: 404 })
        const bytes = new Uint8Array(await request.arrayBuffer())
        const decoded = request.headers.get("content-encoding") === "zstd" ? Bun.zstdDecompressSync(bytes) : bytes
        efforts.push(JSON.parse(new TextDecoder().decode(decoded)).reasoning?.effort)
        const id = `resp_fixture_${efforts.length}`
        const item = {
          type: "message",
          id: `msg_${id}`,
          role: "assistant",
          status: "completed",
          content: [{ type: "output_text", text: "OK", annotations: [] }],
        }
        const events = [
          { type: "response.created", response: { id, status: "in_progress", output: [] } },
          {
            type: "response.output_item.added",
            output_index: 0,
            item: { ...item, status: "in_progress", content: [] },
          },
          { type: "response.output_text.delta", item_id: item.id, output_index: 0, content_index: 0, delta: "OK" },
          { type: "response.output_item.done", output_index: 0, item },
          { type: "response.completed", response: { id, status: "completed", output: [item] } },
        ]
        return new Response(
          events
            .map(
              (event, sequence_number) =>
                `event: ${event.type}\ndata: ${JSON.stringify({ ...event, sequence_number })}\n\n`,
            )
            .join(""),
          {
            headers: { "Content-Type": "text/event-stream" },
          },
        )
      },
    })
    await writeFile(
      path.join(home, "config.toml"),
      [
        'model_reasoning_effort = "low"',
        'model_provider = "fixture"',
        "[model_providers.fixture]",
        'name = "Local fixture"',
        `base_url = "${provider.url.origin}/v1"`,
        'wire_api = "responses"',
        "[analytics]",
        "enabled = false",
        "[feedback]",
        "enabled = false",
      ].join("\n"),
    )
    const state = path.join(tmp.path, "state")
    let service = await createHarnesses(state)
    const ask = async (id: string, promptID: string) => {
      const before = efforts.length
      await service.prompt(id, { id: promptID, text: "Return OK", delivery: "queue" })
      const end = Date.now() + 20_000
      while (Date.now() < end) {
        const { state } = service.read(id).run
        if (state === "failed" || (efforts.length > before && state === "ready")) break
        await Bun.sleep(25)
      }
      expect(service.read(id).run).toMatchObject({ state: "ready" })
      expect(efforts.length - before).toBe(1)
    }
    try {
      await service.configure({
        driver: "codex",
        executable: executable!,
        home,
        environment: {
          HTTPS_PROXY: "http://127.0.0.1:1",
          HTTP_PROXY: "http://127.0.0.1:1",
          ALL_PROXY: "http://127.0.0.1:1",
          NO_PROXY: "localhost,127.0.0.1",
        },
      })
      const options = { driver: "codex" as const, model: "gpt-6-luna", directory }
      const high = await service.open({ ...options, effort: "high" })
      const inherit = await service.open(options)
      await ask(high.id, "first")
      await ask(inherit.id, "default")
      await service.dispose()
      service = await createHarnesses(state)
      // A local CLI requires confirmation after its owning host stops. The test closed that host above.
      expect(service.read(high.id).run.state).toBe("unknown")
      service.reconcile(high.id)
      const resumed = await service.resume(high.id)
      expect(resumed.nativeID).toBe(high.nativeID)
      await ask(high.id, "after-restart")
      expect(efforts).toEqual(["high", "low", "high"])
    } finally {
      await service.dispose()
    }
  },
  90_000,
)
