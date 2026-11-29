import { expect, test, type Locator, type Page } from "@playwright/test"
import { NO_PROVIDER, T0, holdRoute, provider } from "../utils/app"
import { openDraft, openSession } from "../utils/workspace"
import { mockGoal } from "../utils/goal-fixture"

test.use({ permissions: ["clipboard-read", "clipboard-write"] })

test("goal commands manage the current session and ask before ambiguous changes", async ({ page }) => {
  const { editor } = await openSession(page, { name: "DesktopGoal" })
  const fixture = await mockGoal(page, { ambiguous: true })
  await editor.fill("/goal")
  await editor.press("Escape")
  await editor.press("Enter")
  const dialog = page.getByRole("dialog", { name: "Goal", exact: true })
  await expect(dialog.getByText("No goal yet. Set an objective to start working on it.")).toBeVisible()
  await dialog.getByRole("button", { name: "Set goal", exact: true }).click()
  await dialog.getByLabel("What does done look like?").fill("Ship the desktop feature")
  await dialog.getByRole("button", { name: "Start goal", exact: true }).click()
  await expect(dialog.getByText("Ship the desktop feature", { exact: true })).toBeVisible()
  await dialog.getByRole("button", { name: "Pause goal", exact: true }).click()
  await expect(dialog.getByText(/Goal paused/)).toBeVisible()
  await dialog.getByRole("button", { name: "Resume goal", exact: true }).click()
  await expect(dialog.getByText(/Goal active/)).toBeVisible()
  await dialog.getByRole("button", { name: "Close", exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await editor.fill("/goal budget 25 steps 200k tokens")
  await editor.press("Enter")
  await expect(dialog.getByText(/0 \/ 25 steps/)).toBeVisible()
  await dialog.getByRole("button", { name: "Close", exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await editor.fill("/goal maybe stop this")
  await editor.press("Enter")
  await expect(dialog.getByText("What should happen with “maybe stop this”?")).toBeVisible()
  expect(fixture.requests.filter((request) => request.body.action === "pause")).toHaveLength(1)
  await dialog.getByRole("button", { name: "Pause goal", exact: true }).click()
  await expect(dialog.getByText(/Goal paused/)).toBeVisible()
  await dialog.getByRole("button", { name: "Drop goal", exact: true }).click()
  await expect(dialog.getByText("No goal yet. Set an objective to start working on it.")).toBeVisible()
  expect(fixture.requests.every((request) => request.sessionID === "ses_desktopgoal")).toBe(true)
})

test("a goal in a new session starts in the selected project without sending a prompt", async ({ page }) => {
  const prompts: string[] = []
  const creations: unknown[] = []
  const { editor } = await openDraft(page, {
    name: "NewDesktopGoal",
    onPrompt: ({ sessionID }) => prompts.push(sessionID),
    onSessionCreate: (body) => {
      creations.push(body)
    },
  })
  const fixture = await mockGoal(page)
  await editor.fill("/goal Build a reliable import")
  await editor.press("Enter")
  await expect.poll(() => fixture.requests.filter((request) => request.path === "goal").length).toBe(1)
  const created = fixture.requests.find((request) => request.path === "goal")!
  expect(created.body.objective).toBe("Build a reliable import")
  expect(creations).toEqual([
    expect.objectContaining({ id: created.sessionID, location: { directory: "C:/OpenCode/NewDesktopGoal" } }),
  ])
  await expect(page).toHaveURL(new RegExp(`/session/${created.sessionID}$`))
  expect(prompts).toEqual([])
})

test("a failed goal start keeps the objective and retries the same new session", async ({ page }) => {
  const sessions: string[] = []
  const { editor } = await openDraft(page, {
    name: "GoalRetry",
    onSessionCreate: (body) => {
      if (typeof body.id === "string") sessions.push(body.id)
    },
  })
  const fixture = await mockGoal(page, { failStart: true })
  await editor.fill("/goal Deliver the feature")
  await editor.press("Enter")
  const dialog = page.getByRole("dialog", { name: "Goal", exact: true })
  await expect(dialog.getByRole("alert")).toContainText("Goal service unavailable")
  await expect(dialog.getByLabel("What does done look like?")).toHaveValue("Deliver the feature")
  await dialog.getByRole("button", { name: "Start goal", exact: true }).click()
  await expect.poll(() => fixture.requests.filter((request) => request.path === "goal").length).toBe(2)
  expect(sessions).toHaveLength(1)
  expect(fixture.requests.map((request) => request.sessionID)).toEqual([sessions[0], sessions[0]])
  await expect(page).toHaveURL(new RegExp(`/session/${sessions[0]}$`))
})

test("Shift+Tab cycles primary agents while preserving the prompt", async ({ page }) => {
  const { editor } = await openDraft(page, {
    name: "AgentCycle",
    agents: ["build", "plan"].map((id) => ({
      id,
      name: id === "build" ? "Build" : "Plan",
      mode: "primary",
      hidden: false,
      request: { settings: {}, headers: {}, body: {} },
      permissions: [],
    })),
  })
  await expect(page.getByRole("button", { name: "Choose agent", exact: true })).toHaveText("build")
  await editor.fill("Keep the draft while changing agents")
  await editor.press("Shift+Tab")
  await expect(page.getByRole("button", { name: "Choose agent", exact: true })).toHaveText("plan")
  await expect(editor).toHaveText("Keep the draft while changing agents")
  await expect(editor).toBeFocused()
  await editor.press("Shift+Tab")
  await expect(page.getByRole("button", { name: "Choose agent", exact: true })).toHaveText("build")
})

test("sending keeps the saved Codex model when the session agent is absent from the catalog", async ({ page }) => {
  const fallback = provider()
  const codex = provider({ id: "gpt-6.2-sol", name: "GPT-6.2-Sol", variants: { high: {} } })
  const prompts: unknown[] = []
  const { editor } = await openSession(page, {
    name: "SavedCodex",
    agents: [
      {
        id: "build",
        name: "Build",
        mode: "primary",
        hidden: false,
        request: { settings: {}, headers: {}, body: {} },
        permissions: [],
      },
    ],
    provider: {
      ...fallback,
      all: [...fallback.all, { ...codex.all[0]!, id: "openai", name: "OpenAI" }],
      connected: [...fallback.connected, "openai"],
    },
    sessions: [
      { id: "ses_savedcodex", agent: "design", model: { providerID: "openai", id: "gpt-6.2-sol", variant: "high" } },
    ],
    onPrompt: ({ body }) => prompts.push(body),
  })

  await editor.fill("Continue the existing work")
  await editor.press("Enter")
  await expect.poll(() => prompts).toMatchObject([
    {
      text: "Continue the existing work",
      metadata: { agent: "design", model: { providerID: "openai", modelID: "gpt-6.2-sol", variant: "high" } },
    },
  ])
})

test("a draft applies dual reasoning before admitting its first prompt", async ({ page }) => {
  const mode = Promise.withResolvers<void>()
  const changed: { sessionID: string; body: unknown }[] = []
  const prompts: string[] = []
  const { editor } = await openDraft(page, {
    name: "DualReasoning",
    onReasoningMode: async (input) => {
      changed.push(input)
      await mode.promise
    },
    onPrompt: ({ sessionID }) => prompts.push(sessionID),
  })
  await page.getByRole("button", { name: "Reasoning mode", exact: true }).click()
  await page.getByRole("menuitemradio", { name: "Dual · S1 evaluates S2", exact: true }).click()
  await editor.fill("Evaluate this carefully")
  await editor.press("Enter")
  await expect.poll(() => changed.length).toBe(1)
  expect(changed[0]?.body).toEqual({ reasoning: "dual" })
  expect(prompts).toEqual([])
  await expect(page).toHaveURL(/\/new-session\?/)
  mode.resolve()
  await expect.poll(() => prompts).toEqual([changed[0]!.sessionID])
  await expect(page).toHaveURL(new RegExp(`/session/${changed[0]!.sessionID}$`))
})

test("a reasoning failure keeps the draft and its prompt recoverable", async ({ page }) => {
  const requests: unknown[] = []
  const prompts: string[] = []
  const { editor } = await openDraft(page, {
    name: "ReasoningRetry",
    onReasoningMode: ({ body }) => {
      requests.push(body)
      if (requests.length === 1) throw new Error("Evaluator unavailable")
    },
    onPrompt: ({ sessionID }) => prompts.push(sessionID),
  })
  await page.getByRole("button", { name: "Reasoning mode", exact: true }).click()
  await page.getByRole("menuitemradio", { name: "Dual · S1 evaluates S2", exact: true }).click()
  await editor.fill("Keep this prompt")
  await editor.press("Enter")
  await expect(page.getByText("Could not change the reasoning mode", { exact: true })).toBeVisible()
  await expect(page).toHaveURL(/\/new-session\?/)
  await expect(editor).toHaveText("Keep this prompt")
  expect(prompts).toEqual([])
  await editor.press("Enter")
  await expect.poll(() => prompts.length).toBe(1)
  expect(requests).toEqual([{ reasoning: "dual" }, { reasoning: "dual" }])
})

test("reasoning dialogs preserve keyboard selection, evaluation details and Settings handoff", async ({ page }) => {
  const errors: string[] = []
  page.on("pageerror", (error) => errors.push(error.message))
  const { editor } = await openSession(page, {
    name: "ReasoningDialogs",
    intelligenceHistory: [
      {
        id: "evaluation_dialog",
        fingerprint: "dialog",
        sessionID: "ses_reasoningdialogs",
        operation: "response_quality",
        policy: "review",
        decision: "needs_revision",
        model: "fixture-evaluator",
        answers: {},
        issues: ["Missing validation"],
        created: T0,
        duration: 125,
        usage: { input_tokens: 100, output_tokens: 20, cost: 0.001, unpriced: 1 },
      },
    ],
  })
  await editor.fill("Preserve this draft")
  await page.keyboard.press("ControlOrMeta+Shift+P")
  const palette = page.getByRole("dialog", { name: "Search files, commands, and sessions", exact: true })
  await palette.getByRole("textbox").fill("Reasoning mode")
  await palette.getByRole("option", { name: /^Reasoning mode…/ }).click()
  const mode = page.getByRole("dialog", { name: "Reasoning mode…", exact: true })
  const current = mode.getByRole("menuitemradio", { name: "Use service default", exact: true })
  await expect(current).toBeFocused()
  await current.press("End")
  await expect(mode.getByRole("menuitemradio", { name: "Dual · S1 evaluates S2", exact: true })).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(mode).toBeHidden()
  const trigger = page.getByRole("button", { name: "Reasoning mode", exact: true })
  await trigger.click()
  await page.getByRole("menuitem", { name: "Intelligence status", exact: true }).click()
  const status = page.getByRole("dialog", { name: "S1 / S2 · Models and evaluations", exact: true })
  await expect(status.getByText("Single (S2 only) · Default", { exact: true })).toBeVisible()
  await expect(status.getByText("response_quality · dual · needs_revision", { exact: true })).toBeVisible()
  await expect(
    status.getByText("125 ms · 120 tokens · $0.00100 + unknown cost · Missing validation", { exact: true }),
  ).toBeVisible()
  await expect(editor).toHaveText("Preserve this draft")
  await status.getByRole("button", { name: "Configure reasoning roles", exact: true }).click()
  await expect(status).toBeHidden()
  await expect(page.getByTestId("settings-screen").getByRole("tab", { name: "Models", exact: true })).toHaveAttribute(
    "aria-selected",
    "true",
  )
  expect(errors).toEqual([])
})

async function draft(page: Page) {
  const { editor } = await openDraft(page, { name: "ComposerDraft", provider: NO_PROVIDER })
  await editor.click()

  return editor
}

async function expectCaretVisible(input: Locator) {
  await expect
    .poll(() =>
      input.evaluate((element) => {
        const selection = window.getSelection()

        if (!selection?.isCollapsed || !selection.rangeCount || !element.contains(selection.anchorNode)) return false
        const caret = selection.getRangeAt(0).getBoundingClientRect()
        const viewport = (element.closest("[data-scrollable]") ?? element).getBoundingClientRect()

        return caret.height > 0 && caret.top >= viewport.top - 1 && caret.bottom <= viewport.bottom + 1
      }),
    )
    .toBe(true)
}

test("keeps a 25000-line crash report editable in a new session", async ({ page }) => {
  const input = await draft(page)
  const text = "Thread 0 Crashed:\n" + "0   Example  0x0000000100000000 frame + 32\n".repeat(25000) + "End of report"
  await page.evaluate((text) => navigator.clipboard.writeText(text), text)

  const events = await input.evaluateHandle((element) => {
    const events = { count: 0 }
    element.addEventListener("input", () => events.count++)

    return events
  })

  await page.keyboard.press("ControlOrMeta+V")
  await expect.poll(async () => (await input.innerText()) === text).toBe(true)
  expect(await events.evaluate((events) => events.count)).toBe(1)
  await expect(input).toBeFocused()
  await expectCaretVisible(input)
  const scroll = page.locator('[data-component="composer-scroll"]')
  await expect(scroll.locator(".scroll-view__viewport")).toHaveCSS("scrollbar-width", "none")
  await expect(scroll.locator(".scroll-view__thumb")).toBeVisible()
  await page.keyboard.type("!")
  await expect.poll(async () => (await input.innerText()) === text + "!").toBe(true)
  await expectCaretVisible(input)
  const thumb = await scroll.locator(".scroll-view__thumb").boundingBox()
  const bounds = await scroll.boundingBox()

  if (!thumb || !bounds) throw new Error("Missing composer scrollbar bounds")
  await page.mouse.move(thumb.x + thumb.width / 2, thumb.y + thumb.height / 2)
  await page.mouse.down()
  await page.mouse.move(thumb.x + thumb.width / 2, bounds.y + 8 + thumb.height / 2)
  await page.mouse.up()
  await expect(scroll.locator(".scroll-view__viewport")).toHaveJSProperty("scrollTop", 0)
  await expect(input).toBeFocused()
  await page.keyboard.press("ControlOrMeta+Home")
  await page.keyboard.press("ControlOrMeta+End")
  await expectCaretVisible(input)
})

test("a key-up never moves the caret back after later navigation", async ({ page }) => {
  const input = await draft(page)
  await input.pressSequentially("first line")
  await expect(input).toHaveText("first line")

  // Navigation can land before the next frame; the cursor a key-up recorded must not overwrite it there.
  const offset = await input.evaluate(async (element) => {
    const text = document.createTreeWalker(element, NodeFilter.SHOW_TEXT).nextNode()!
    const selection = window.getSelection()!
    selection.collapse(text, 0)
    element.dispatchEvent(new KeyboardEvent("keyup", { key: "Home", bubbles: true }))
    selection.collapse(text, text.textContent!.length)
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))

    return selection.anchorOffset
  })

  expect(offset).toBe("first line".length)
})

test.describe("touch keyboard", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true })

  test("Return adds a line while the touch dock sends and keeps voice available", async ({ page }) => {
    const prompts: unknown[] = []
    const { editor } = await openSession(page, {
      name: "ComposerTouchReturn",
      sessions: [
        {
          id: "ses_composer_touch_return",
          title: "ComposerTouchReturn",
          agent: "build",
          model: { id: "test", providerID: "opencode" },
        },
      ],
      onPrompt: ({ body }) => prompts.push(body),
    })
    const bar = page.locator('[data-slot="composer-touch-bar"]')

    await expect(bar).toBeVisible()
    await expect(editor).toHaveAttribute("enterkeyhint", "enter")
    await expect(bar.getByRole("button", { name: "Record voice", exact: true })).toBeVisible()

    await editor.fill("first line")
    await editor.press("Enter")
    await editor.pressSequentially("second line")
    await expect.poll(() => editor.innerText()).toBe("first line\nsecond line")
    expect(prompts).toEqual([])

    await bar.getByRole("button", { name: "Send", exact: true }).tap()
    await expect.poll(() => prompts).toEqual([expect.objectContaining({ text: "first line\nsecond line" })])
    await expect(editor).toBeEmpty()

    await editor.fill("from a tablet keyboard")
    await editor.press("ControlOrMeta+Enter")
    await expect
      .poll(() => prompts)
      .toEqual([
        expect.objectContaining({ text: "first line\nsecond line" }),
        expect.objectContaining({ text: "from a tablet keyboard" }),
      ])
  })
})

