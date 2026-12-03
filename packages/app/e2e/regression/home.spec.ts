import { expect, test, type Page } from "@playwright/test"
import { expectPath, holdRoute, NO_PROVIDER, project, REMOTE_SERVER, seed, SERVER, sessionHref } from "../utils/app"
import { mockForeignSessions } from "../utils/session-import"
import { mockDashboardDrilldown, mockNativeUsage } from "../utils/agent-operation-fixture"
import { mockOpenCodeServer } from "../utils/mock-server"
import { fixture, mockStressTimeline } from "../utils/session-fixture"
import { mockRemoteServer } from "../utils/workspace"
import { APP_READY_TIMEOUT, expectAppVisible } from "../utils/waits"
import { mockRemoteWorkers } from "../utils/worker-fixture"

test.use({ serviceWorkers: "block" })

const row = (page: Page, title: string) =>
  page.locator('[data-component="home-session-row"]').filter({ hasText: title })

async function openHome(page: Page, input: Parameters<typeof mockStressTimeline>[1] = {}) {
  await mockStressTimeline(page, input)
  await seed(page, {
    projects: { local: [{ worktree: fixture.directory, expanded: true }] },
    lastProject: { local: fixture.directory },
  })
  await page.goto("/")
}

test("Home filters historical session activity without changing live runtime", async ({ page }, info) => {
  await page.clock.setFixedTime(new Date("2026-11-18T18:00:00Z"))
  await mockStressTimeline(page)
  const usage = await mockNativeUsage(page, {
    historyFor: (url) => Number(url.searchParams.get("to")) - Number(url.searchParams.get("from")) > 14 * 86_400_000,
  })
  await seed(page, { projects: { local: [{ worktree: fixture.directory, expanded: true }] } })
  await page.goto("/")
  const report = page.getByRole("region", { name: "Session activity", exact: true })
  const runtime = page.getByRole("region", { name: "Runtime", exact: true })
  const steps = report
    .locator("dl > div")
    .filter({ has: page.getByText("Steps", { exact: true }) })
    .locator("dd")
  await expect(steps).toHaveText("2")
  await expect(runtime.getByText("Live", { exact: true })).toBeVisible()
  await report.getByRole("button", { name: "Show breakdown" }).click()
  const models = report.getByRole("table", { name: "Top models by steps" })
  await expect(models.getByRole("rowheader", { name: "opencode/native-test" })).toBeVisible()
  await report.getByRole("button", { name: "Last seven days, Period" }).click()
  const picker = page.getByRole("dialog", { name: "Choose activity period" })
  await picker.getByRole("button", { name: /30D.*Last thirty days/i }).click()
  await expect(models.getByRole("rowheader", { name: "anthropic/claude-sonnet" })).toBeVisible()
  await expect(steps).toHaveText("846")
  await expect(report.getByRole("heading", { name: "Steps by day" })).toBeVisible()
  await expect(runtime.getByText("Live", { exact: true })).toBeVisible()
  await page.screenshot({ path: info.outputPath("home-activity-period.png"), animations: "disabled" })
  await report.screenshot({ path: info.outputPath("home-activity-breakdown.png"), animations: "disabled" })
  await report.getByRole("button", { name: "Clear Period" }).click()
  await expect(report.getByRole("button", { name: "All time, Period" })).toBeVisible()
  await expect.poll(() => usage.requests.at(-1)?.searchParams.has("from")).toBe(false)
  await report.getByRole("button", { name: "All time, Period" }).click()
  await picker.getByRole("button", { name: "More periods" }).click()
  await picker.getByRole("button", { name: /Yesterday/i }).click()
  await expect(steps).toHaveText("2")
  await expect(models.getByRole("rowheader", { name: "opencode/native-test" })).toBeVisible()
  const projects = page.getByRole("main").getByRole("button", { name: /^Projects:/ })
  await projects.click()
  await page
    .getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: fixture.project.name, exact: true })
    .click()
  await expect.poll(() => usage.requests.at(-1)?.searchParams.get("project")).toBe(fixture.project.id)
  await expect(report.getByRole("button", { name: "Yesterday, Period" })).toBeVisible()
  await report.getByRole("button", { name: "Yesterday, Period" }).click()
  await picker.screenshot({ path: info.outputPath("home-activity-calendar.png"), animations: "disabled" })
  await picker.locator('[data-calendar-date="2026-11-02"]').click()
  await picker.locator('[data-calendar-date="2026-11-05"]').click()
  await expect(report.getByRole("button", { name: "2026-11-02 – 2026-11-05, Period" })).toBeVisible()
  const bounds = await page.evaluate(() => [new Date(2026, 10, 2).getTime(), new Date(2026, 10, 6).getTime()])
  await expect
    .poll(() => ["from", "to"].map((key) => Number(usage.requests.at(-1)?.searchParams.get(key))))
    .toEqual(bounds)
})

