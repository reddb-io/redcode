import { expect, test } from "bun:test"
import { InputRenderable } from "@opentui/core"
import { createAppFixture } from "./fixture/app"
import { directory, json } from "./fixture/tui-client"

test("/find searches an older history page and jumps there from the result", async () => {
  const session = {
    id: "ses_find_conversation",
    title: "Find fixture",
    agent: "build",
    projectID: "proj_test",
    location: { directory },
    cost: 0,
    tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
    time: { created: 0, updated: 0 },
  }
  const messages = Array.from({ length: 100 }, (_, index) => ({
    id: `message-${index}`,
    type: "user",
    text: index === 4 ? "Old message with the Unique needle" : `Message ${index}`,
    time: { created: index },
  }))
  await using setup = await createAppFixture({
    width: 90,
    height: 28,
    config: { animations: false, tabs: { mode: "off" } },
    args: { sessionID: session.id },
    fetch: (url) => {
      if (url.pathname === "/api/session") return json({ data: [session], cursor: {} })
      if (url.pathname === `/api/session/${session.id}`) return json({ data: session })
      if (url.pathname === `/api/session/${session.id}/message`)
        return url.searchParams.get("cursor") === "older"
          ? json({ data: messages.slice(0, 50).reverse(), cursor: {} })
          : json({ data: messages.slice(50).reverse(), cursor: { next: "older" } })
      if (url.pathname === `/api/session/${session.id}/inbox`) return json({ data: [] })
    },
  })
  await setup.ready
  const tail = await setup.waitForFrame((frame) => frame.includes("Message 99"))
  expect(tail).not.toContain("Old message with")
  await setup.mockInput.typeText("/find")
  await setup.waitForFrame((frame) => frame.includes("/find"), { maxPasses: 100 })
  setup.mockInput.pressEnter()
  await setup.waitForFrame((frame) => frame.includes("Search loaded messages"), { maxPasses: 100 })
  await setup.waitFor(() => setup.renderer.currentFocusedEditor instanceof InputRenderable)
  await setup.mockInput.typeText("unique needle")
  await setup.waitForFrame(
    (frame) => frame.includes("Find in conversation · 0") && frame.includes("Search older messages"),
  )
  setup.mockInput.pressKey("o", { ctrl: true })
  await setup.waitForFrame((frame) => frame.includes("Find in conversation · 1") && frame.includes("Unique needle"), {
    maxPasses: 100,
  })
  setup.mockInput.pressEnter()
  const result = await setup.waitForFrame(
    (frame) => frame.includes("Old message with") && !frame.includes("Find in conversation"),
    { maxPasses: 100 },
  )
  expect(result).not.toContain("Message 99")
}, 15_000)
