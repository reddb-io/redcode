import { readTaskAnswer, taskReview, type AnswerRef, type ReviewRow } from "@opencode/client"
import type { Plugin } from "@opencode/plugin/tui"
import { useKeyboard, useTerminalDimensions } from "@opentui/solid"
import { createEffect, createResource, createSignal, onCleanup, Show } from "solid-js"
import { DialogHeading } from "../../ui/dialog-message"
import { DialogSelect } from "../../ui/dialog-select"
import { errorMessage } from "../../util/error"

const groups = {
  current: "Current attempts",
  previous: "Superseded attempts",
  differences: "Observed disagreements",
  verification: "Parent verification",
}

export function showTaskReview(ctx: Plugin.Context, sessionID: string, taskID: string) {
  ctx.ui.dialog.show(() => <TaskReview context={ctx} sessionID={sessionID} taskID={taskID} />)
  ctx.ui.dialog.set({ size: "large" })
}

export function TaskReview(props: { context: Plugin.Context; sessionID: string; taskID: string }) {
  const ctx = props.context
  const controller = new AbortController()
  const [selected, setSelected] = createSignal<ReviewRow>()
  const [report, { refetch }] = createResource(async () => {
    try {
      return {
        data: await ctx.client.session.todo.reconcile(
          { sessionID: props.sessionID, taskID: props.taskID },
          { signal: controller.signal },
        ),
      }
    } catch (error) {
      return { error: errorMessage(error) }
    }
  })
  createEffect(() => {
    const onEvent = ctx.data.on
    if (!onEvent) return
    const sessionID = props.sessionID
    let pending: ReturnType<typeof setTimeout> | undefined
    const belongs = (id: string) => id === sessionID || (ctx.data.session.family?.(sessionID).includes(id) ?? false)
    const schedule = (id: string) => {
      if (selected() || !belongs(id) || pending) return
      pending = setTimeout(() => {
        pending = undefined
        if (!selected() && !report.loading) void refetch()
      }, 150)
    }
    const unsubs = [
      onEvent("session.tool.success", (event) => schedule(event.data.sessionID)),
      onEvent("session.tool.failed", (event) => schedule(event.data.sessionID)),
      onEvent("session.subagent.updated", (event) => schedule(event.data.sessionID)),
      onEvent("session.execution.succeeded", (event) => schedule(event.data.sessionID)),
      onEvent("session.execution.failed", (event) => schedule(event.data.sessionID)),
      onEvent("session.execution.interrupted", (event) => schedule(event.data.sessionID)),
      onEvent("session.settled", (event) => schedule(event.data.sessionID)),
    ]
    onCleanup(() => {
      if (pending) clearTimeout(pending)
      for (const unsub of unsubs) unsub()
    })
  })
  const timer = setInterval(() => {
    if (!selected() && !report.loading && ctx.data.session.status?.(props.sessionID) === "running") void refetch()
  }, 15_000)
  onCleanup(() => {
    clearInterval(timer)
    controller.abort()
  })
  const rows = () => (report()?.data ? taskReview(report()!.data!) : [])
  return (
    <Show
      when={selected()}
      fallback={
        <DialogSelect
          title={"Delegation review · " + (report()?.data?.task.title ?? props.taskID)}
          placeholder="Filter attempts and evidence"
          preserveSelection
          tall
          options={rows().map((row) => ({
            value: row.id,
            title: row.name,
            category: groups[row.group],
            footer: row.state === "passed" ? "passed · awaiting acceptance" : row.state,
            details: row.group === "differences" ? row.details : undefined,
            detailsWrap: true,
          }))}
          onSelect={(entry) => setSelected(rows().find((row) => row.id === entry.value))}
          emptyView={
            <text>
              {report()?.error ?? (report.loading ? "Loading…" : "No attempts or parent verification recorded.")}
            </text>
          }
          footer={
            <text wrapMode="word">
              {report()?.data?.external?.issue ??
                (rows().filter((r) => r.group === "current").length > 1 &&
                !rows().some((r) => r.group === "differences")
                  ? "No comparable disagreement recorded. Select a response to compare conclusions."
                  : "")}
            </text>
          }
        />
      }
    >
      {(row) => <ReviewDetail row={row()} context={ctx} back={() => setSelected(undefined)} />}
    </Show>
  )
}

export function ReviewDetail(props: { row: ReviewRow; context: Plugin.Context; back: () => void }) {
  const dimensions = useTerminalDimensions()
  const [pages, setPages] = createSignal<Array<string | undefined>>([undefined])
  let active: AbortController | undefined
  const [page, { refetch }] = createResource(
    () => (props.row.answer ? { ref: props.row.answer, cursor: pages().at(-1) } : false),
    async ({ ref, cursor }: { ref: AnswerRef; cursor?: string }) => {
      active?.abort()
      active = new AbortController()
      try {
        return { data: await readTaskAnswer(props.context.client, ref, active.signal, cursor) }
      } catch (error) {
        return { error: errorMessage(error) }
      }
    },
  )
  onCleanup(() => active?.abort())
  const next = () => {
    const cursor = page()?.data?.next
    if (!page.loading && cursor) setPages([...pages(), cursor])
  }
  const previous = () => {
    if (!page.loading && pages().length > 1) setPages(pages().slice(0, -1))
  }
  useKeyboard((key) => {
    if (key.name === "n") next()
    if (key.name === "p") previous()
    if (key.name === "b") props.back()
    if (key.name === "r" && page()?.error) void refetch()
  })
  return (
    <box paddingX={2} gap={1}>
      <DialogHeading title={props.row.name} onDismiss={() => props.context.ui.dialog.clear()} />
      <text>
        {groups[props.row.group]} · {props.row.state}
      </text>
      <Show when={page()?.data}>
        {(p) => (
          <text wrapMode="word">
            {p().source === "delivery"
              ? "Response delivered to parent"
              : p().source === "archive"
                ? "Recorded child output"
                : "Child message"}{" "}
            · {props.row.answer?.messageID}
          </text>
        )}
      </Show>
      <scrollbox focused height={Math.max(3, Math.min(28, dimensions().height - 12))}>
        <text wrapMode="word">
          {props.row.answer
            ? page.loading
              ? "Loading response…"
              : (page()?.error ?? (page()?.data?.text || "No response text was recorded."))
            : props.row.details.join("\n")}
        </text>
      </scrollbox>
      <box flexDirection="row" gap={2}>
        <text onMouseUp={props.back}>[b] Back</text>
        <Show when={pages().length > 1}>
          <text onMouseUp={previous}>[p] Previous page</text>
        </Show>
        <Show when={page()?.data?.next}>
          <text onMouseUp={next}>[n] Next page</text>
        </Show>
        <Show when={page()?.error}>
          <text onMouseUp={() => void refetch()}>[r] Retry</text>
        </Show>
      </box>
    </box>
  )
}
