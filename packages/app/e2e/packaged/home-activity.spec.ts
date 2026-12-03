import { expect, test } from "@playwright/test"
import { DatabaseSync } from "node:sqlite"
import { execFileSync } from "node:child_process"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { packagedFlow } from "../utils/packaged-flow"

test("adding a project shows its worktree attention and opens nested sessions without reloading", async ({}, info) => {
  const fixture = await packagedFlow()
  try {
    const { app, page } = await fixture.launch()
    await page.getByRole("button", { name: "Home", exact: true }).click()
    const activity = page.getByRole("region", { name: "Session activity", exact: true })
    await expect(activity.getByRole("button", { name: /^Needs me\s*0$/ })).toBeVisible()

    const git = (...args: string[]) =>
      execFileSync("git", [
        "-C", fixture.directory, "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid", ...args,
      ])
    git("init", "-b", "main")
    git("commit", "--no-gpg-sign", "--allow-empty", "-m", "Fixture root")
    const tree = path.join(path.dirname(fixture.directory), "inspector")
    const sibling = tree + "-old"
    git("worktree", "add", "-b", "inspector", tree)
    git("worktree", "add", "-b", "inspector-old", sibling)
    for (const [id, title, directory, pending] of [
      ["main", "Main workspace", fixture.directory, false],
      ["root", "Root review", tree, true],
      ["nested", "Nested review", path.join(tree, "packages", "app"), true],
      ["sibling", "Sibling review", path.join(sibling, "packages", "app"), true],
      ["quiet", "Quiet session", tree, false],
    ] as const) {
      await mkdir(directory, { recursive: true })
      const sessionID = "ses_home_" + id
      await fixture.requestJson("/api/session", {
        id: sessionID,
        title,
        location: { directory },
        model: { providerID: "fixture", id: "local" },
      })
      if (pending) {
        await fixture.requestJson(`/api/session/${sessionID}/form`, {
          title: "Review " + id,
          fields: [{ key: "answer", type: "string" }],
        })
      }
    }
    await expect(activity.getByRole("button", { name: /^Needs me\s*3$/ })).toBeVisible()
    // Only the native folder chooser is substituted. Project registration, Git inventory and forms use the server.
    await app.evaluate(({ dialog }, directory) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [directory] })
    }, fixture.directory)
    await page.getByRole("main").getByRole("button", { name: /^Projects:/ }).click()
    await page.getByRole("dialog", { name: "Projects", exact: true })
      .locator('[data-action="home-add-project-row"]').click()
    await activity.getByText("Worktrees", { exact: true }).click()
    await info.attach("worktree-inventory", {
      contentType: "application/json",
      body: JSON.stringify({
        activity: await activity.ariaSnapshot(),
        projects: await fixture.requestJson("/api/project"),
        attention: await fixture.requestJson("/api/attention"),
        checkout: fixture.directory,
      }),
    })
    await expect(activity.getByRole("button", { name: "Needs me 1 · inspector-old", exact: true })).toBeVisible()
    await activity.getByRole("button", { name: "Needs me 2 · inspector", exact: true }).click()
    const matches = page.getByRole("region", { name: "Needs me", exact: true })
    const rows = matches.locator("[data-session-id]")
    await expect
      .poll(() => rows.evaluateAll((items) => items.map((item) => item.getAttribute("data-session-id")).sort()))
      .toEqual(["ses_home_nested", "ses_home_root"])
    await info.attach("worktree-needs-me", { body: await matches.screenshot(), contentType: "image/png" })
    await matches.locator('[data-session-id="ses_home_nested"]').getByText("Nested review", { exact: true }).click()
    await expect(page.locator("[data-session-title]").getByRole("heading")).toHaveText("Nested review")
  } finally {
    await fixture.close()
  }
})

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
