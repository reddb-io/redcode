import { _electron, expect, test, type ElectronApplication, type Page } from "@playwright/test"
import { createRequire } from "node:module"
import { resolve } from "node:path"
import { writeFile } from "node:fs/promises"
import { setTimeout as sampleFor } from "node:timers/promises"
import type { SessionMessageInfo } from "@opencode/client/promise"
import { fixture, installStressSessionTabs, mockStressTimeline } from "../../utils/session-fixture"
import { sessionHref } from "../../utils/app"
import { measureSessionSwitch } from "../timeline/session-tab-switch-probe"

test.skip(process.env.REDCODE_MULTITAB !== "1" || process.platform !== "win32", "Manual Windows Electron benchmark")

const interval = 125
const samples = 40
const agents = 4
const minimumAgeMs = 25_000
const ids = (i: number) => ({ session: "ses_scale_" + i, user: "msg_user_" + i, reply: "msg_reply_" + i })

function history(i: number): SessionMessageInfo[] {
  const { user, reply } = ids(i)
  return [
    { type: "user", id: user, time: { created: 1700000000000 }, text: "Review workspace " + i },
    {
      type: "assistant",
      id: reply,
      agent: "build",
      time: { created: 1700000001000, completed: 1700000003000 },
      model: { id: "claude-opus-4-6", providerID: "opencode" },
      tokens: { input: 100, output: 20, reasoning: 0, cache: { read: 0, write: 0 } },
      cost: 0.01,
      finish: "stop",
      content: [{ type: "text", text: "Workspace " + i + " ready" }],
    },
  ]
}

async function snapshot(app: ElectronApplication) {
  return app.evaluate(({ app }) => ({
    time: performance.now(),
    version: process.versions.electron,
    paints: (app as typeof app & { benchmarkPaints: number }).benchmarkPaints,
    processes: app.getAppMetrics().map(({ pid, type, cpu, memory }) => ({
      pid,
      type,
      seconds: cpu.cumulativeCPUUsage,
      privateKB: memory.privateBytes,
      residentKB: memory.workingSetSize,
    })),
  }))
}

type Snapshot = Awaited<ReturnType<typeof snapshot>>

function metrics(before: Snapshot, after: Snapshot) {
  const elapsedMs = after.time - before.time
  const totals = after.processes.reduce(
    (total, current) => {
      const previous = before.processes.find((p) => p.pid === current.pid)
      if (current.seconds == null || current.privateKB == null) throw new Error("Missing Windows process counters")
      total.cpuMs += 1000 * (current.seconds - (previous?.seconds ?? 0))
      total.privateMiB += current.privateKB / 1024
      total.residentMiB += current.residentKB / 1024
      return total
    },
    { cpuMs: 0, privateMiB: 0, residentMiB: 0 },
  )
  return { ...totals, elapsedMs, cores: totals.cpuMs / elapsedMs, paints: after.paints - before.paints, before, after }
}

async function switchTab(page: Page, from: number, to: number) {
  const href = sessionHref(ids(to).session)
  const result = await measureSessionSwitch(page, {
    destinationIDs: [ids(to).user, ids(to).reply],
    sourceIDs: [ids(from).user, ids(from).reply],
    lastID: ids(to).user,
    requiredPartID: ids(to).reply + ":text:0",
    requireBottomAnchor: false,
    href,
    switch: () => page.locator(`[data-slot="titlebar-tabs"] a[href="${href}"]`).click(),
  })
  expect(result.firstCorrectObservedMs).not.toBeNull()
  expect(result.stableObservedMs).not.toBeNull()
  expect(result.wrongDestinationSamples).toBe(0)
  return result
}

async function stream(page: Page, server: string) {
  return page.evaluate(
    async ({ server, sessions, interval, samples, directory }) => {
      type Transport = { __mockServerStreams?: Record<string, { push: (payload: unknown[]) => void }> }
      const transport = (window as Window & Transport).__mockServerStreams?.[server]
      if (!transport) throw new Error("Missing mock SSE stream")
      let sequence = 0
      const event = (type: string, id: string, data: Record<string, unknown> = {}) => ({
        type,
        id: "evt_scale_" + ++sequence,
        created: Date.now(),
        location: { directory },
        data: { sessionID: id, ...data },
      })
      const sent: number[] = []
      const visible: { index: number; latency: number }[] = []
      const timeline = document.querySelector(".scroll-view__viewport:has([data-timeline-row])")
      if (!timeline) throw new Error("Missing visible timeline")
      const complete = Promise.withResolvers<void>()
      const observer = new MutationObserver(() => {
        const value = timeline.querySelector('[data-timeline-part-id="msg_live_0:text:0"]')?.textContent
        const found = value?.match(/tick(\d+)\s*$/)
        if (!found) return
        const index = Number(found[1])
        if (visible.at(-1)?.index !== index) visible.push({ index, latency: performance.now() - sent[index]! })
        if (index === samples - 1) complete.resolve()
      })
      observer.observe(timeline, { subtree: true, childList: true, characterData: true })
      transport.push(
        sessions.flatMap((id, i) => {
          const assistantMessageID = "msg_live_" + i
          return [
            event("session.execution.started", id),
            event("session.step.started", id, {
              assistantMessageID,
              agent: "build",
              started: Date.now(),
              model: { id: "claude-opus-4-6", providerID: "opencode" },
            }),
            event("session.text.started", id, { assistantMessageID, ordinal: 0 }),
          ]
        }),
      )
      // Pace the workload itself. Completion is determined by the visible final marker below.
      await new Promise<void>((resolve) => {
        const timer = setInterval(() => {
          const tick = sent.length
          sent.push(performance.now())
          transport.push(
            sessions.map((id, i) =>
              event("session.text.delta", id, {
                assistantMessageID: "msg_live_" + i,
                ordinal: 0,
                delta: " tick" + tick,
              }),
            ),
          )
          if (sent.length === samples) {
            clearInterval(timer)
            resolve()
          }
        }, interval)
      })
      await complete.promise
      observer.disconnect()
      return { sent, visible }
    },
    {
      server,
      sessions: Array.from({ length: agents }, (_, i) => ids(i).session),
      interval,
      samples,
      directory: fixture.directory,
    },
  )
}