for (const [width, direction] of [
  [390, "rtl"],
  [1280, "ltr"],
] as const) {
  test(`reveals a multiline paste in the middle at ${width}px in ${direction}`, async ({ page }) => {
    const input = await draft(page)
    await page.setViewportSize({ width, height: 800 })
    await page.evaluate((direction) => (document.documentElement.dir = direction), direction)
    const suffix = "\nExisting trailing content".repeat(100)
    await input.fill("Before " + suffix)
    await input.press("ControlOrMeta+Home")
    await input.press("ArrowRight")
    const text = "Pasted line /tmp/example.ts 123 \u0645\u0631\u062d\u0628\u0627\n".repeat(100) + "End of paste"
    await page.evaluate((text) => navigator.clipboard.writeText(text), text)
    await page.keyboard.press("ControlOrMeta+V")
    await expect.poll(() => input.innerText()).toBe("B" + text + "efore " + suffix)
    await expectCaretVisible(input)
    await page.keyboard.type("!")
    await expect.poll(() => input.innerText()).toBe("B" + text + "!efore " + suffix)
    await expectCaretVisible(input)
  })
}

test("pastes plain text without markup and keeps native undo", async ({ page }) => {
  const input = await draft(page)

  for (const text of [
    "single line <b> &amp;",
    "first\nsecond",
    "\n\n  indented\ttext  \n\nlast\n\n",
    'literal <b>bold</b> &amp; & < > "quotes"\n<script>not code</script>\n<img src="example">',
    "first\r\nsecond\rthird",
  ]) {
    await page.evaluate((text) => navigator.clipboard.writeText(text), text)
    await page.keyboard.press("ControlOrMeta+V")
    const expected = text.replace(/\r\n?/g, "\n")
    await expect.poll(() => input.innerText()).toBe(expected)
    await expect(input.locator("b, script, img")).toHaveCount(0)
    await page.keyboard.press("ControlOrMeta+Z")
    await expect(input).toBeEmpty()
    await page.keyboard.press("ControlOrMeta+Shift+Z")
    await expect.poll(() => input.innerText()).toBe(expected)
    await page.keyboard.press("ControlOrMeta+Z")
    await expect(input).toBeEmpty()
  }
})

