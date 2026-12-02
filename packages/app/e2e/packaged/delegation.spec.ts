import { chromium, expect, test, type Page } from "@playwright/test"
import { chmod, copyFile, writeFile } from "node:fs/promises"
import { execFile } from "node:child_process"
import { promisify } from "node:util"
import { createServer } from "node:http"
import path from "node:path"
import { sessionHref } from "../utils/app"
import { packagedFlow } from "../utils/packaged-flow"

test("streams each executor's permission and delivers both results to the parent in Electron and on the web", async ({}, info) => {
  const fixture = await packagedFlow()
  const sessionID = "ses_packaged_delegation"
  const title = "Two delegated reviews"
  let launched = false
  const model = createServer(async (req, res) => {
    if (req.url !== "/v1/chat/completions") return void res.writeHead(404).end()
    let body = ""
    for await (const chunk of req) body += chunk
    const tools = JSON.parse(body).tools ?? []
    const start = !launched && tools.some((tool: { function?: { name: string } }) => tool.function?.name === "external_delegate")
    if (start) launched = true
    const delta = start ? { role: "assistant", tool_calls: ["codex", "claude"].map((driver, index) => ({
      index, id: "delegate_" + driver, type: "function", function: {
        name: "external_delegate", arguments: JSON.stringify({ action: "delegate", driver, task: "gated permission" }),
      },
    })) } : { role: "assistant", content: "Parent acknowledged." }
    const frame = (delta: object, finish_reason: string | null) => "data: " + JSON.stringify({
      id: "fixture", object: "chat.completion.chunk", model: "chat", choices: [{ index: 0, delta, finish_reason }],
    }) + "\n\n"
    res.writeHead(200, { "content-type": "text/event-stream" })
    res.end(frame(delta, null) + frame({}, start ? "tool_calls" : "stop") + "data: [DONE]\n\n")
  })
  const browser = await chromium.launch({ channel: process.platform === "win32" ? "msedge" : "chrome" })
  const pages: Page[] = []
  try {
    await new Promise<void>((resolve) => model.listen(0, "127.0.0.1", resolve))
    const address = model.address()
    if (!address || typeof address === "string") throw new Error("Missing model fixture port")
    await writeFile(path.join(fixture.directory, "opencode.json"), JSON.stringify({ providers: { fixture: {
      package: "@opencode/ai/providers/openai-compatible", settings: { baseURL: `http://127.0.0.1:${address.port}/v1`, apiKey: "fixture" },
      models: { chat: { name: "Fixture", capabilities: { tools: true }, limit: { context: 100_000 } } },
    } } }))
    const { page } = await fixture.launch()
    pages.push(page)
    const entry = await fixture.registration()
    if (!entry) throw new Error("Missing server registration")
    const origin = new URL(entry.url).origin
    const web = await browser.newPage({ viewport: { width: 1440, height: 960 } })
    // Authenticate only the server belonging to this fixture, including its event stream.
    await web.route(origin + "/**", (route) => route.continue({ headers: {
      ...route.request().headers(), authorization: "Basic " + Buffer.from("opencode:" + entry.password).toString("base64"),
    } }))
    pages.push(web)
    const win = process.platform === "win32"
    const source = path.resolve("../server/test/fixture/harness-process.ts")
    if (win) {
      const entry = path.join(fixture.directory, "harness-fixture.ts")
      await writeFile(entry, [
        'import path from "node:path"',
        'const driver = path.parse(process.execPath).name',
        'process.argv.splice(2, 0, driver, path.join(path.dirname(process.execPath), driver + ".jsonl"))',
        "await import(" + JSON.stringify(source.replaceAll("\\", "/")) + ")",
      ].join("\n"))
      await promisify(execFile)("bun", ["build", entry, "--compile", "--outfile", path.join(fixture.directory, "codex.exe")])
      await copyFile(path.join(fixture.directory, "codex.exe"), path.join(fixture.directory, "claude.exe"))
    }
    for (const driver of ["codex", "claude"]) {
      const wrapper = path.join(fixture.directory, driver + (win ? ".exe" : ".sh"))
      const log = path.join(fixture.directory, driver + ".jsonl")
      if (!win) {
        await writeFile(wrapper, `#!/bin/sh\nexec bun "${source}" ${driver} "${log}" "$@"\n`)
        await chmod(wrapper, 0o700)
      }
      await fixture.request("/api/harness/config", { driver, executable: wrapper })
    }
    const route = "/api/session/" + sessionID
    await fixture.request("/api/session", { id: sessionID, title, agent: "build", model: { providerID: "fixture", id: "chat" },
      location: { directory: fixture.directory }, permissions: [{ action: "*", resource: "*", effect: "allow" }] })
    await page.reload()
    await page.locator('[data-component="home-session-row"]').filter({ hasText: title }).click()
    await web.goto(origin + sessionHref(sessionID, origin))
    await fixture.request(route + "/prompt", { text: "Delegate one review to Codex and one to Claude." })
    const panel = (p: Page) => p.locator('[data-component="session-outputs"]')
    const row = (p: Page, driver: string) => panel(p).getByText(driver + " · gated permission", { exact: true }).locator("..")
    for (const p of pages) {
      const toggle = panel(p).locator("button[aria-expanded]").first()
      await expect(toggle).toBeVisible()
      if (await toggle.getAttribute("aria-expanded") === "false") await toggle.click()
      for (const name of ["Codex", "Claude"]) await expect(row(p, name)).toBeVisible()
    }
    type Activity = { children: { driver: string; runID: string; requests: { id: string }[] }[] }
    const snapshot = () => fixture.request<Activity>("/api/harness/sessions/" + sessionID + "/activity")
    for (const driver of ["codex", "claude"]) {
      await writeFile(path.join(fixture.directory, driver + ".jsonl.allow"), "")
      for (const p of pages) {
        await expect(row(p, driver === "codex" ? "Codex" : "Claude")).toContainText("Permission request")
        if (driver === "codex") await expect(row(p, "Claude")).not.toContainText("Permission request")
      }
    }
    for (const [index, p] of pages.entries()) await info.attach(index ? "web-wait" : "desktop-wait", { body: await panel(p).screenshot(), contentType: "image/png" })
    for (const driver of ["codex", "claude"]) {
      const child = (await snapshot()).children.find((item) => item.driver === driver)!
      await fixture.request("/api/harness/runs/" + child.runID + "/answer", { request: child.requests[0]!.id, allow: true, answers: {} })
      for (const p of pages) {
        await expect(row(p, driver === "codex" ? "Codex" : "Claude")).toContainText("Delivered")
        if (driver === "codex") await expect(row(p, "Claude")).toContainText("Permission request")
      }
    }
    const messages = await fixture.request<{ data: { messages: { type: string; metadata?: { source?: string; taskID?: string } }[] } }>("/api/experimental/session/" + sessionID + "/export")
    const receipts = messages.data.messages.filter((m) => m.type === "synthetic" && m.metadata?.source === "external-delegation")
    expect(receipts).toHaveLength(2)
    expect(new Set(receipts.map((r) => r.metadata?.taskID)).size).toBe(2)
    for (const [index, p] of pages.entries()) await info.attach(index ? "web-delivery" : "desktop-delivery", { body: await panel(p).screenshot(), contentType: "image/png" })
  } catch (error) {
    const path = "/api/experimental/session/" + sessionID + "/export"
    const history = await fixture.request<{ data: { messages: unknown[] } }>(path).catch(() => undefined)
    if (history) await info.attach("fixture-transcript", { body: JSON.stringify(history.data.messages), contentType: "application/json" })
    for (const [index, page] of pages.entries()) {
      const body = await page.locator("body").innerText({ timeout: 2000 }).catch(() => undefined)
      if (body) await info.attach(index ? "web-view" : "desktop-view", { body, contentType: "text/plain" })
    }
    throw error
  } finally {
    await browser.close()
    await fixture.close()
    model.closeAllConnections()
    model.close()
  }
})