test("Home opens the matching child from live project and historical model filters", async ({ page }) => {
  const mock = await mockDashboardDrilldown(page)
  await seed(page, { projects: { local: [{ worktree: fixture.directory, expanded: true }] } })
  await page.goto("/")
  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  await page
    .getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: fixture.project.name, exact: true })
    .click()
  const dashboard = page.getByRole("region", { name: "Session activity" })
  await dashboard.getByRole("button", { name: /^Running now\s*1$/ }).click()
  const running = page.getByRole("region", { name: "Running now", exact: true })
  await expect(running).toContainText(fixture.expected.childTitle)
  await expect(running).not.toContainText("Other project")
  await dashboard.getByRole("button", { name: /^Needs me\s*1$/ }).click()
  const needsMe = page.getByRole("region", { name: "Needs me", exact: true })
  await expect(needsMe).toContainText(fixture.expected.childTitle)
  await mock.settle()
  await expect(needsMe).toContainText("No conversations match this filter.")
  await needsMe.getByRole("button", { name: "Clear filter" }).click()
  await expect(row(page, fixture.expected.sourceTitle)).toBeVisible()
  await dashboard.getByRole("button", { name: "Show breakdown" }).click()
  await dashboard.getByRole("button", { name: "opencode/native-test", exact: true }).click()
  const matches = page.getByRole("region", { name: "Responses from opencode/native-test" })
  await expect(matches).toContainText(fixture.expected.childTitle)
  const query = mock.modelRequests.at(-1)!.searchParams
  const summary = mock.usage.requests.at(-1)!.searchParams
  for (const key of ["from", "to", "project"]) expect(query.get(key)).toBe(summary.get(key))
  expect([query.get("providerID"), query.get("modelID")]).toEqual(["opencode", "native-test"])
  await row(page, fixture.expected.childTitle).click()
  await expectPath(page, sessionHref(fixture.childID))
})

test("Needs me on a worktree opens only its nested conversations", async ({ page }) => {
  const mock = await mockDashboardDrilldown(page, true)
  await seed(page, { projects: { local: [{ worktree: fixture.directory, expanded: true }] } })
  await page.goto("/")
  await page.getByRole("main").getByRole("button", { name: /^Projects:/ }).click()
  await page.getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: fixture.project.name, exact: true }).click()
  const dashboard = page.getByRole("region", { name: "Session activity" })
  await dashboard.getByRole("button", { name: "All worktrees, Worktree", exact: true }).click()
  const picker = page.getByRole("dialog", { name: "Worktree", exact: true })
  await picker.getByRole("combobox").fill("inspector-old")
  await picker.getByRole("option", { name: /inspector-old/ }).click()
  await expect.poll(() => mock.usage.requests.at(-1)?.searchParams.get("worktree")).toBe(mock.tree + "-old")
  await dashboard.getByText("Worktrees", { exact: true }).click()
  await dashboard.getByRole("button", { name: "Needs me 1 · inspector", exact: true }).click()
  const matches = page.getByRole("region", { name: "Needs me", exact: true })
  await expect(matches.locator('[data-component="home-session-row"]')).toHaveCount(1)
  await expect.poll(() => mock.usage.requests.at(-1)?.searchParams.get("worktree")).toBe(mock.tree)
  await matches.getByText(fixture.expected.childTitle, { exact: true }).click()
  await expectPath(page, sessionHref(fixture.childID))
})

