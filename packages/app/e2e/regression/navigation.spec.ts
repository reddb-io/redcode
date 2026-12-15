import { expect, test } from "@playwright/test"
import { seed, sessionHref } from "../utils/app"
import { fixture, mockStressTimeline } from "../utils/session-fixture"
import { mockWorkspace } from "../utils/workspace"

test("titlebar shows the themed brand mark and keeps the development controls", async ({ page }) => {
  await mockWorkspace(page, { name: "Titlebar" })
  await page.goto("/")
  const header = page.locator('[data-slot="titlebar-v2"]')
  const debug = header.getByRole("button", { name: "Toggle debug tools" })
  await expect(debug).toBeVisible()
  await expect(debug.locator("[data-titlebar-brand]")).toBeVisible()
  await expect(debug).not.toContainText("Dev")
  const letter = debug.locator(".titlebar-brand-letter")
  await page.evaluate(() => document.documentElement.setAttribute("data-color-scheme", "light"))
  await expect(letter).toHaveCSS("fill", "rgb(255, 255, 255)")
  await page.evaluate(() => document.documentElement.setAttribute("data-color-scheme", "dark"))
  await expect(letter).toHaveCSS("fill", "rgb(7, 8, 10)")
  await debug.click()
  await expect(debug).toHaveAttribute("aria-pressed", "true")
  await debug.click()
  await expect(debug).toHaveAttribute("aria-pressed", "false")
})

// Owns the desktop navigation's rendered state and actions; the model suite owns tree ordering.
test("navigation shares location reads and keeps repository, branch and worktree per session", async ({ page }) => {
  const main = "C:/Work/redcode"
  const checkout = "C:/Work/redcode-worktrees/voice"
  const nested = `${checkout}/packages/app`
  const detached = "C:/Work/redcode-worktrees/review"
  const plain = "C:/Windows/System32"
  const reads: string[] = []
  page.on("request", (request) => {
    const url = new URL(request.url())
    if (url.pathname === "/api/vcs") reads.push(url.searchParams.get("location[directory]") ?? main)
  })
  const workspace = await mockWorkspace(page, {
    name: "Redcode",
    directory: main,
    project: { sandboxes: [checkout] },
    sessions: [
      { id: "ses_git_main", title: "Main checkout", directory: main },
      { id: "ses_git_voice", title: "Voice checkout", directory: nested },
      { id: "ses_git_shared", title: "Same checkout", directory: nested },
      { id: "ses_git_detached", title: "Review checkout", directory: detached },
      { id: "ses_no_git", title: "Local folder", directory: plain, projectID: "global" },
    ],
    seed: { tabs: [], theme: { id: "opencode", scheme: "dark" } },
    vcsInfo: (directory) =>
      directory === plain
        ? { branch: {} }
        : {
            provider: "git",
            repository: { name: "reddb-io/redcode", directory: main },
            branch: { current: directory === detached ? undefined : directory === main ? "main" : "voice-input" },
            worktree: {
              directory: directory === main ? main : directory === detached ? detached : checkout,
              main: directory === main,
            },
          },
  })
  await page.goto("/")
  const sidebar = page.getByRole("complementary", { name: "Projects and sessions", exact: true })
  const mainRow = sidebar.locator('[data-action="navigation-session"][data-session="ses_git_main"]')
  const voice = sidebar.locator('[data-action="navigation-session"][data-session="ses_git_voice"]')
  const local = sidebar.locator('[data-action="navigation-session"][data-session="ses_no_git"]')
  const review = sidebar.locator('[data-action="navigation-session"][data-session="ses_git_detached"]')
  await expect(mainRow.getByText("redcode", { exact: true })).toBeVisible()
  await expect(mainRow.getByText("main", { exact: true })).toBeVisible()
  await expect(mainRow).not.toContainText(main)
  await expect(mainRow).toHaveAttribute("title", new RegExp(`Worktree: ${main}`))
  await expect(voice.getByText("voice-input", { exact: true })).toBeVisible()
  await expect(voice.getByText("voice", { exact: true })).toBeVisible()
  await expect(voice).not.toContainText(nested)
  await expect(voice).toHaveAttribute(
    "title",
    `Repository: reddb-io/redcode\nBranch: voice-input\nWorktree: ${checkout}\nDirectory: ${nested}`,
  )
  await expect(local).toContainText(plain)
  await expect(local).not.toContainText("reddb-io/redcode")
  await expect(local).not.toContainText("main")
  await expect(review.getByText("Detached HEAD", { exact: true })).toBeVisible()
  await expect(review.getByText("review", { exact: true })).toBeVisible()
  expect(reads.filter((directory) => directory === nested)).toHaveLength(1)
  workspace.push([
    {
      id: "evt_navigation_branch",
      created: Date.now(),
      type: "vcs.branch.updated",
      location: { directory: nested },
      data: { branch: "voice-refined" },
    },
  ])
  await expect(voice.getByText("voice-refined", { exact: true })).toBeVisible()
  await expect(voice).toHaveAttribute("title", /Repository: reddb-io\/redcode/)
  await expect(voice.getByText("voice", { exact: true })).toBeVisible()
  await expect(mainRow.getByText("main", { exact: true })).toBeVisible()
  await sidebar.screenshot({ path: "../../tmp/navigation-git-context.png" })
})