test("pastes a clipboard image once and submits it with the draft text", async ({ page }) => {
  const prompts: unknown[] = []
  const { editor } = await openDraft(page, {
    name: "ClipboardImage",
    provider: provider({
      id: "vision",
      name: "Vision",
      capabilities: { tools: true, input: ["text", "image"], output: ["text"] },
    }),
    onPrompt: ({ body }) => prompts.push(body),
  })
  await editor.fill("Explain this screenshot")
  await editor.click()
  await page.evaluate(async () => {
    const canvas = document.createElement("canvas")
    canvas.width = 8
    canvas.height = 8
    const context = canvas.getContext("2d")!
    context.fillStyle = "#ff0055"
    context.fillRect(0, 0, 8, 8)
    const blob = await new Promise<Blob>((resolve) => canvas.toBlob((value) => resolve(value!), "image/png"))
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })])
  })
  await editor.press("ControlOrMeta+V")
  const images = page.locator('[data-component="composer-attachments"]').getByRole("img")
  await expect(images).toHaveCount(1)
  await expect(images).toBeVisible()
  await expect(images).toHaveJSProperty("naturalWidth", 8)
  const preview = page.getByRole("button", { name: "image.png", exact: true })
  await preview.press("Enter")
  const dialog = page.getByRole("dialog", { name: "image.png" })
  await expect(dialog.getByRole("img", { name: "image.png" })).toHaveJSProperty("naturalWidth", 8)
  await page.keyboard.press("Escape")
  await expect(dialog).toBeHidden()
  await expect(preview).toBeFocused()
  await expect(editor).toHaveText("Explain this screenshot")
  await editor.press("Enter")
  await expect.poll(() => prompts.length).toBe(1)
  expect(prompts[0]).toMatchObject({
    text: "Explain this screenshot",
    files: [{ name: "image.png", uri: expect.stringMatching(/^data:image\/png;base64,[A-Za-z0-9+/]+=*$/) }],
  })
})