test("opens memory monitoring directly from Home", async ({ page }) => {
  const minute = Math.floor(Date.now() / 60_000) * 60_000
  await mockStressTimeline(page, {
    resources: () => ({
      sampledAt: Date.now(),
      platform: "linux x64",
      cpu: { count: 8, utilization: 0.25 },
      memory: { totalBytes: 16 * 1024 ** 3, freeBytes: 10 * 1024 ** 3 },
      process: { pid: 42, residentBytes: 2.25 * 1024 ** 3 },
    }),
  })
  await page.route("**/api/memory", (route) =>
    route.fulfill({
      json: {
        sampledAt: Date.now(),
        complete: true,
        entries: [
          {
            kind: "agent",
            id: "agent-1",
            title: "Investigate memory",
            pid: 43,
            residentBytes: 768 * 1024 ** 2,
            reason: null,
          },
        ],
      },
    }),
  )
  await seed(page, {
    projects: { local: [{ worktree: fixture.directory, expanded: true }] },
    lastProject: { local: fixture.directory },
    storage: {
      "redcode.resource-history.v1": {
        retention: 3_600_000,
        hosts: {
          [`${SERVER}:`]: [2.397765123, 2.3].map((process, index) => ({
            x: minute - (2 - index) * 60_000,
            cpu: null,
            memory: null,
            free: null,
            process,
          })),
        },
      },
    },
  })
  await mockRemoteWorkers(page)
  await page.goto("/")
  await expect(page.getByRole("region", { name: "Session activity" })).toContainText(
    "No native usage was recorded in this period.",
  )
  const runtime = page.getByRole("region", { name: "Runtime", exact: true })
  const server = runtime.getByRole("region", { name: "Server process", exact: true })
  await expect(server.getByText("2.25 GiB", { exact: true })).toBeVisible()
  await expect(server.getByText("-0.148 GiB", { exact: true })).toBeVisible()
  await runtime.getByRole("button", { name: "Open memory", exact: true }).click()
  await expect(page.getByRole("heading", { name: "Memory", exact: true })).toBeVisible()
})