test("shows the shared directory on the project and renames a session inline from the sidebar", async ({ page }) => {
  const targetID = "ses_sidebar_rename"
  const workspace = await mockWorkspace(page, {
    name: "Sidebar rename",
    sessions: [
      { id: targetID, title: "Original title" },
      { id: "ses_same_directory", title: "Same directory" },
    ],
    seed: { tabs: [] },
    vcsInfo: () => ({ branch: {} }),
  })
  await page.goto("/")
  const sidebar = page.getByRole("complementary", { name: "Projects and sessions", exact: true })
  await sidebar.getByRole("button", { name: "By project", exact: true }).click()
  const projects = sidebar.locator('[data-section="projects"]')
  const row = projects.locator(`[data-action="navigation-session"][data-session="${targetID}"]`)
  await expect(projects.getByRole("button", { name: "Sidebar rename", exact: true })).toHaveAttribute(
    "title",
    `Directory: ${workspace.directory}`,
  )
  await expect(row.getByText("Original title", { exact: true })).toBeVisible()
  await expect(projects.getByText("Same directory", { exact: true })).toBeVisible()
  await expect(projects).not.toContainText(workspace.directory)

  const homeURL = page.url()
  await row.hover()
  await row
    .locator("..")
    .locator('[data-action="navigation-session-menu"]')
    .getByRole("button", { name: "More options", exact: true })
    .click()
  await page.getByRole("menuitem", { name: "Rename", exact: true }).click()
  const editor = sidebar.getByRole("textbox", { name: "Rename", exact: true })
  await expect(editor).toBeFocused()
  await expect(editor).toHaveValue("Original title")
  await editor.fill("Updated from sidebar")
  const patch = page.waitForRequest(
    (request) => request.method() === "PATCH" && new URL(request.url()).pathname === `/api/session/${targetID}`,
  )
  await editor.press("Enter")
  expect((await patch).postDataJSON()).toEqual({ title: "Updated from sidebar" })
  await expect(row.getByText("Updated from sidebar", { exact: true })).toBeVisible()
  await expect(page).toHaveURL(homeURL)

  await row.press("F2")
  await expect(editor).toBeFocused()
  await editor.fill("Discarded title")
  await editor.press("Escape")
  await expect(row).toBeFocused()
  await expect(row.getByText("Updated from sidebar", { exact: true })).toBeVisible()
})