test("replaces only the selected text and leaves the caret after the paste", async ({ page }) => {
  const input = await draft(page)
  await page.evaluate(() => navigator.clipboard.writeText("one\ntwo"))
  await page.keyboard.type("before replace after")
  await expect(input).toHaveText("before replace after")
  await page.evaluate(() => document.fonts.ready)

  const word = await input.evaluate((element) => {
    const range = document.createRange()
    range.setStart(element.firstChild!, 7)
    range.setEnd(element.firstChild!, 14)
    const rect = range.getBoundingClientRect()

    return { x: rect.x, y: rect.y + rect.height / 2, width: rect.width }
  })

  await page.mouse.move(word.x, word.y)
  await page.mouse.down()
  await page.mouse.move(word.x + word.width, word.y, { steps: 5 })
  await page.mouse.up()
  await expect.poll(() => page.evaluate(() => window.getSelection()?.toString())).toBe("replace")
  await page.keyboard.press("ControlOrMeta+V")
  await expect.poll(() => input.innerText()).toBe("before one\ntwo after")
  await page.keyboard.press("ControlOrMeta+Z")
  await expect(input).toHaveText("before replace after")
  await page.keyboard.press("ControlOrMeta+Shift+Z")
  await expect.poll(() => input.innerText()).toBe("before one\ntwo after")
  await page.keyboard.type("!")
  await expect.poll(() => input.innerText()).toBe("before one\ntwo! after")
})

