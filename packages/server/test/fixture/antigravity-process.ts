import { createInterface } from "node:readline"
import { appendFileSync, existsSync } from "node:fs"

// Exercise the real stdio boundary without reading a user's account or opening a browser.
if (process.argv.includes("--version")) {
  console.log(process.env.REDCODE_FIXTURE_VERSION ?? "1.5.1")
  process.exit(0)
}
if (process.argv.includes("login") && process.argv.includes("--status")) {
  console.log("fixture account identity")
  process.exit(1)
}

const reply = (id: string, result: unknown) => console.log(JSON.stringify({ jsonrpc: "2.0", id, result }))
let original: string | undefined
const recoverable = existsSync(process.argv[3] + ".resume")
for await (const line of createInterface({ input: process.stdin })) {
  const frame = JSON.parse(line)
  if (recoverable) appendFileSync(process.argv[3], line + "\n")
  if (frame.method === "initialize") {
    reply(frame.id, {
      protocolVersion: 1,
      agentInfo: { name: "agy", version: "1.5.1" },
      agentCapabilities: { loadSession: recoverable, sessionCapabilities: { resume: recoverable ? {} : false } },
    })
  } else if (frame.method === "session/new") {
    reply(frame.id, { sessionId: recoverable ? crypto.randomUUID() : "fixture-session" })
  } else if (frame.method === "session/resume") {
    reply(frame.id, {})
  } else if (frame.method === "session/prompt") {
    if (frame.params.prompt[0].text === "Approve first") {
      original = frame.id
      console.log(JSON.stringify({
        jsonrpc: "2.0", id: "approve", method: "session/request_permission",
        params: {
          sessionId: "fixture-session",
          toolCall: { toolCallId: "read", title: "Read project files?", kind: "read" },
          options: [
            { optionId: "allow", name: "Allow once", kind: "allow_once" },
            { optionId: "deny", name: "Reject", kind: "reject_once" },
          ],
        },
      }))
      continue
    }
    if (frame.params.prompt[0].text === "Follow up") {
      appendFileSync(process.argv[3], original ? "concurrent\n" : "delivered\n")
      reply(frame.id, { stopReason: "end_turn" })
      continue
    }
    if (recoverable) {
      if (frame.params.prompt[0].text !== "hold") reply(frame.id, { stopReason: "end_turn" })
      continue
    }
    if (!original) {
      original = frame.id
      continue
    }
    // The steer can finish before the original prompt asks for input.
    reply(frame.id, { stopReason: "end_turn" })
    console.log(
      JSON.stringify({
        jsonrpc: "2.0",
        id: "pick",
        method: "session/request_permission",
        params: {
          sessionId: "fixture-session",
          toolCall: { toolCallId: "interaction_color", title: "Which color?" },
          options: [
            { optionId: "r", name: "Red" },
            { optionId: "b", name: "Blue" },
          ],
        },
      }),
    )
  } else if (frame.id === "approve" && original) {
    reply(original, { stopReason: "end_turn" })
    original = undefined
  } else if (frame.id === "pick" && original) {
    reply(original, { stopReason: frame.result?.outcome?.optionId === "b" ? "end_turn" : "refusal" })
    original = undefined
  }
}
