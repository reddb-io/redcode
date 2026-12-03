import { expect, test, type ElectronApplication, type Page } from "@playwright/test"
import { writeFile } from "node:fs/promises"
import path from "node:path"
import { pathToFileURL } from "node:url"
import { packagedFlow } from "../utils/packaged-flow"
import { expectSessionTitle } from "../utils/waits"

const site = "https://profile-fixture.invalid/"
const primary = { id: "ses_profile_primary", title: "Browser profile primary" }
const other = { id: "ses_profile_other", title: "Browser profile other" }

async function openSession(page: Page, title: string) {
  const home = page.getByRole("button", { name: "Home", exact: true })
  await home.click()
  await page.locator('[data-component="home-session-row"]').filter({ hasText: title }).click()
  await expectSessionTitle(page, title)
}

async function openBrowser(page: Page) {
  await page.keyboard.press("Control+K")
  await page.getByRole("textbox", { name: "Search files, commands, and sessions", exact: true }).fill("Open browser")
  await page.getByRole("option", { name: /^Open browser\b/ }).click()
  await expect(page.getByRole("button", { name: "Browser options", exact: true })).toBeEnabled()
}

function partitions(app: ElectronApplication) {
  return app.evaluate(({ webContents, session }) =>
    webContents
      .getAllWebContents()
      .filter((view) => view.session !== session.defaultSession)
      .map((view) => ({ id: view.id, storage: view.session.storagePath ?? null, url: view.getURL() })),
  )
}

async function profileAction(page: Page, name: string) {
  await page.getByRole("button", { name: "Browser options", exact: true }).click()
  await page.getByRole("menuitem", { name, exact: true }).click()
}

test("an opted-in site cookie survives desktop restart and clears on opt-out, isolated from other conversations", async () => {
  const fixture = await packagedFlow()
  try {
    const preview = path.join(fixture.directory, "browser-preview.html")
    await writeFile(preview, "<!doctype html><title>Profile fixture</title><h1>Profile fixture</h1>")
    const previewURL = pathToFileURL(preview).href
    const initial = await fixture.launch()
    await Promise.all(
      [primary, other].map((item) =>
        fixture.request("/api/session", {
          ...item,
          location: { directory: fixture.directory },
        }),
      ),
    )
    await initial.page.reload()
    await openSession(initial.page, primary.title)
    await openBrowser(initial.page)
    const address = initial.page.getByRole("combobox", { name: "Browser address", exact: true })
    await address.fill(previewURL)
    await address.press("Enter")
    await expect
      .poll(() => partitions(initial.app))
      .toEqual([{ id: expect.any(Number), storage: null, url: previewURL }])
    await profileAction(initial.page, "Keep site data for this conversation")
    await expect
      .poll(() => partitions(initial.app))
      .toEqual([{ id: expect.any(Number), storage: expect.any(String), url: previewURL }])
    const [saved] = await partitions(initial.app)
    if (!saved?.storage) throw new Error("Persistent Chromium profile is absent")
    const storage = saved.storage
    await initial.app.evaluate(
      async ({ webContents }, value) => {
        const view = webContents.fromId(value.id)
        if (!view) throw new Error("The browser view disappeared before writing its test cookie")
        await view.session.cookies.set({
          url: value.site,
          name: "packaged_profile_test",
          value: "remembered",
          expirationDate: Date.now() / 1000 + 3600,
        })
      },
      { id: saved.id, site },
    )
    await fixture.quit()

    const restored = await fixture.launch()
    await openSession(restored.page, primary.title)
    // It must reattach the saved tab. Opening a new tab would hide a restoration bug.
    await expect(restored.page.getByRole("button", { name: "Browser options", exact: true })).toBeEnabled()
    await expect.poll(() => partitions(restored.app)).toEqual([{ id: expect.any(Number), storage, url: previewURL }])
    // fromPath would open a second Chromium context for this directory and cache its own cookie jar.
    const cookies = () =>
      restored.app.evaluate(
        async ({ session }, value) => {
          const profile = session.fromPartition(value.partition)
          if (profile.storagePath !== value.storage) throw new Error("Unexpected browser profile")
          const list = await profile.cookies.get({ url: value.site })
          return list.map((cookie) => `${cookie.name}=${cookie.value}`)
        },
        { storage, site, partition: `persist:${path.basename(storage)}` },
      )
    expect(await cookies()).toEqual(["packaged_profile_test=remembered"])

    await openSession(restored.page, other.title)
    await openBrowser(restored.page)
    await expect.poll(async () => (await partitions(restored.app)).some((item) => item.storage === null)).toBe(true)
    const otherCookies = await restored.app.evaluate(async ({ webContents, session }, url) => {
      const view = webContents
        .getAllWebContents()
        .find((item) => item.session !== session.defaultSession && !item.session.storagePath)
      if (!view) throw new Error("The second conversation has no private browser view")
      return view.session.cookies.get({ url })
    }, site)
    expect(otherCookies).toEqual([])

    await openSession(restored.page, primary.title)
    await profileAction(restored.page, "Turn off and clear saved site data")
    await expect.poll(async () => (await partitions(restored.app)).some((item) => item.storage === storage)).toBe(false)
    await restored.page.getByRole("button", { name: "Browser options", exact: true }).click()
    await expect(
      restored.page.getByRole("menuitem", { name: "Keep site data for this conversation", exact: true }),
    ).toBeVisible()
    expect(await cookies()).toEqual([])
  } finally {
    await fixture.close()
  }
})