test("shows the dropzone and attaches a dropped file", async ({ page }) => {
  const writes: { path: string; directory: string; body: string }[] = []
  await openDraft(page, {
    name: "ComposerDraft",
    provider: NO_PROVIDER,
    onFileWrite: (write) => void writes.push(write),
  })
  const surface = page.locator('[data-component="new-session"]')
  const dropzone = page.locator('[data-component="session-dropzone"]')

  const transfer = await page.evaluateHandle(() => {
    const value = new DataTransfer()
    value.items.add(new File(["Dropzone fixture"], "dropzone.txt", { type: "text/plain" }))

    return value
  })

  await expect(dropzone).toHaveCount(0)
  await surface.dispatchEvent("dragover", { dataTransfer: transfer })
  await expect(dropzone).toHaveAttribute("data-visible", "true")
  await expect(dropzone).toContainText("Drop files to add")

  await surface.dispatchEvent("drop", { dataTransfer: transfer })
  await expect(page.locator('[data-component="composer-attachments"]')).toContainText("dropzone.txt")
  await expect(dropzone).toHaveCount(0)
  // The file is uploaded to its own directory in the server's temporary directory, then attached by path.
  await expect
    .poll(() => writes)
    .toEqual([
      {
        path: expect.stringMatching(/\/uploads\/[0-9a-f-]{36}\/dropzone\.txt$/),
        directory: "C:/OpenCode/ComposerDraft",
        body: "Dropzone fixture",
      },
    ])
  await expect(page.locator('[data-component="upload-progress"]')).toHaveCount(0)
  await expect(page.locator('[data-component="composer-attachments"]')).toContainText("dropzone.txt")
})