test("the session context menu renames, exports, and deletes a Home session", async ({ page }) => {
  await openHome(page)
  const target = row(page, fixture.expected.targetTitle)
  await expect(target).toBeVisible()

  await target.focus()
  await target.press("Shift+F10")
  await expect(page.getByRole("menuitem", { name: "Rename" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.getByRole("menuitem", { name: "Rename" })).toBeHidden()
  await expect(target).toBeFocused()

  const box = await target.boundingBox()
  await target.click({ button: "right", position: { x: 48, y: 12 } })
  await expect(page).toHaveURL("/")
  await expect(page.getByRole("menuitem")).toHaveText(["Pin", "Rename", "Archive", "Export…", "Delete…"])
  const menu = await page.locator("[data-context-menu-surface]").boundingBox()
  expect(Math.abs((menu?.x ?? 0) - (box?.x ?? 0) - 48)).toBeLessThan(4)

  await page.getByRole("menuitem", { name: "Rename" }).click()
  const title = page.locator('[data-component="home-session-rename"]')
  await expect(title).toBeFocused()
  await expect(title).toHaveValue(fixture.expected.targetTitle)
  await title.fill("Discard this draft")
  await title.press("Escape")
  await expect(target).toBeFocused()
  await expect(target).toContainText(fixture.expected.targetTitle)
  await target.press("Shift+F10")
  await page.getByRole("menuitem", { name: "Rename", exact: true }).click()
  await expect(title).toBeFocused()
  await expect(title).toHaveValue(fixture.expected.targetTitle)
  await title.fill("Renamed from Home")

  const renamed = page.waitForRequest(
    (request) =>
      request.method() === "PATCH" && new URL(request.url()).pathname.endsWith(`/session/${fixture.targetID}`),
  )

  await title.press("Enter")
  expect((await renamed).postDataJSON()).toEqual({ title: "Renamed from Home" })
  const renamedRow = row(page, "Renamed from Home")
  await renamedRow.click()
  await expect(page).toHaveURL(new RegExp(`/session/${fixture.targetID}$`))
  await expect(page.locator('[data-slot="titlebar-tabs"] a').filter({ hasText: "Renamed from Home" })).toBeVisible()
  await page.getByRole("button", { name: "Home", exact: true }).click()
  await expect(page).toHaveURL("/")

  await renamedRow.click({ button: "right" })
  const download = page.waitForEvent("download")
  await page.getByRole("menuitem", { name: "Export…" }).click()
  expect((await download).suggestedFilename()).toBe("renamed-from-home.json")

  await renamedRow.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Delete…" }).click()
  const dialog = page.getByRole("dialog")
  await expect(dialog).toContainText('Delete session "Renamed from Home"?')

  const removed = page.waitForRequest(
    (request) => request.method() === "DELETE" && new URL(request.url()).pathname.endsWith(`/${fixture.targetID}`),
  )

  await dialog.getByRole("button", { name: "Delete session" }).click()
  await removed
  await expect(renamedRow).toBeHidden()
})

test("Home archives a session, keeps its transcript available, and restores it to active sessions", async ({
  page,
}) => {
  await openHome(page)
  const target = row(page, fixture.expected.targetTitle)
  await expect(target).toBeVisible()
  await target.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Archive", exact: true }).click()
  await expect(target).toBeHidden()
  await expect(
    page.locator('[data-slot="titlebar-tabs"] a').filter({ hasText: fixture.expected.targetTitle }),
  ).toHaveCount(0)
  await page.getByRole("button", { name: "Archived sessions", exact: true }).click()
  await expect(target).toBeVisible()
  await expect(row(page, fixture.expected.sourceTitle)).toBeHidden()
  await target.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Restore session", exact: true }).click()
  await expect(target).toBeHidden()
  await page.getByRole("button", { name: "Active sessions", exact: true }).click()
  await expect(target).toBeVisible()
  await target.click()
  await expect(page).toHaveURL(new RegExp(`/session/${fixture.targetID}$`))
  await expect(
    page.locator(`[data-timeline-row="UserMessage"][data-message-id="${fixture.expected.targetMessageIDs.at(-1)}"]`),
  ).toBeVisible()
})

test("the Home shortcut focuses session search, and the Home button leaves focus alone", async ({ page }) => {
  await mockStressTimeline(page)
  await seed(page, {
    projects: { local: [{ worktree: fixture.directory, expanded: true }] },
    lastProject: { local: fixture.directory },
    tabs: [fixture.sourceID],
  })
  await page.goto(sessionHref(fixture.sourceID))
  const editor = page.locator('[data-component="composer-editor"]')
  await expect(editor).toBeEditable({ timeout: APP_READY_TIMEOUT })
  await editor.click()

  await page.keyboard.press("ControlOrMeta+Shift+h")
  const search = page.getByRole("textbox", { name: /Search sessions/ })
  await expect(search).toBeFocused()
  await page.keyboard.type("jump")
  await expect(page.getByRole("option")).toHaveCount(1)
  await expect(page.getByRole("option")).toContainText(fixture.expected.targetTitle)

  await page.keyboard.press("ControlOrMeta+Shift+h")
  await expectPath(page, sessionHref(fixture.sourceID))

  await page.getByRole("button", { name: "Home", exact: true }).click()
  await expect(search).toHaveValue("")
  await expect(search).not.toBeFocused()
})

test("Home shows loaded sessions before the location request resolves", async ({ page }) => {
  const location = await holdRoute(page, (url) => url.pathname === "/api/location")
  await openHome(page)
  await expectAppVisible(row(page, fixture.expected.sourceTitle))
  location.release()
})

for (const pointer of ["mouse", "touch"] as const) {
  test(`Home project order survives ${pointer} dragging and reopening the picker`, async ({ page }) => {
    const projects = ["SortOne", "SortTwo", "SortThree"].map((name, index) =>
      project({ id: `proj_sort_${index}`, name, directory: `/workspace/${name}` }),
    )
    await mockStressTimeline(page, { projects })
    await seed(page, {
      projects: { local: projects.map((item) => ({ worktree: item.worktree, expanded: true })) },
      lastProject: { local: projects[0].worktree },
    })
    await page.goto("/")
    const trigger = page.getByRole("main").getByRole("button", { name: /^Projects:/ })
    await trigger.click()
    const rows = page.locator('[data-component="home-project-row"]')
    const labels = rows.locator('[data-slot="home-row-label"]')
    await expect(labels).toHaveText(["SortOne", "SortTwo", "SortThree"])
    const source = rows.filter({ hasText: "SortOne" })
    const target = rows.filter({ hasText: "SortThree" })
    const from = await source.boundingBox()
    const to = await target.boundingBox()
    if (!from || !to) throw new Error("Project rows are not laid out")
    const start = { x: from.x + 40, y: from.y + from.height / 2 }
    const end = { x: to.x + 40, y: to.y + to.height / 2 }
    if (pointer === "mouse") {
      await page.mouse.move(start.x, start.y)
      await page.mouse.down()
      await page.mouse.move(end.x, end.y, { steps: 10 })
      await page.mouse.up()
    }
    if (pointer === "touch") {
      const client = await page.context().newCDPSession(page)
      await client.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...start, id: 1 }] })
      await expect.poll(() => page.locator('[data-home-row][data-dragging="true"]').count()).toBeGreaterThan(0)
      await client.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ ...end, id: 1 }] })
      await client.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
      await client.detach()
    }
    await expect(labels).toHaveText(["SortTwo", "SortThree", "SortOne"])
    await page.keyboard.press("Escape")
    await expect(trigger).toBeFocused()
    await trigger.click()
    await expect(labels).toHaveText(["SortTwo", "SortThree", "SortOne"])
  })
}

