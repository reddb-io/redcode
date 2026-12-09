import { createServer } from "node:http"
import { writeFile } from "node:fs/promises"
import path from "node:path"

export async function desktopToolFixture(directory: string) {
  let diagnostic: string | undefined
  let selected = false
  const model = createServer(async (request, response) => {
    if (request.url !== "/v1/chat/completions") return void response.writeHead(404).end()
    let body = ""
    for await (const chunk of request) body += chunk
    const payload = JSON.parse(body) as {
      messages: { role: string; content: unknown }[]
      tools?: { function: { name: string } }[]
    }
    const system = JSON.stringify(payload.messages.filter((message) => message.role === "system" || message.role === "developer"))
    diagnostic ??= system.match(/(?:No desktop browser is attached to this conversation|The desktop browser is (?:connecting to this conversation|attached to this conversation but has no open tabs))\./)?.[0]
    const call = !selected && payload.tools?.some((tool) => tool.function.name === "inspector_inspect")
    if (call) selected = true
    const delta = call
      ? { role: "assistant", tool_calls: [{ index: 0, type: "function", id: "inspect_1", function: { name: "inspector_inspect", arguments: "{}" } }] }
      : { role: "assistant", content: diagnostic ?? "No browser diagnostic received." }
    const frame = (delta: object, finish_reason: string | null) => "data: " + JSON.stringify({
      id: "inspection", object: "chat.completion.chunk", model: "chat", choices: [{ index: 0, delta, finish_reason }],
    }) + "\n\n"
    response.writeHead(200, { "content-type": "text/event-stream" })
    response.end(frame(delta, null) + frame({}, call ? "tool_calls" : "stop") + "data: [DONE]\n\n")
  })
  await new Promise<void>((resolve, reject) => model.once("error", reject).listen(0, "127.0.0.1", resolve))
  const close = () => { model.closeAllConnections(); model.close() }
  try {
    const address = model.address()
    if (!address || typeof address === "string") throw new Error("Expected a loopback port")
    await writeFile(path.join(directory, "opencode.json"), JSON.stringify({
      providers: { fixture: { package: "@opencode/ai/providers/openai-compatible",
        settings: { baseURL: `http://127.0.0.1:${address.port}/v1`, apiKey: "fixture" },
        models: { chat: { name: "Fixture", capabilities: { tools: true }, limit: { context: 100_000 } } },
      } },
      mcp: { servers: { inspector: { type: "local", protocol: "legacy", codemode: false,
        command: [process.execPath, path.resolve("e2e/utils/desktop-tool-server.mjs")] } } },
    }))
    return { diagnostic: () => diagnostic, close }
  } catch (error) {
    close()
    throw error
  }
}
