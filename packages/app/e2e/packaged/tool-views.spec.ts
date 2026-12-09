import { expect, test } from "@playwright/test"
import { desktopToolFixture } from "../utils/desktop-tool-fixture"
import { packagedFlow } from "../utils/packaged-flow"
import { expectSessionTitle } from "../utils/waits"

test("reports the browser attachment in the conversation and opens the inspector's MCP App", async ({}, info) => {
  const fixture = await packagedFlow()
  const provider = await desktopToolFixture(fixture.directory)
  try {
    const { page } = await fixture.launch()
    const id = "ses_desktop_inspection"
    const title = "Desktop records inspection"
    await fixture.request("/api/session", {
      id, title, agent: "build", model: { providerID: "fixture", id: "chat" },
      location: { directory: fixture.directory }, permissions: [{ action: "*", resource: "*", effect: "allow" }],
    })
    await page.reload()
    await page.locator('[data-component="home-session-row"]').filter({ hasText: title }).click()
    await expectSessionTitle(page, title)
    const query = new URLSearchParams({ "location[directory]": fixture.directory })
    const catalog = await fixture.requestJson<{ data: { server: string; name: string }[] }>(`/api/mcp/tool?${query}`)
    expect(catalog.data.map(({ server, name }) => `${server}_${name}`)).toContain("inspector_inspect")
    await fixture.request(`/api/session/${id}/prompt`, { text: "Inspect the records and tell me whether you can use a page in this conversation." })
    await expect.poll(provider.diagnostic).toBeTruthy()
    await expect(page.getByText(provider.diagnostic()!, { exact: true })).toBeVisible()
    const summary = page.locator('[data-component="turn-summary"]')
    if ((await summary.getAttribute("aria-expanded")) === "false") await summary.click()
    // Grouped tool calls have their own disclosure inside the turn's step list.
    const group = page.locator('[data-component="context-tool-group-trigger"]')
    if (await group.isVisible()) await group.click()
    console.info("Inspection timeline:", await page.locator("body").innerText())
    console.info("Inspection messages:", JSON.stringify(await fixture.request(`/api/session/${id}/message`)))
    const open = page.getByRole("button", { name: "Open tool view", exact: true })
    await expect(open).toBeEnabled()
    const frame = page.locator('iframe[title="inspect"]')
    await expect(frame).toHaveCount(0)
    await open.click()
    await expect(frame).toHaveAttribute("sandbox", "allow-scripts")
    await expect(frame.contentFrame().getByRole("status")).toHaveText("7 matching records")
    await page.screenshot({ path: info.outputPath("desktop-inspector.png") })
    await page.getByRole("button", { name: "Close view", exact: true }).click()
    await expect(frame).toHaveCount(0)
    await fixture.quit()
  } finally {
    provider.close()
    await fixture.close()
  }
})
