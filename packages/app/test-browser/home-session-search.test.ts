import { expect, test } from "bun:test"
import { createElement, type ComponentProps } from "react"
import { createRoot } from "react-dom/client"
import { flushSync } from "react-dom"
import { HomeSessionsNativeView } from "../src/home/sessions/view.react"

type Services = ComponentProps<typeof HomeSessionsNativeView>["services"]

test("Home keeps a selectable local match through pending and unavailable history", () => {
  const host = document.createElement("div")
  document.body.appendChild(host)
  const root = createRoot(host)
  const selected: string[] = []
  const row = {
    key: "local",
    title: "Fix scroll",
    session: { id: "local", agent: "review", metadata: { "redcode.threadGroup": "Inbox" } },
    project: { id: "demo", worktree: "/project" },
    projectName: "Example",
    location: { worktree: "project", branch: "feature/main" },
    status: () => () => {},
  }
  function render(pending: boolean) {
    const view = {
      language: { intl: "en-US", t: (key: string) => key },
      groups: [],
      searchOpen: true,
      searchLoading: pending,
      searchFailed: !pending,
      showProjectName: true,
      searchActive: row.key,
      searchResults: [row],
      searchValue: "scroll",
      searchPlaceholder: "Search",
    }
    const services = {
      snapshot: { getSnapshot: () => view, subscribe: () => () => {} },
      searchSelect: (item: typeof row) => selected.push(item.key),
    } as unknown as Services
    flushSync(() => root.render(createElement(HomeSessionsNativeView, { services })))
  }
  try {
    render(true)
    const input = host.querySelector("input")!
    input.focus()
    const option = host.querySelector<HTMLElement>('[role="option"]')!
    expect(option.id).toBe(input.getAttribute("aria-activedescendant")!)
    expect(option.getAttribute("aria-selected")).toBe("true")
    expect(option.textContent).toContain("Fix scroll")
    for (const label of ["Example", "Inbox", "feature/main", "review"]) {
      expect(option.querySelector(`[title="${label}"]`)?.textContent).toBe(label)
    }
    expect(host.textContent).toContain("Searching history")
    render(false)
    expect(document.activeElement).toBe(input)
    expect(host.textContent).toContain("Local results only")
    expect(host.querySelector('[role="option"]')).toBe(option)
    option.click()
    expect(selected).toEqual(["local"])
  } finally {
    root.unmount()
    host.remove()
  }
})