test("range actions preserve the draft, skip hidden rows and retry only failed archives", async ({ page }) => {
  const calls: string[] = []
  const sessions = ["Keep", "Work A", "Work B", "Work C"].map((title, i) => ({
    id: "ses_range_" + i,
    title,
    created: 1700000000000 + i,
  }))
  await mockWorkspace(page, {
    name: "Batch",
    sessions,
    seed: { tabs: [sessions[0].id] },
    onSessionArchive: (id) => {
      calls.push(id)
      return id !== sessions[1].id || calls.filter((item) => item === id).length > 1
    },
  })
  await page.goto(sessionHref(sessions[0].id))
  const editor = page.locator('[data-component="composer-editor"]:visible')
  await editor.fill("keep editing")
  const panel = page.getByRole("complementary", { name: "Projects and sessions" })
  const action = (name: string) => panel.getByRole("button", { name, exact: true })
  const row = (i: number) => panel.locator(`[data-session="${sessions[i].id}"]`)
  await action("Select sessions").click()
  await row(3).click()
  await row(1).click({ modifiers: ["Shift"] })
  await expect(row(2)).toHaveAttribute("aria-pressed", "true")
  await expect(row(0)).toHaveAttribute("aria-pressed", "false")
  await action("Pin").click()
  await expect(panel.locator('[data-section="pinned"] [data-session]')).toHaveCount(3)
  await action("Unpin").click()
  await expect(panel.locator('[data-section="pinned"]')).toHaveCount(0)
  await panel.getByRole("searchbox").fill("Work")
  await expect(panel.getByText("Selected (0)", { exact: true })).toBeVisible()
  await action("Select all visible").click()
  await row(2).click()
  await action("Archive").click()
  await expect(action("Confirm archive")).toBeVisible()
  await action("Cancel").click()
  await expect(row(3)).toHaveAttribute("aria-pressed", "true")
  await action("Archive").click()
  expect(calls).toEqual([])
  await action("Confirm archive").click()
  await expect(panel.getByRole("status")).toContainText("Work A")
  await expect(row(3)).toHaveCount(0)
  await expect(row(1)).toHaveAttribute("aria-pressed", "true")
  await expect(row(2)).toHaveAttribute("aria-pressed", "false")
  await action("Archive").click()
  await action("Confirm archive").click()
  await expect(row(1)).toHaveCount(0)
  await expect(row(2)).toBeVisible()
  await expect(page).toHaveURL(sessionHref(sessions[0].id))
  await expect(editor).toHaveText("keep editing")
  expect(calls.toSorted()).toEqual([sessions[1].id, sessions[1].id, sessions[3].id])
})

test("searching subagents keeps the parent reachable and out of the selection", async ({ page }) => {
  const parent = { id: "ses_picker_parent", title: "Release review" }
  const child = { id: "ses_picker_child", title: "Inspect changelog", agent: "explore", parentID: parent.id }
  const nested = { id: "ses_picker_nested", title: "Verify assets", parentID: child.id }
  const calls: string[] = []
  const request = { id: "allow_read", sessionID: child.id, action: "read", resources: ["notes.md"] }
  await mockWorkspace(page, {
    name: "Picker",
    sessions: [parent, child, nested],
    seed: { tabs: [parent.id] },
    permissions: [request],
    attention: {
      data: [
        {
          session: {
            ...child,
            projectID: "proj_picker",
            cost: 0,
            location: { directory: "C:/OpenCode/Picker" },
            time: { created: 1, updated: 1 },
            tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
          },
          permissions: [request],
          forms: [],
        },
      ],
      unavailable: [],
    },
    onSessionArchive: (id) => {
      calls.push(id)
      return true
    },
  })
  await page.goto(sessionHref(parent.id))
  await expect(page.locator('[data-component="composer-editor"]')).toBeEditable()
  const panel = page.getByRole("complementary", { name: "Projects and sessions" })
  await panel.getByRole("button", { name: "Subagents", exact: true }).click()
  const list = panel.getByRole("region", { name: "Subagent sessions" })
  await expect(list.getByRole("button", { name: /Inspect changelog/ })).toBeVisible()
  await expect(list.getByRole("button", { name: /Inspect changelog/ })).toContainText("Needs input")
  await panel.getByRole("searchbox", { name: "Find subagents" }).fill("assets")
  await expect(list.getByRole("button", { name: /Inspect changelog/ })).toHaveCount(0)
  await list.getByRole("button", { name: /Verify assets/ }).click()
  await expect(page).toHaveURL(sessionHref(nested.id))
  await list.getByRole("button", { name: /Release review/ }).click()
  await expect(page).toHaveURL(sessionHref(parent.id))
  await expect(page.locator('[data-component="composer-editor"]:visible')).toBeEditable()
  await panel.getByRole("button", { name: "By attention" }).click()
  await panel.getByRole("button", { name: "Select sessions" }).click()
  await panel.getByRole("button", { name: "Select all visible" }).click()
  await expect(panel.getByText("Selected (1)", { exact: true })).toBeVisible()
  await panel.getByRole("button", { name: "Archive", exact: true }).click()
  await panel.getByRole("button", { name: "Confirm archive" }).click()
  await expect(panel.getByRole("status")).toContainText("Release review — busy or awaiting input")
  expect(calls).toEqual([])
})

