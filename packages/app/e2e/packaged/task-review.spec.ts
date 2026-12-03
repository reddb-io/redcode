import { expect, test } from "@playwright/test"
import { packagedFlow } from "../utils/packaged-flow"
import { seedTaskReview } from "../utils/packaged-task-review"

test("inspects a cancelled attempt and the accepted parent test in packaged Electron", async ({}, info) => {
  const fixture = await packagedFlow()
  try {
    const { page } = await fixture.launch()
    const data = await seedTaskReview(fixture)
    const report = await fixture.requestJson<{ data: { acceptance: string; acceptedCommand?: string } }>(
      "/api/session/" + data.sessionID + "/todo/" + data.taskID + "/reconciliation",
    )
    expect(report.data).toMatchObject({ acceptance: "accepted", acceptedCommand: data.command })
    await page.getByRole("button", { name: "Agents", exact: true }).click()
    await page
      .getByRole("navigation", { name: "Agents", exact: true })
      .getByRole("button", { name: "Tasks", exact: true })
      .click()
    const board = page.getByRole("region", { name: "Agents", exact: true })
    await board.getByRole("button", { name: /, Session$/ }).click()
    const picker = page.getByRole("dialog", { name: "Session", exact: true })
    await picker.getByRole("combobox").fill("Packaged retry")
    await picker.getByRole("option", { name: "Packaged retry review", exact: true }).click()
    await board.getByRole("button", { name: data.title + " Completed", exact: true }).click()
    const review = board.getByRole("region", { name: "Delegation review", exact: true })
    const original = review.getByRole("article").filter({ hasText: "Codex" })
    await expect(original.getByText("Cancelled", { exact: true })).toBeVisible()
    await original.getByRole("button", { name: "Open response", exact: true }).click()
    await expect(original.locator("pre")).toHaveText(data.originalText)
    await expect(original).toContainText("Recorded child output")
    await expect(original).not.toContainText(data.lateText)
    const replacement = review.getByRole("article").filter({ hasText: "Claude" })
    await expect(replacement.getByText("Completed", { exact: true })).toBeVisible()
    const proof = review.getByRole("article").filter({ hasText: data.command })
    await expect(proof.getByText("Accepted", { exact: true })).toBeVisible()
    await expect(proof.getByText(data.explanation, { exact: true })).toBeVisible()
    await expect(board.getByText(data.explanation, { exact: true })).toHaveCount(1)
    await expect(proof.getByText(data.callID + " · " + data.messageID)).not.toBeVisible()
    await info.attach("task-review-overview", { body: await review.screenshot(), contentType: "image/png" })
    await info.attach("task-review-desktop", { body: await page.screenshot(), contentType: "image/png" })
    await proof.getByRole("button", { name: "Execution details", exact: true }).click()
    await expect(proof).toContainText(data.callID + " · " + data.messageID)
    await expect(proof).toContainText("Exit 0")
    await expect(proof).toContainText("replacement response contract")
    await expect(proof).not.toContainText(String.fromCharCode(27))
    await expect(proof).toContainText(data.explanation)
    await info.attach("cancelled-response-and-parent-test", {
      body: await review.screenshot(),
      contentType: "image/png",
    })
  } finally {
    await fixture.close()
  }
})