test("cancels an in-flight attachment from its progress notification and preserves the draft", async ({ page }) => {
  const { editor } = await openDraft(page, {
    name: "AttachmentUpload",
    provider: NO_PROVIDER,
    onFileWrite: () => {},
  })
  await editor.fill("Keep this draft")
  const held = await holdRoute(page, /\/api\/experimental\/fs\/write\?/, { method: "POST" })
  const transfer = await page.evaluateHandle(() => {
    const data = new DataTransfer()
    data.items.add(new File(["pending upload"], "pending.txt", { type: "text/plain" }))
    return data
  })
  try {
    await page.locator('[data-component="new-session"]').dispatchEvent("drop", { dataTransfer: transfer })
    await held.arrived
    const progress = page.getByRole("progressbar", { name: "pending.txt", exact: true })
    await expect(progress).toBeVisible()
    await page.getByRole("button", { name: "Cancel upload of pending.txt" }).click()
    await expect(progress).toHaveCount(0)
    await expect(page.locator('[data-component="composer-attachments"]')).toHaveCount(0)
    await expect(editor).toHaveText("Keep this draft")
  } finally {
    held.release()
  }
})

test("keeps a narrow session composer contained when invoking a built-in", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 600 })
  const { editor } = await openSession(page, { name: "ComposerCommand", provider: NO_PROVIDER })
  const composer = page.locator('[data-component="composer"]')
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)

  await editor.fill("keep me")
  await composer.getByRole("button", { name: "Add images and files" }).click()
  await page.getByRole("menuitem", { name: "Commands" }).click()
  await page.locator('[data-suggestion-id="model.choose"]').click()

  const dialog = page.getByRole("dialog", { name: "Select model", exact: true })
  const search = dialog.getByRole("searchbox", { name: "Search models", exact: true })
  await expect(search).toBeFocused()
  await expect(editor).toHaveText("keep me")
  await page.keyboard.press("Escape")
  await expect(dialog).toBeHidden()

  await editor.fill("/model")
  await expect(page.locator('[data-suggestion-id="model.choose"]')).toHaveAttribute("data-active", "")
  await editor.press("Enter")
  await expect(search).toBeFocused()
  await expect(editor).toBeEmpty()
})