test("archive follows missing ancestors and skips a project when a parent cannot be verified", async ({ page }) => {
  const root = { id: "ses_guard_root", title: "Check before archive" }
  const parent = "ses_guard_intermediate"
  const pending = {
    id: "ses_guard_nested",
    parentID: parent,
    title: "Approve release",
    projectID: "proj_guard",
    location: { directory: "C:/OpenCode/Guard" },
    time: { created: 1, updated: 1 },
    cost: 0,
    tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
  }
  const permission = { id: "allow_read", sessionID: pending.id, action: "read", resources: ["notes.md"] }
  const archived: string[] = []
  await mockWorkspace(page, {
    name: "Guard",
    sessions: [root],
    attention: { data: [{ session: pending, permissions: [permission], forms: [] }], unavailable: [] },
    onSessionArchive: (id) => {
      archived.push(id)
      return true
    },
  })
  let checks = 0
  await page.route(/\/api\/session\/ses_guard_intermediate(?:\?.*)?$/, async (route) => {
    if (++checks > 1) return route.fulfill({ status: 404, json: {} })
    await route.fulfill({ json: { data: { ...pending, id: parent, parentID: root.id } } })
  })
  await page.goto(sessionHref(root.id))
  await expect(page.locator('[data-component="composer-editor"]:visible')).toBeEditable()
  const panel = page.getByRole("complementary", { name: "Projects and sessions" })
  const action = (name: string) => panel.getByRole("button", { name, exact: true })
  await action("Select sessions").click()
  await action("Select all visible").click()
  for (const reason of ["busy or awaiting input", "could not verify pending requests"]) {
    await action("Archive").click()
    await action("Confirm archive").click()
    await expect(panel.getByRole("status")).toContainText(reason)
    await expect(panel.getByText("Selected (1)", { exact: true })).toBeVisible()
  }
  expect(checks).toBe(2)
  expect(archived).toEqual([])
})

