import { expect, test } from "@playwright/test"
import { DatabaseSync } from "node:sqlite"
import { packagedFlow } from "../utils/packaged-flow"

test("filters Home conversations through the packaged desktop and server", async ({}, info) => {
  const fixture = await packagedFlow()
  try {
    const { page } = await fixture.launch()
    const now = Date.now()
    const sessions = [
      { id: "ses_recent_response", title: "Switched to a different model", time: now - 86_400_000 },
      { id: "ses_old_response", title: "Response outside the period", time: now - 45 * 86_400_000 },
    ]
    for (const session of sessions) {
      await fixture.requestJson("/api/session", {
        id: session.id,
        title: session.title,
        location: { directory: fixture.directory },
        model: { providerID: "fixture", id: "current" },
      })
    }
    const db = new DatabaseSync(fixture.sessionDatabase)
    try {
      db.exec("PRAGMA busy_timeout=5000")
      const insert = db.prepare(
        "INSERT INTO session_message(id,session_id,type,seq,time_created,time_updated,data) SELECT ?,?,'assistant',coalesce(max(seq),0)+1,?,?,? FROM session_message WHERE session_id=?",
      )
      for (const session of sessions) {
        const message = {
          agent: "build",
          model: { providerID: "fixture", id: "historical" },
          finish: "stop",
          content: [],
          time: { created: session.time, completed: session.time },
        }
        insert.run("msg_" + session.id, session.id, session.time, session.time, JSON.stringify(message), session.id)
      }
    } finally {
      db.close()
    }
    await page.getByRole("button", { name: "Home", exact: true }).click()
    const panel = page.getByRole("region", { name: "Session activity" })
    for (const label of ["Running now", "Needs me"]) {
      await panel.getByRole("button", { name: new RegExp("^" + label + "\\s*0$") }).click()
      await expect(page.getByRole("region", { name: label, exact: true })).toContainText(
        "No conversations match this filter.",
      )
    }
    await panel.getByRole("button", { name: "Last seven days, Period" }).click()
    await page
      .getByRole("dialog", { name: "Choose activity period" })
      .getByRole("button", { name: /30D.*Last thirty days/i })
      .click()
    await panel.getByRole("button", { name: "Show breakdown" }).click()
    await panel.getByRole("button", { name: "fixture/historical" }).click()
    const matches = page.getByRole("region", { name: "Responses from fixture/historical" })
    await expect(matches.locator('[data-component="home-session-row"]')).toHaveCount(1)
    const row = matches.locator('[data-component="home-session-row"]').filter({ hasText: sessions[0]!.title })
    await expect(row).toBeVisible()
    await info.attach("home-model-sessions", { body: await matches.screenshot(), contentType: "image/png" })
    await row.click()
    await expect(page.locator("[data-session-title]").getByRole("heading")).toHaveText(sessions[0]!.title)
  } finally {
    await fixture.close()
  }
})