test("lists slash commands in their built-in order", async ({ page }) => {
  const { editor } = await openSession(page, {
    name: "ComposerSlash",
    provider: NO_PROVIDER,
    commands: [
      { name: "init", description: "Create AGENTS.md" },
      { name: "review", description: "Review changes" },
    ],
    // A sent message enables /undo, /compact and /fork.
    pageMessages: () => ({ items: [{ id: "msg_slash", type: "user", text: "Hello", time: { created: T0 } }] }),
  })

  await editor.fill("/")
  await expect(page.locator('[data-component="composer-suggestions"] [data-suggestion-id] bdi')).toHaveText([
    "/init",
    "/review",
    "/reasoning",
    "/intelligence",
    "/goal",
    "/new",
    "/undo",
    "/compact",
    "/fork",
    "/export",
    "/open",
    "/terminal",
    "/mcp",
    "/model",
    "/connect",
    "/reload",
    "/agent",
    "/creator-components",
    "/btw",
    "/design-review",
    "/import",
  ])
})

const followUp = "Add follow-up, / for commands, @ for context…"

for (const row of [
  { state: "an idle", copy: "Ask anything, / for commands, @ for context…" },
  { state: "a running", copy: followUp, sessionStatus: { ses_placeholder: { type: "running" } } },
  {
    state: "an idle queued",
    copy: followUp,
    inbox: [
      {
        id: "inb_placeholder",
        sessionID: "ses_placeholder",
        time: { created: T0 },
        type: "user",
        payload: { text: "Queued follow-up" },
        delivery: "queue",
      },
    ],
  },
]) {
  test(`shows the placeholder for ${row.state} session and the shell example in shell mode`, async ({ page }) => {
    const { editor } = await openSession(page, {
      name: "ComposerPlaceholder",
      sessions: [{ id: "ses_placeholder", title: "Placeholder" }],
      sessionStatus: row.sessionStatus,
      inbox: row.inbox,
    })

    const scroll = page.locator('[data-component="composer-scroll"]')
    await expect(scroll.getByText(row.copy, { exact: true })).toBeVisible()
    await editor.pressSequentially("!")
    await expect(scroll.getByText("Enter shell command… git status", { exact: true })).toBeVisible()
  })
}