test("Home keeps project identity scoped to its server when directories match", async ({ page }) => {
  await mockRemoteServer(page, {
    name: "Remote",
    directory: fixture.directory,
    project: project({ id: "proj_remote_scope", directory: fixture.directory, name: "Remote workspace" }),
  })
  await mockStressTimeline(page)
  await seed(page, {
    projects: {
      local: [{ worktree: fixture.directory, expanded: true }],
      [REMOTE_SERVER]: [{ worktree: fixture.directory, expanded: true }],
    },
  })
  await page.goto("/")
  const picker = page.getByRole("main").getByRole("button", { name: /^Projects:/ })
  await picker.click()
  await page
    .getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: "Remote workspace", exact: true })
    .click()
  await expect(picker).toHaveAccessibleName("Projects: Remote workspace (Remote)")
  await expect(picker).toContainText("Remote workspace")
  await picker.click()
  await page
    .getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: fixture.project.name, exact: true })
    .click()
  await expect(picker).toContainText(fixture.project.name)
  await expect(picker).not.toContainText("Remote workspace")
})

test("Home and the directory picker load without newer browser APIs", async ({ page }) => {
  await page.addInitScript(() => {
    // Safari 16.6 has none of these APIs. Remove them before the web entry runs.
    // SAFETY: `Partial` only makes the static method optional so `delete` type-checks; the target is the real global.
    delete (Map as Partial<typeof Map>).groupBy
    // SAFETY: as above, for the real global `Promise`.
    delete (Promise as Partial<typeof Promise>).withResolvers
    // SAFETY: as above, for the real global `Promise`.
    delete (Promise as Partial<typeof Promise>).try
  })
  await openHome(page, { fileList: () => [] })
  const target = row(page, fixture.expected.targetTitle)
  await expect(target).toBeVisible()

  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  await page
    .getByRole("dialog", { name: "Projects", exact: true })
    .getByRole("button", { name: "Add project", exact: true })
    .click()
  const dialog = page
    .getByRole("dialog")
    .filter({ has: page.getByRole("button", { name: "Select folder", exact: true }) })
  await expect(dialog.getByRole("button", { name: "Select folder", exact: true })).toBeEnabled()
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByRole("main").getByRole("button", { name: /^Projects:/ })).toBeFocused()
  await expect(target).toBeVisible()
})

