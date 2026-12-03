import { expect, test, type Page } from "@playwright/test"
import { writeFile } from "node:fs/promises"
import { createServer } from "node:http"
import path from "node:path"
import { packagedFlow } from "../utils/packaged-flow"
import { expectSessionTitle } from "../utils/waits"

const step = "Implement the approved checkout."
const buildReply = "Build received the approved checkout plan."

async function modelFixture() {
  const offered: string[][] = []
  const used = new Set<string>()
  let saidBuildReply = false
  let designID = ""
  const server = createServer(async (request, response) => {
    if (request.url !== "/v1/chat/completions" || request.method !== "POST") {
      response.writeHead(404).end()
      return
    }
    let raw = ""
    for await (const chunk of request) raw += String(chunk)
    const input: { tools?: { function: { name: string } }[] } = JSON.parse(raw)
    const tools = (input.tools ?? []).map((tool) => tool.function.name)
    offered.push(tools)
    const next = !used.has("design_exit")
      ? { name: "design_exit", arguments: { id: designID, noTargets: true } }
      : {
          name: "plan_exit",
          arguments: {
            content: `# Checkout implementation\n\n${step}\n`,
            tasks: [{ key: "checkout", content: step, criterion: "Checkout matches the approved design", quote: step }],
          },
        }
    const call = tools.includes(next.name) && !used.has(next.name)
    if (call) used.add(next.name)
    const chunk = (delta: object, finish_reason: string | null, usage?: object) =>
      `data: ${JSON.stringify({
        id: "fixture-completion",
        object: "chat.completion.chunk",
        model: "chat",
        choices: [{ index: 0, delta, finish_reason }],
        usage,
      })}\n\n`
    const reply = !used.has("plan_exit")
      ? "Waiting for design approval."
      : saidBuildReply
        ? "Fixture follow-up."
        : buildReply
    if (!call && reply === buildReply) saidBuildReply = true
    const delta = call
      ? {
          role: "assistant",
          tool_calls: [
            {
              index: 0,
              id: `call_${next.name}`,
              type: "function",
              function: {
                name: next.name,
                arguments: JSON.stringify(next.arguments),
              },
            },
          ],
        }
      : { role: "assistant", content: reply }
    response.writeHead(200, { "Content-Type": "text/event-stream" })
    response.end(
      chunk(delta, null) +
        chunk({}, call ? "tool_calls" : "stop", { prompt_tokens: 10, completion_tokens: 10, total_tokens: 20 }) +
        "data: [DONE]\n\n",
    )
  })
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject)
    server.listen(0, "127.0.0.1", resolve)
  })
  const address = server.address()
  if (!address || typeof address === "string") throw new Error("Expected a loopback model endpoint")
  return {
    baseURL: `http://127.0.0.1:${address.port}/v1`,
    design: (id: string) => {
      designID = id
    },
    offered,
    close: () =>
      new Promise<void>((resolve) => {
        server.close(() => resolve())
        server.closeAllConnections()
      }),
  }
}

test("approves a Design, reviews the Plan, and starts Build in the same packaged conversation", async ({}, info) => {
  const fixture = await packagedFlow()
  const provider = await modelFixture()
  const sessionID = "ses_packaged_design_handoff"
  const title = "Packaged checkout handoff"
  const model = { providerID: "fixture", id: "chat" }
  const route = `/api/session/${sessionID}`
  let window: Page | undefined
  try {
    await writeFile(
      path.join(fixture.directory, "opencode.json"),
      JSON.stringify({
        providers: {
          fixture: {
            package: "@opencode/ai/providers/openai-compatible",
            settings: { baseURL: provider.baseURL, apiKey: "fixture-key" },
            models: { chat: { name: "Fixture Chat", capabilities: { tools: true }, limit: { context: 100_000 } } },
          },
        },
      }),
    )
    const { page } = await fixture.launch()
    window = page
    await fixture.request("/api/session", {
      id: sessionID,
      title,
      agent: "design",
      model,
      location: { directory: fixture.directory },
      permissions: [{ action: "*", resource: "*", effect: "allow" }],
    })
    const designRoute = `/design/session/${sessionID}`
    const document = await fixture.requestJson<{ id: string }>(designRoute, {
      name: "Checkout",
      journey: "new",
      engine: "html",
      kind: "screen",
    })
    await fixture.request(`${designRoute}/${document.id}/revision`, { name: "Checkout" })
    provider.design(document.id)
    // Reload Home's persisted inventory, then navigate through the production desktop session link.
    await page.reload()
    await page.locator('[data-component="home-session-row"]').filter({ hasText: title }).click({ timeout: 30_000 })
    await expectSessionTitle(page, title)
    const agent = async () => (await fixture.requestJson<{ data: { agent: string } }>(route)).data.agent

    await fixture.request(`/api/experimental/session/${sessionID}/goal`, {
      objective: "Design and implement a checkout",
      agent: "design",
      model,
      stopAfter: "design",
      maxTurns: 8,
    })
    const approval = page.locator('[data-component="dock-prompt"][data-kind="question"]')
    await expect(approval.getByText(/^Approve Checkout, revision /)).toBeVisible()
    expect(await agent()).toBe("design")
    await approval.getByRole("radio", { name: /^Approve\b/ }).click()
    await approval.getByRole("button", { name: "Submit", exact: true }).click()

    const plan = page.getByRole("region", { name: "Plan approval" })
    await expect(plan.getByRole("heading", { name: "Checkout implementation" })).toBeVisible()
    expect(await agent()).toBe("plan")
    await plan.getByRole("button", { name: "Execute", exact: true }).click()
    await expect.poll(agent).toBe("build")
    await expect(page.getByText(buildReply, { exact: true })).toBeVisible()
    await expectSessionTitle(page, title)
    await fixture.quit()
  } catch (error) {
    if (window) {
      await info.attach("desktop-view", {
        body: `${window.url()}\n${await window
          .locator("body")
          .innerText({ timeout: 2_000 })
          .catch(() => "")}`,
        contentType: "text/plain",
      })
      const screenshot = await window.screenshot({ timeout: 3_000 }).catch(() => undefined)
      if (screenshot) await info.attach("desktop", { body: screenshot, contentType: "image/png" })
    }
    throw error
  } finally {
    await info.attach("fixture-tool-catalogs", {
      body: JSON.stringify(provider.offered),
      contentType: "application/json",
    })
    await fixture.close()
    await provider.close()
  }
})