for (const count of [8, 200]) {
  test(`Electron · ${count} open sessions`, async ({ baseURL }, info) => {
    test.setTimeout(210_000)
    const executablePath = createRequire(resolve("../desktop/package.json"))("electron") as string
    const app = await _electron.launch({
      executablePath,
      args: ["--user-data-dir=" + info.outputPath("profile"), resolve("e2e/performance/multi-session/main.cjs")],
      timeout: 90_000,
    })
    try {
      const page = await app.firstWindow()
      const sessions = Array.from({ length: count }, (_, i) => ({
        ...fixture.sessions[0]!,
        id: ids(i).session,
        title: "Workspace " + i,
        slug: "workspace-" + i,
      }))
      const calls: Record<string, number> = {}
      const inboxes = new Set<string>()
      page.on("requestfinished", (req) => {
        const match = new URL(req.url()).pathname.match(/^\/api\/session\/(ses_scale_\d+)\/inbox$/)
        if (match) inboxes.add(match[1]!)
      })
      page.on("request", (req) => {
        const path = new URL(req.url()).pathname
        if (!path.startsWith("/api/")) return
        const key = path.replace(/ses_scale_\d+/, ":session")
        calls[key] = (calls[key] ?? 0) + 1
      })
      const mock = await mockStressTimeline(page, {
        sessions,
        pageMessages: (id) => ({ items: history(Number(id.split("_").at(-1))) }),
      })
      await installStressSessionTabs(page, { sessionIDs: sessions.map((item) => item.id) })
      const start = await snapshot(app)
      await page.goto(new URL(sessionHref(ids(0).session), baseURL).href)
      const tabs = page.locator("[data-titlebar-tab-slot]")
      await expect(tabs).toHaveCount(count, { timeout: 90_000 })
      await expect(page.locator('[data-timeline-part-id="msg_reply_0:text:0"]')).toContainText("Workspace 0 ready")
      const ready = await snapshot(app)
      console.log("OPEN", count, ready.version, ready.paints)
      const visibleTabs = await tabs.evaluateAll(
        (tabs) =>
          tabs.filter((tab) => {
            const rect = tab.getBoundingClientRect()
            const parent = tab.closest('[data-slot="titlebar-tabs"]')!.getBoundingClientRect()
            return rect.left < parent.right && rect.right > parent.left && rect.width > 0
          }).length,
      )
      // The last timer can fire well before its requests finish on a full tab strip.
      await expect.poll(() => inboxes.size, { timeout: 120_000 }).toBe(count)
      const settled = await snapshot(app)
      const startupCalls = { ...calls }
      const cold = await switchTab(page, 0, 1)
      console.log("COLD", count, cold.firstCorrectObservedMs)
      const warm = []
      for (const [from, to] of [
        [1, 0],
        [0, 1],
        [1, 0],
      ] as const)
        warm.push(await switchTab(page, from, to))
      await page.mouse.move(1, 800)
      // A small workspace finishes switching while Electron is still doing startup work.
      // Give both sizes the same minimum age without selecting for low CPU readings.
      const switched = await snapshot(app)
      const remaining = minimumAgeMs - (switched.time - start.time)
      if (remaining > 0) await sampleFor(remaining)
      const cdp = await page.context().newCDPSession(page)
      await cdp.send("Performance.enable")
      const layout = async () =>
        Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map(({ name, value }) => [name, value]))
      const idleLayout = await layout()
      const quietStart = await snapshot(app)
      await sampleFor(interval * samples)
      const quietEnd = await snapshot(app)
      const busyLayout = await layout()
      const busyStart = await snapshot(app)
      const updates = await stream(page, mock.server)
      await expect(page.locator('[data-timeline-part-id="msg_live_0:text:0"]')).toContainText(
        Array.from({ length: samples }, (_, i) => "tick" + i).join(" "),
      )
      const busyEnd = await snapshot(app)
      const endLayout = await layout()
      await expect(tabs.locator('[data-component="session-progress-indicator-v2"]')).toHaveCount(agents)
      expect(updates.visible.length).toBeGreaterThan(0)
      expect(busyEnd.paints).toBeGreaterThan(busyStart.paints)
      const result = {
        count,
        visibleTabs,
        agents,
        interval,
        samples,
        startupCalls,
        calls,
        opening: metrics(start, ready),
        sync: metrics(ready, settled),
        warmup: metrics(switched, quietStart),
        idle: metrics(quietStart, quietEnd),
        streaming: metrics(busyStart, busyEnd),
        idleLayout,
        busyLayout,
        endLayout,
        cold,
        warm,
        updates,
      }
      await writeFile(info.outputPath("multi-session.json"), JSON.stringify(result, null, 2))
      console.log("MULTI_SESSION", count, result.idle.cores, result.streaming.cores, result.streaming.privateMiB)
    } finally {
      await app.close()
    }
  })
}