test("shows thinking on hover or a non-default selection while preserving keyboard access", async ({ page }) => {
  const { editor: input } = await openSession(page, {
    name: "ComposerThinking",
    provider: provider({ id: "thinking-model", name: "Thinking Model", variants: { high: {} } }),
    sessions: [{ id: "ses_composerthinking", model: { providerID: "opencode", id: "thinking-model" } }],
  })

  const composer = page.locator('[data-component="composer"]')
  const control = composer.getByRole("button", { name: "Choose model variant" })
  const option = (name: string) => page.getByRole("menuitemradio", { name, exact: true })

  await page.mouse.move(0, 0)
  await expect(control).toHaveText("default")
  await expect(control).toHaveCSS("opacity", "0")
  await expect(control).toHaveCSS("pointer-events", "none")

  await input.hover()
  await expect(control).toHaveCSS("opacity", "1")

  // The menu keeps the control visible after the pointer leaves.
  await control.click()
  await expect(option("high")).toBeVisible()
  await page.mouse.move(0, 0)
  await expect(control).toHaveAttribute("aria-expanded", "true")
  await expect(control).toHaveCSS("opacity", "1")
  await option("high").click()

  await input.click()
  await page.mouse.move(0, 0)
  await expect(control).toHaveText("high")
  await expect(control).toHaveCSS("opacity", "1")

  await control.click()
  await option("default").click()
  await input.click()
  await page.mouse.move(0, 0)
  await expect(control).toHaveText("default")
  await expect(control).toHaveCSS("opacity", "0")

  // The single-agent fixture has only Add and Model before the thinking trigger.
  await page.keyboard.press("Tab")
  await expect(composer.getByRole("button", { name: "Add images and files" })).toBeFocused()
  await page.keyboard.press("Tab")
  await expect(composer.getByRole("button", { name: "Thinking Model" })).toBeFocused()
  await page.keyboard.press("Tab")
  await expect(control).toBeFocused()
  await expect(control).toHaveCSS("opacity", "1")
  await page.keyboard.press("Enter")
  const search = page.getByRole("searchbox", { name: "Search options" })
  await expect(search).toBeFocused()
  await search.press("ArrowDown")
  await expect(option("default")).toBeFocused()
  await expect(control).toHaveCSS("opacity", "1")
  await page.keyboard.press("Escape")
  await expect(control).toBeFocused()
  await page.keyboard.press("Tab")
  await expect(control).toHaveCSS("opacity", "0")
})

test("searches and navigates all pages of configured composer variants", async ({ page }) => {
  const variants = Object.fromEntries(
    Array.from({ length: 25 }, (_, i) => [`profile-${String(i + 1).padStart(2, "0")}`, {}]),
  )
  await openSession(page, {
    name: "VariantPages",
    provider: provider({ id: "profiles", name: "Profiles", variants }),
    sessions: [{ id: "ses_variantpages", model: { providerID: "opencode", id: "profiles", variant: "profile-01" } }],
  })
  const trigger = page.getByRole("button", { name: "Choose model variant" })
  await trigger.click()
  const picker = page.getByRole("dialog", { name: "Choose model variant" })
  const search = picker.getByRole("searchbox", { name: "Search options" })
  await expect(picker.getByRole("menuitemradio")).toHaveCount(20)
  await search.press("ArrowDown")
  await picker.getByRole("menuitemradio", { name: "default" }).press("End")
  await expect(picker.getByRole("menuitemradio", { name: "profile-25" })).toBeFocused()
  await picker.getByRole("menuitemradio", { name: "profile-25" }).press("Home")
  await expect(picker.getByRole("menuitemradio", { name: "default" })).toBeFocused()
  await search.fill("missing")
  await expect(picker.getByRole("status")).toHaveText("No matching options")
  await search.fill("profile-24")
  await expect(picker.getByRole("menuitemradio")).toHaveCount(1)
  await search.press("Enter")
  await expect(trigger).toHaveText("profile-24")
  await trigger.click()
  await expect(search).toHaveValue("")
  await expect(picker.getByRole("menuitemradio")).toHaveCount(20)
})