test("Design uses the session workspace and keeps the browser view and chat draft when switching", async () => {
  const fixture = await packagedFlow()
  try {
    const { app, page } = await fixture.launch()
    const session = { id: "ses_packaged_design_workspace", title: "Design workspace checkout" }
    await fixture.request("/api/session", {
      ...session,
      agent: "design",
      location: { directory: fixture.directory },
    })
    const route = `/design/session/${session.id}`
    const design = await fixture.requestJson<{ id: string; root: string; entry: string }>(route, {
      name: "Checkout",
      target: "app",
      journey: "new",
      engine: "html",
      kind: "screen",
    })
    await writeFile(
      path.join(design.root, design.entry),
      '<!doctype html><label>Checkout <input id="checkout"></label>',
    )
    await fixture.request(`${route}/${design.id}/revision`, { name: "Checkout" })
    await page.reload()
    await openSession(page, session.title)
    const prompt = page.getByRole("textbox", { name: "Prompt", exact: true })
    await prompt.fill("Keep the chat draft")
    const designButton = page.getByRole("button", { name: "Design", exact: true })
    await designButton.click()
    const workspace = page.locator('[data-slot="session-primary-workspace"]')
    const header = workspace.locator('[data-slot="design-workspace-header"]')
    const canvas = workspace.locator('[data-slot="design-workspace-canvas"]')
    await expect(canvas).toBeVisible()
    expect((await header.boundingBox())?.height).toBeLessThanOrEqual(48)
    expect((await canvas.boundingBox())?.y).toBeCloseTo((await header.boundingBox())!.y + 48)
    const views = async () => (await partitions(app)).filter((item) => item.url.includes("canvas=1"))
    await expect.poll(async () => (await views()).length).toBe(1)
    const [view] = await views()
    if (!view) throw new Error("Design preview has no browser view")
    await expect
      .poll(() =>
        app.evaluate(
          ({ webContents }, id) =>
            webContents
              .fromId(id)
              ?.executeJavaScript(
                '!!document.getElementById("review")?.shadowRoot?.getElementById("preview")?.getAttribute("srcdoc")',
              ),
          view.id,
        ),
      )
      .toBe(true)
    await header.getByRole("button", { name: "Notes", exact: true }).click()
    await expect
      .poll(() =>
        app.evaluate(
          ({ webContents }, id) =>
            webContents
              .fromId(id)
              ?.executeJavaScript(
                'document.getElementById("review")?.shadowRoot?.getElementById("inspector-sheet")?.open',
              ),
          view.id,
        ),
      )
      .toBe(true)
    await header.getByRole("button", { name: "Conversation", exact: true }).click()
    await expect(prompt).toHaveText("Keep the chat draft")
    await designButton.click()
    await expect(canvas).toBeVisible()
    await expect.poll(views).toEqual([view])
    await expect
      .poll(() =>
        app.evaluate(
          ({ webContents }, id) =>
            webContents
              .fromId(id)
              ?.executeJavaScript(
                'document.getElementById("review")?.shadowRoot?.getElementById("inspector-sheet")?.open',
              ),
          view.id,
        ),
      )
      .toBe(true)
    await fixture.quit()
  } finally {
    await fixture.close()
  }
})