test("adding a project to a signed-out server re-pairs it, then continues at the paired address", async ({ page }) => {
  // The saved address rejects the new token, so saving moves the server to the link's address.
  const paired = "http://127.0.0.1:4098"
  await mockRemoteServer(page, { name: "Remote", password: "old-password" })
  await mockOpenCodeServer(page, {
    server: paired,
    directory: "/remote/paired",
    project: project({ id: "proj_paired", directory: "/remote/paired" }),
    provider: NO_PROVIDER,
    sessions: [],
    pageMessages: () => ({ items: [] }),
    fileList: () => [],
    password: "session-token",
    pairing: { code: "one-time-code", token: "session-token" },
  })
  await openHome(page, { fileList: () => [] })
  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  const remote = page.locator("[data-home-row]").filter({ hasText: "Remote" })
  await expect(page.getByRole("button", { name: "Authenticate", exact: true })).toBeVisible()

  await remote.getByRole("button", { name: "Add project", exact: true }).click()
  const editor = page.getByRole("dialog", { name: "Edit server" })
  await editor.getByLabel("Pairing link", { exact: true }).fill(`${paired}/auth/connect/one-time-code`)
  await editor.getByRole("button", { name: "Save", exact: true }).click()

  // The folder picker reads the paired address; the removed one would reject the request.
  const picker = page.getByRole("dialog").filter({ has: page.getByRole("button", { name: "Select folder" }) })
  await expect(picker.getByRole("button", { name: "Select folder", exact: true })).toBeEnabled()
  await expect(picker.getByText("Unable to read this folder")).toHaveCount(0)
})

test("a server whose saved password changes works with the new password", async ({ page }) => {
  const accepted = { password: "old-password" }
  await mockOpenCodeServer(page, {
    server: REMOTE_SERVER,
    directory: "/remote/project",
    project: project({ id: "proj_remote", directory: "/remote/project" }),
    provider: NO_PROVIDER,
    sessions: [],
    pageMessages: () => ({ items: [] }),
    fileList: () => [],
    password: () => accepted.password,
  })
  // Saved with the password the server accepts until the test changes it.
  await seed(page, {
    storage: {
      "opencode.global.dat:server": {
        list: [{ type: "http", displayName: "Remote", http: { url: REMOTE_SERVER, password: "old-password" } }],
      },
    },
  })
  await openHome(page, { fileList: () => [] })
  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  const remote = page.locator("[data-home-row]").filter({ hasText: "Remote" })
  const picker = page.getByRole("dialog").filter({ has: page.getByRole("button", { name: "Select folder" }) })

  // Use the server once, so its controller exists with the old password.
  await remote.getByRole("button", { name: "Add project", exact: true }).click()
  await expect(picker.getByRole("button", { name: "Select folder", exact: true })).toBeEnabled()
  await picker.getByRole("button", { name: "Cancel", exact: true }).click()
  await expect(picker).toHaveCount(0)

  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  await remote.getByRole("button", { name: "More options", exact: true }).click()
  await page.getByRole("menuitem", { name: "Edit", exact: true }).click()
  const editor = page.getByRole("dialog", { name: "Edit server" })
  // The server now rejects the old password, as after `opencode service set password`.
  accepted.password = "new-password"
  await editor.getByPlaceholder("password").fill("new-password")
  await editor.getByRole("button", { name: "Save", exact: true }).click()
  await expect(editor).toHaveCount(0)

  // The picker reads the folder through the server's controller, which must use the saved password now.
  await page
    .getByRole("main")
    .getByRole("button", { name: /^Projects:/ })
    .click()
  await remote.getByRole("button", { name: "Add project", exact: true }).click()
  await expect(picker.getByRole("button", { name: "Select folder", exact: true })).toBeEnabled()
  await expect(picker.getByText("Unable to read this folder")).toHaveCount(0)
})

const recovery = "C:/OpenCode/Worktrees/project-menu-recovery"

const worktree =
  "C:/OpenCode/Worktrees/project-42/long-folder-name-for-checking-wrapped-worktree-paths/another-long-folder-name"