test("navigation shares pins, filtering, keyboard focus and persisted panel width", async ({ page }, testInfo) => {
  await mockStressTimeline(page)
  await seed(page, {
    projects: { local: [{ worktree: fixture.directory, expanded: true }] },
    lastProject: { local: fixture.directory },
    tabs: [fixture.sourceID],
  })
  await page.goto(sessionHref(fixture.sourceID))
  await expect(page.locator('[data-component="composer-editor"]')).toBeEditable()
  const rail = page.getByRole("navigation", { name: "Navigation", exact: true })
  const home = rail.getByRole("button", { name: "Home", exact: true })
  const server = rail.getByRole("button", { name: "Server", exact: true })
  await expect(home).toBeVisible()
  await expect(home).toContainText("Home")
  await expect(rail.locator("[data-sidebar-rail-item]")).toHaveText(["Home", "Server", "Agents", "Settings", "Help"])
  await page.screenshot({ path: testInfo.outputPath("navigation.png") })
  await expect(rail.locator('[data-sidebar-rail-item][tabindex="0"]')).toHaveCount(1)
  await home.focus()
  await home.press("ArrowDown")
  await expect(server).toBeFocused()
  await page.keyboard.press("End")
  await expect(rail.getByRole("button", { name: "Help", exact: true })).toBeFocused()
  await page.keyboard.press("Home")
  await expect(home).toBeFocused()

  const toggle = page.getByRole("button", { name: /^(Show|Hide) Projects and sessions$/ })
  await expect(toggle).toHaveAttribute("aria-expanded", "true")
  const sidebar = page.getByRole("complementary", { name: "Projects and sessions", exact: true })
  await expect(sidebar.getByRole("button", { name: "New session", exact: true })).toBeInViewport()
  await sidebar.getByRole("button", { name: "Search", exact: true }).click()
  await expect(page.getByPlaceholder("Search files, commands, and sessions", { exact: true })).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(sidebar.getByRole("button", { name: "By attention", exact: true })).toHaveAttribute(
    "aria-pressed",
    "true",
  )
  await sidebar.getByRole("button", { name: "By project", exact: true }).click()
  const target = sidebar.locator(
    `[data-section="projects"] [data-action="navigation-session"][data-session="${fixture.targetID}"]`,
  )
  await expect(target).toBeVisible()
  await target.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Pin", exact: true }).click()
  const pinned = sidebar.locator('[data-section="pinned"]')
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeVisible()
  await pinned.getByRole("button", { name: "Pinned", exact: true }).click()
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeHidden()
  const filter = sidebar.getByRole("searchbox")
  await filter.fill(fixture.expected.targetTitle)
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeVisible()
  await expect(sidebar.locator(`[data-session="${fixture.sourceID}"]`)).toHaveCount(0)
  await filter.press("Escape")
  await expect(filter).toHaveValue("")
  await expect(filter).toBeFocused()
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeHidden()
  await pinned.getByRole("button", { name: "Pinned", exact: true }).click()
  await pinned.locator(`[data-session="${fixture.targetID}"]`).click()
  await expect(page).toHaveURL(sessionHref(fixture.targetID))
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toHaveAttribute("aria-current", "page")

  const resize = page.getByRole("separator", { name: "Resize Projects and sessions" })
  await resize.focus()
  await resize.press("Home")
  await expect(resize).toHaveAttribute("aria-valuenow", "208")
  const search = sidebar.getByRole("button", { name: "Search", exact: true })
  const add = sidebar.getByRole("button", { name: "New session", exact: true })
  await expect(search).toHaveText("")
  await expect(add).toHaveText("")
  await expect.poll(async () => {
    const [input, lens, plus] = await Promise.all([filter.boundingBox(), search.boundingBox(), add.boundingBox()])
    if (!input || !lens || !plus) return false
    const mid = input.y + input.height / 2
    return input.width > 100 && input.x + input.width <= lens.x && lens.x + lens.width <= plus.x &&
      Math.abs(lens.y + lens.height / 2 - mid) <= 1 && Math.abs(plus.y + plus.height / 2 - mid) <= 1
  }).toBe(true)
  await sidebar.locator('[data-slot="session-search-actions"]').screenshot({ path: testInfo.outputPath("compact-session-menu.png") })
  await resize.press("End")
  await expect(resize).toHaveAttribute("aria-valuenow", "400")
  await page.reload()
  await expect(page.locator('[data-component="composer-editor"]')).toBeEditable()
  await expect(resize).toHaveAttribute("aria-valuenow", "400")
  await page.setViewportSize({ width: 920, height: 640 })
  const main = page.getByRole("main")
  const edgeAligned = async () => {
    const [edge, content] = await Promise.all([toggle.boundingBox(), main.boundingBox()])
    return !!edge && !!content && Math.abs(edge.x + edge.width / 2 - content.x) < 1
  }
  await expect.poll(edgeAligned).toBe(true)
  await expect(page.locator('[data-component="markdown"]').first()).toBeVisible()
  await page.screenshot({ path: testInfo.outputPath("navigation-open.png"), animations: "disabled" })
  const railBox = await rail.boundingBox()
  await toggle.click()
  await expect(toggle).toHaveAccessibleName("Show Projects and sessions")
  await expect(page.locator('[data-component="markdown"]').first()).toBeVisible()
  await expect(resize).toHaveCount(0)
  await expect(rail).toBeInViewport()
  await expect.poll(() => rail.boundingBox()).toEqual(railBox)
  await expect.poll(edgeAligned).toBe(true)
  await expect.poll(async () => {
    const content = await main.boundingBox()
    return !!content && !!railBox && Math.abs(content.x - railBox.x - railBox.width) < 1
  }).toBe(true)
  await page.screenshot({ path: testInfo.outputPath("navigation-collapsed.png"), animations: "disabled" })
  await page.keyboard.press("ControlOrMeta+b")
  await expect(toggle).toHaveAccessibleName("Hide Projects and sessions")
  await expect(resize).toHaveAttribute("aria-valuenow", "400")
  await expect(sidebar.getByRole("button", { name: "By project", exact: true })).toHaveAttribute("aria-pressed", "true")
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeVisible()
  const box = await resize.boundingBox()
  if (!box) throw new Error("Missing panel resize handle")
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x - 300, box.y + box.height / 2, { steps: 5 })
  await page.mouse.up()
  await expect(toggle).toHaveAttribute("aria-expanded", "false")
  await expect(sidebar).toHaveAttribute("inert", "")
  await toggle.click()
  await resize.press("Enter")
  await expect(resize).toHaveAttribute("aria-valuenow", "272")
  await sidebar.getByRole("button", { name: "New session", exact: true }).click()
  await expect(page).toHaveURL(/\/new-session\?draftId=/)
  await server.click()
  await expect(server).toHaveAttribute("aria-pressed", "true")
  await expect(rail.getByRole("button", { name: "Settings", exact: true })).toHaveAttribute("aria-pressed", "false")
})
