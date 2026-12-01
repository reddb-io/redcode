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
  const toggle = page.locator('[data-slot="titlebar-v2"]').getByRole("button", { name: "Toggle sidebar", exact: true })
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click()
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
  const toggle = page.locator('[data-slot="titlebar-v2"]').getByRole("button", {
    name: "Toggle sidebar",
    exact: true,
  })
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click()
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
  await expect(rail.locator("[data-rail-item]")).toHaveText(["Home", "Server", "Agents", "Settings", "Help"])
  await page.screenshot({ path: testInfo.outputPath("navigation.png") })
  await expect(rail.locator('[data-rail-item][tabindex="0"]')).toHaveCount(1)
  await home.focus()
  await home.press("ArrowDown")
  await expect(server).toBeFocused()
  await page.keyboard.press("End")
  await expect(rail.getByRole("button", { name: "Help", exact: true })).toBeFocused()
  await page.keyboard.press("Home")
  await expect(home).toBeFocused()

  const toggle = page.locator('[data-slot="titlebar-v2"]').getByRole("button", { name: "Toggle sidebar", exact: true })
  await expect(rail.getByRole("button", { name: "Toggle sidebar", exact: true })).toHaveCount(0)
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click()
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

  const resize = sidebar.getByRole("separator")
  await resize.focus()
  await resize.press("Home")
  await expect(resize).toHaveAttribute("aria-valuenow", "220")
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
  await expect(resize).toHaveAttribute("aria-valuenow", "420")
  await page.reload()
  await expect(page.locator('[data-component="composer-editor"]')).toBeEditable()
  await expect(sidebar.getByRole("separator")).toHaveAttribute("aria-valuenow", "420")
  await expect(sidebar.getByRole("button", { name: "By project", exact: true })).toHaveAttribute("aria-pressed", "true")
  await expect(pinned.locator(`[data-session="${fixture.targetID}"]`)).toBeVisible()
  const box = await sidebar.getByRole("separator").boundingBox()
  if (!box) throw new Error("Missing panel resize handle")
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x - 300, box.y + box.height / 2, { steps: 5 })
  await page.mouse.up()
  await expect(toggle).toHaveAttribute("aria-expanded", "false")
  await expect(sidebar).toHaveAttribute("inert", "")
  await toggle.click()
  await sidebar.getByRole("button", { name: "New session", exact: true }).click()
  await expect(page).toHaveURL(/\/new-session\?draftId=/)
  await server.click()
  await expect(server).toHaveAttribute("aria-pressed", "true")
  await expect(rail.getByRole("button", { name: "Settings", exact: true })).toHaveAttribute("aria-pressed", "false")
})