for (const state of [
  { name: "local", directory: fixture.directory, icon: "monitor" },
  { name: "worktree", directory: worktree, icon: "outline-worktree" },
  { name: "closed worktree", directory: recovery, icon: "outline-worktree", recovery: "closed" },
  { name: "unopened worktree", directory: recovery, icon: "outline-worktree", recovery: "unopened" },
]) {
  test(`the session project menu opens settings and Home for a ${state.name} project`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    const workspace = state.directory !== fixture.directory
    const messages = Promise.withResolvers<void>()
    await mockStressTimeline(page, {
      directory: state.directory,
      // An image icon keeps the avatar initial out of the menu item text.
      project: {
        ...fixture.project,
        sandboxes: workspace ? [state.directory] : [],
        icon: {
          url: `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>')}`,
        },
      },
      sessions: fixture.sessions.map((item) => ({ ...item, directory: state.directory })),
      beforeMessagesResponse: (input) =>
        state.recovery && input.sessionID === fixture.targetID ? messages.promise : Promise.resolve(),
    })

    // An unopened project has no stored project list or tabs.
    if (state.recovery !== "unopened")
      await seed(page, {
        projects: { local: [{ worktree: fixture.directory, expanded: true }] },
        lastProject: { local: fixture.directory },
        tabs: [fixture.sourceID, fixture.targetID],
      })
    const name = fixture.project.name

    if (state.recovery === "closed") {
      await page.goto("/")
      await page
        .getByRole("main")
        .getByRole("button", { name: /^Projects:/ })
        .click()
      const project = page.locator('[data-component="home-project-row"]').filter({ hasText: name })
      await project.locator("..").getByRole("button", { name: "More options", exact: true }).click()
      await page.getByRole("menuitem", { name: "Close", exact: true }).click()
      await expect(project).toHaveCount(0)
      await page.keyboard.press("Escape")
      await page.locator(`[data-titlebar-tab-link][href="${sessionHref(fixture.targetID)}"]`).click()
      await expect(page.locator('[data-component="session-tab-popover"]')).toBeVisible()
      await expect(page.locator('[data-component="session-tab-popover"]')).toHaveCSS("pointer-events", "none")
    }

    if (state.recovery !== "closed") await page.goto(sessionHref(fixture.targetID))

    const header = page.locator("[data-session-title]")
    const trigger = header.getByRole("button", { name, exact: true })
    const menu = page.getByRole("menu", { name, exact: true })
    const projectItem = menu.getByRole("menuitem", { name, exact: true })
    const pathItem = menu.getByRole("menuitem", { name: state.directory, exact: true })
    const settings = page.getByTestId("settings-screen")
    await expect(header.getByRole("heading")).toHaveText(fixture.expected.targetTitle, { timeout: APP_READY_TIMEOUT })

    for (const loaded of state.recovery ? [false, true] : [true]) {
      if (state.recovery && loaded) {
        messages.resolve()
        await expect(header.getByRole("button", { name: "More options", exact: true })).toBeVisible()
      }

      await expect(trigger.locator("use")).toHaveAttribute("href", `#opencode-v2-icon-${state.icon}`)
      await trigger.click()
      await expect(menu.getByRole("menuitem")).toHaveText([name, state.directory, "Edit project"])
      await expect(pathItem).toBeDisabled()
      await page.keyboard.press("Escape")
      await expect(menu).toBeHidden()
      await expect(trigger).toBeFocused()
      await trigger.press("ArrowDown")
      await expect(projectItem).toBeFocused()
      await page.keyboard.press("ArrowDown")
      await expect(pathItem).toBeFocused()

      for (const key of ["Enter", "Space"]) {
        await page.keyboard.press(key)
        await expect(menu).toBeVisible()
        await expect(pathItem).toBeFocused()
      }

      await page.keyboard.press("ArrowDown")
      await page.keyboard.press("Enter")
      await expect(settings.getByRole("textbox", { name: "Project name", exact: true })).toHaveValue(name)
      await settings.getByRole("button", { name: "Back to projects", exact: true }).click()
      await settings.getByRole("button", { name: "Back to app", exact: true }).click()
      await expect(settings).toBeHidden()
    }

    await trigger.click()
    await projectItem.click()
    await expect(page).toHaveURL(new URL("/", page.url()).href)
    const picker = page.getByRole("main").getByRole("button", { name: /^Projects:/ })
    await expect(picker).toContainText(name)
    await expect(picker).toHaveAccessibleName(`Projects: ${name}`)
    await picker.click()
    const project = page.locator('[data-component="home-project-row"]').filter({ hasText: name })
    await expect(project).toHaveAttribute("data-selected", "")
    await page.keyboard.press("Escape")
    await expect(
      page.locator(`[data-component="home-session-row-container"][data-session-id="${fixture.targetID}"]`),
    ).toBeVisible()
  })
}

