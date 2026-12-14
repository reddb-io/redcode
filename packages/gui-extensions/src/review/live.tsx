import { StateEffect, StateField } from "@codemirror/state"
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view"
import type { FileEditorCheckOutput } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { Redact } from "@opencode/util/redact"
import { createSignal, For, onCleanup, Show } from "solid-js"
import { useExtension } from "../sdk"
import type Review from "./index"

type Report = FileEditorCheckOutput["data"]
export type Check = (text: string, signal: AbortSignal) => Promise<Report>

const setIssues = StateEffect.define<DecorationSet>()
const markers = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, transaction) {
    if (transaction.docChanged) return Decoration.none
    for (const effect of transaction.effects) if (effect.is(setIssues)) return effect.value
    return value
  },
  provide: (field) => EditorView.decorations.from(field),
})

export function createLiveChecks(check: Check | undefined, reveal: (line: number) => void) {
  const ctx = useExtension<typeof Review>()
  const [enabled, setEnabled] = createSignal(false)
  const [report, setReport] = createSignal<Report>()
  let request: AbortController | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  let view: EditorView | undefined
  function stop() {
    clearTimeout(timer)
    request?.abort()
    setReport(undefined)
  }
  onCleanup(stop)

  function schedule(editor: EditorView) {
    stop()
    if (!check || !enabled()) return
    const controller = new AbortController()
    request = controller
    const doc = editor.state.doc
    timer = setTimeout(async () => {
      const text = doc.toString()
      const data =
        text.length > 524288 ||
        new TextEncoder().encode(text).length > 524288 ||
        /[\0\r\uD800-\uDFFF]/u.test(text) ||
        Redact.containsSecret(text)
          ? undefined
          : await check(text, controller.signal).catch(() => undefined)
      if (controller.signal.aborted || doc !== editor.state.doc) return
      if (!data || data.status !== "ready") {
        setReport({ status: data?.status ?? "unavailable", items: [], truncated: false })
        return
      }
      const items = data.items
        .slice(0, 100)
        .filter(
          (item) =>
            Number.isSafeInteger(item.line) &&
            item.line > 0 &&
            item.line <= doc.lines &&
            !Redact.containsSecret(item.message),
        )
      const decorations = items.map((item) =>
        Decoration.line({
          class: "cm-live-" + item.severity,
          attributes: { title: item.message },
        }).range(doc.line(item.line).from),
      )
      editor.dispatch({ effects: setIssues.of(Decoration.set(decorations, true)) })
      setReport({ ...data, items })
    }, 500)
  }
  const status = () => {
    const data = report()
    if (!data) return ctx.t("live.pending")
    if (data.status === "no-server") return ctx.t("live.noServer")
    if (data.status !== "ready") return ctx.t("live.unavailable")
    if (!data.items.length) return ctx.t("live.clean")
    if (data.truncated) return ctx.t("live.limit")
    return ctx.t("live.count", { count: data.items.length })
  }
  return {
    mount(editor: EditorView) {
      view = editor
    },
    extension: [
      markers,
      EditorView.updateListener.of((update) => {
        if (update.docChanged && enabled()) schedule(update.view)
      }),
    ],
    Controls: () => (
      <Show when={check}>
        <div class="flex items-center gap-2 shrink-0 px-2 py-1 text-12-regular text-text-weak">
          <Button
            size="small"
            variant={enabled() ? "outline" : "ghost"}
            aria-pressed={enabled()}
            title={ctx.t("live.hint")}
            onClick={() => {
              if (!view) return
              setEnabled(!enabled())
              if (enabled()) schedule(view)
              else {
                stop()
                view.dispatch({ effects: setIssues.of(Decoration.none) })
              }
            }}
          >
            {ctx.t("live.toggle")}
          </Button>
          <Show when={enabled()}>
            <span role="status">{status()}</span>
          </Show>
        </div>
        <Show when={enabled() && report()?.items.length}>
          <div class="max-h-28 overflow-y-auto shrink-0 px-2" aria-label={ctx.t("live.list")} role="region">
            <For each={report()?.items}>
              {(item) => (
                <button
                  type="button"
                  class="w-full text-left block truncate py-1 text-12-regular hover:bg-surface-base-hover"
                  title={item.message}
                  onClick={() => reveal(item.line)}
                >
                  <span class="text-text-weak">
                    L{item.line} · {ctx.t(`live.${item.severity}`)} ·{" "}
                  </span>
                  {item.message}
                </button>
              )}
            </For>
          </div>
        </Show>
      </Show>
    ),
  }
}
