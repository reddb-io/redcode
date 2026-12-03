/** @jsxImportSource @opentui/solid */
import { expect, test } from "bun:test"
import { testRender } from "@opentui/solid"
import type { Plugin } from "@opencode/plugin/tui"
import { onCleanup } from "solid-js"
import { TaskReview } from "../../src/feature-plugins/sidebar/task-review"
import { ConfigProvider } from "../../src/config"
import { Keymap } from "../../src/context/keymap"
import { ThemeProvider } from "../../src/context/theme"
import { DialogProvider } from "../../src/ui/dialog"
import { ToastProvider } from "../../src/ui/toast"
import { emptyThemeSource, tmpdir } from "../fixture/fixture"
import { TestTuiContexts } from "../fixture/tui-environment"
import { createTuiResolvedConfig } from "../fixture/tui-runtime"

test("terminal task review opens the selected child with Enter and returns with b", async () => {
  await using root = await tmpdir()
  const read: string[] = []
  const ctx = {
    client: {
      session: {
        todo: {
          reconcile: async () => ({
            sessionID: "parent",
            task: { id: "task" },
            inputs: [],
              disagreements: [
                {
                  subject: "field",
                  observations: [
                    { requestID: "second", value: "name" },
                    { requestID: "sibling", value: "id" },
                  ],
                },
              ],
            external: {
              responseArchive: true,
              reports: [{ requestID: "second", childID: "child-2", status: "completed", messageID: "message-2" }],
              previousReports: [
                { requestID: "first", childID: "child-1", status: "interrupted", messageID: "message-1" },
              ],
              check: { passed: true, callID: "joint", messageID: "test-message" },
            },
          }),
        },
      },
      harness: {
        delegationResponse: async ({ requestID }: { requestID: string }) => {
          read.push(requestID)
          return { text: "Recorded output for " + requestID }
        },
      },
    },
    ui: { dialog: { clear() {} } },
  } as unknown as Plugin.Context
  function Panel() {
    onCleanup(Keymap.use().mode.push("modal"))
    return <TaskReview context={ctx} sessionID="parent" taskID="task" />
  }
  const app = await testRender(
    () => (
      <TestTuiContexts directory={root.path} paths={{ home: root.path, state: root.path, worktree: root.path }}>
        <ConfigProvider config={createTuiResolvedConfig()}>
          <Keymap.Provider>
            <ThemeProvider mode="dark" source={emptyThemeSource}>
              <ToastProvider>
                <DialogProvider>
                  <Panel />
                </DialogProvider>
              </ToastProvider>
            </ThemeProvider>
          </Keymap.Provider>
        </ConfigProvider>
      </TestTuiContexts>
    ),
    { width: 100, height: 32, kittyKeyboard: true },
  )
  try {
    app.renderer.start()
    await app.waitForFrame(() => app.captureCharFrame().includes("Superseded attempts"))
    expect(app.captureCharFrame()).toContain("interrupted")
    expect(app.captureCharFrame()).toContain("Observed disagreements")
    expect(app.captureCharFrame()).toContain("Parent verification")
    expect(read).toEqual([])
    await app.mockInput.typeText("first")
    await app.waitForFrame(() => !app.captureCharFrame().includes("Current attempts"))
    await app.mockInput.pressEnter()
    await app.waitForFrame(() => app.captureCharFrame().includes("Recorded output for first"))
    expect(read).toEqual(["first"])
    await app.mockInput.pressKey("b")
    await app.waitForFrame(() => app.captureCharFrame().includes("Current attempts"))
  } finally {
    app.renderer.destroy()
  }
}, 20_000)
