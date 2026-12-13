import { appendFileSync } from "node:fs"
import { createInterface } from "node:readline"

const [, capture, ...args] = process.argv.slice(2)
if (args.includes("--version")) {
  console.log("fixture-cli 1.0")
  process.exit(0)
}
appendFileSync(capture, JSON.stringify({ environment: { CODEX_HOME: process.env.CODEX_HOME ?? null } }) + "\n")

const threads = { count: 0 }
const managed = args.find((arg) => arg.startsWith("model_providers.openai_token_sharing="))
const managedProvider = managed ? "openai_token_sharing" : undefined
const approvals = new Map<string, { thread: string; turn: string }>()
const send = (value: object) => console.log(JSON.stringify(value))
const complete = (thread: string, turn: string, text: string) => {
  send({ method: "item/agentMessage/delta", params: { threadId: thread, turnId: turn, delta: text } })
  send({ method: "turn/completed", params: { threadId: thread, turn: { id: turn, status: "completed" } } })
}

for await (const line of createInterface({ input: process.stdin })) {
  appendFileSync(capture, line + "\n")
  const value = JSON.parse(line)
  if (value.method === "initialize") {
    send({ id: value.id, result: {} })
    continue
  }
  if (value.method === "account/read") {
    send({ id: value.id, result: { account: { type: "chatgpt" } } })
    continue
  }
  // Like a Codex release without usage windows.
  if (value.method === "account/rateLimits/read") {
    send({ id: value.id, error: { code: -32601, message: "Method not found" } })
    continue
  }
  if (value.method === "model/list") {
    send({ id: value.id, result: { data: [], nextCursor: null } })
    continue
  }
  if (value.method === "thread/start" || value.method === "thread/resume") {
    const id = value.method === "thread/start" ? `thread-${++threads.count}` : value.params.threadId
    send({
      id: value.id,
      result: {
        thread: { id }, model: value.params.model, modelProvider: managedProvider,
        reasoningEffort: value.params.config?.model_reasoning_effort ?? "low",
      },
    })
    continue
  }
  if (value.method === "turn/start") {
    const thread = value.params.threadId
    const turn = `turn-${value.id}`
    const text = value.params.input[0].text
    if (managed) {
      const command = JSON.parse(managed.match(/auth=\{command=("(?:\\.|[^"])*")/)?.[1] ?? "null")
      const args = JSON.parse(managed.match(/,args=(\[.*?\]),timeout_ms/)?.[1] ?? "null")
      const child = Bun.spawn([command, ...args], { stdout: "pipe", stderr: "pipe" })
      const token = await new Response(child.stdout).text()
      if (await child.exited || !token) {
        send({ id: value.id, error: { code: -32000, message: "Managed token command failed" } })
        continue
      }
      // Access tokens are checked by the parent fixture through a one-way hash.
      appendFileSync(capture, JSON.stringify({ accessHash: new Bun.CryptoHasher("sha256").update(token).digest("hex") }) + "\n")
    }
    send({ id: value.id, result: { turn: { id: turn } } })
    send({ method: "turn/started", params: { threadId: thread, turn: { id: turn } } })
    if (text === "reroute") {
      send({ method: "model/rerouted", params: { threadId: thread, turnId: turn, fromModel: value.params.model, toModel: "fallback-model", reason: "fixture" } })
      send({ method: "mcpServer/startupStatus/updated", params: { threadId: thread, name: "project tools", status: "starting" } })
      continue
    }
    if (text === "hold") continue
    if (text === "snapshot") {
      const item = { type: "agentMessage", id: "answer", text: `${thread}:recovered` }
      const items = [item, { ...item, id: "cancelled", text: "", status: "interrupted" }]
      send({ method: "turn/completed", params: { threadId: thread, turn: { id: turn, status: "completed", items } } })
      continue
    }
    if (text === "permission") {
      const request = `permission-${thread}`
      approvals.set(request, { thread, turn })
      send({
        id: request,
        method: "item/commandExecution/requestApproval",
        params: { threadId: thread, turnId: turn, command: `echo ${thread}` },
      })
      continue
    }
    complete(thread, turn, `${thread}:${text}`)
    continue
  }
  if (value.method === "turn/interrupt") {
    send({ id: value.id, result: {} })
    send({
      method: "turn/completed",
      params: { threadId: value.params.threadId, turn: { id: value.params.turnId, status: "interrupted" } },
    })
    continue
  }
  const approval = approvals.get(String(value.id))
  if (!approval || (!value.result && !value.error)) continue
  approvals.delete(String(value.id))
  complete(approval.thread, approval.turn, `${approval.thread}:approved`)
}