test("the project menu path arrow has a glyph when the page has an older icon sprite", async ({ page }) => {
  await mockStressTimeline(page)
  await seed(page, { projects: { local: [{ worktree: fixture.directory, expanded: true }] }, tabs: [fixture.targetID] })
  // A page cached before the arrow icon shipped carries a sprite without it.
  await page.route(
    (url) => url.pathname === sessionHref(fixture.targetID),
    async (route) => {
      const response = await route.fetch()
      await route.fulfill({
        response,
        body: (await response.text()).replace(
          '<div id="root"',
          '<svg id="opencode-v2-icon-sprite" width="0" height="0" aria-hidden="true"><symbol id="opencode-v2-icon-monitor" viewBox="0 0 16 16"><path d="M1 1h14v14H1z"/></symbol></svg><div id="root"',
        ),
      })
    },
  )
  await page.goto(sessionHref(fixture.targetID))
  const header = page.locator("[data-session-title]")
  await expect(header.getByRole("heading")).toHaveText(fixture.expected.targetTitle)
  await header.getByRole("button", { name: fixture.project.name, exact: true }).click()

  const arrow = page
    .getByRole("menu")
    .getByRole("menuitem", { name: fixture.directory, exact: true })
    .locator('[data-slot="session-project-open-icon"]')

  await expect(arrow).toHaveCount(1)
  await expect
    .poll(() => arrow.locator("svg").evaluate((element: SVGSVGElement) => element.getBBox().width))
    .toBeGreaterThan(0)
  await expect(page.locator("#opencode-v2-icon-sprite")).toHaveCount(1)
})

test("the project menu imports from another coding agent, starting in the project's folder", async ({ page }) => {
  await openHome(page)
  const { listed } = await mockForeignSessions(page, {
    sources: [{ source: "pi", name: "Pi", available: true, sessions: 1 }],
    sessions: [],
  })
  // Home exposes project-scoped extension actions from its project rows.
  await page.getByRole("button", { name: "By project", exact: true }).click()
  await page.locator('[data-action="navigation-project-menu"]').first().click()
  await page.getByRole("menuitem", { name: "Import from another agent…", exact: true }).click()

  const dialog = page.getByRole("dialog")
  await dialog.getByRole("button", { name: /Pi/ }).click()
  await expect(dialog.getByText("No Pi sessions in this folder", { exact: true })).toBeVisible()
  expect(listed.at(-1)?.searchParams.get("source")).toBe("pi")
  expect(listed.at(-1)?.searchParams.get("directory")).toBe(fixture.directory)

  await dialog.getByRole("button", { name: "Show all folders", exact: true }).click()
  await expect(dialog.getByText("No Pi sessions found", { exact: true })).toBeVisible()
  expect(listed.at(-1)?.searchParams.has("directory")).toBe(false)
})

test("live server: Home archive and restore use the current backend", async ({ page, request }) => {
  test.skip(process.env.REDCODE_E2E_LIVE !== "1", "Requires the isolated backend fixture")
  const response = await request.get("/__fixture")
  expect(response.ok()).toBe(true)
  const fixture: { sessionID: string; title: string; directory: string } = await response.json()
  await seed(page, {
    projects: { local: [{ worktree: fixture.directory, expanded: true }] },
    lastProject: { local: fixture.directory },
  })
  await page.goto("/")
  const target = row(page, fixture.title)
  await expect(target).toBeVisible()
  await target.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Archive", exact: true }).click()
  await expect(target).toBeHidden()
  await page.reload()
  await expect(page.getByRole("button", { name: "Archived sessions", exact: true })).toBeVisible()
  await expect(target).toBeHidden()
  await page.getByRole("button", { name: "Archived sessions", exact: true }).click()
  await expect(target).toBeVisible()
  await target.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Restore session", exact: true }).click()
  await expect(target).toBeHidden()
  await page.getByRole("button", { name: "Active sessions", exact: true }).click()
  await expect(target).toBeVisible()
})
