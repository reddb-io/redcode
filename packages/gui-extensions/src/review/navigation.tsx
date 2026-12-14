import type { FileEditorNavigateInput, FileEditorNavigateOutput } from "@opencode/client/promise"
import type { Text } from "@codemirror/state"
import { EditorView, hoverTooltip } from "@codemirror/view"
import { Button } from "@opencode/ui/button"
import { TextField } from "@opencode/ui/text-field"
import { Redact } from "@opencode/util/redact"
import { createSignal, For, onCleanup, Show } from "solid-js"
import { useExtension } from "../sdk"
import type Review from "./index"
import type { At, navigationHistory } from "./navigation-history"
import { sourcePath } from "./source"

type Result = FileEditorNavigateOutput["data"]
type Operation = FileEditorNavigateInput["operation"]
export type Navigation = {
  history: ReturnType<typeof navigationHistory>
  request: (input: FileEditorNavigateInput, signal: AbortSignal) => Promise<Result>
  stage: (edits: Result["edits"]) => boolean
}

function position(path: string, doc: Text, offset: number): At {
  const line = doc.lineAt(offset)
  return { path, line: line.number, character: offset - line.from }
}

function snapshot(doc: Text) {
  if (doc.length > 524288) return
  const text = doc.toString()
  if (
    new TextEncoder().encode(text).length > 524288 ||
    /[\0\r\uD800-\uDFFF]/u.test(text) ||
    Redact.containsSecret(text)
  )
    return
  return text
}

export function createNavigation(options: {
  path: string
  nav?: Navigation
  busy: () => boolean
  writable: () => boolean
  replace: (text: string) => void
}) {
  const ctx = useExtension<typeof Review>()
  const nav = options.nav
  const [mode, setMode] = createSignal<Operation>()
  const [name, setName] = createSignal("")
  const [report, setReport] = createSignal<Result>()
  const [message, setMessage] = createSignal("")
  const [pending, setPending] = createSignal(false)
  let view: EditorView | undefined
  let target: At | undefined
  let request: AbortController | undefined
  let hover: AbortController | undefined
  let preview: Text | undefined
  function clear() {
    request?.abort()
    hover?.abort()
    setPending(false)
    setMessage("")
    setMode(undefined)
    setReport(undefined)
    preview = undefined
    target = undefined
  }
  onCleanup(clear)
  function here() {
    if (!view) return
    const { doc, selection } = view.state
    return position(options.path, doc, selection.main.from)
  }
  function move(forward: boolean) {
    const point = here()
    if (point && !options.busy()) nav?.history.move(point, forward)
  }
  function visit(item: At) {
    if (!target || options.busy() || sourcePath(item.path) !== item.path || Redact.containsSecret(item.path)) return
    nav?.history.visit(target, { path: item.path, line: item.line, character: item.character })
  }
  function rename() {
    if (!view || !options.writable() || options.busy()) return
    const start = here()
    const word = view.state.wordAt(view.state.selection.main.from)
    clear()
    target = start
    setName(word ? view.state.sliceDoc(word.from, word.to) : "")
    setMode("rename")
  }
  async function run(operation: Operation) {
    if (!nav || !view || options.busy()) return
    const at = operation === "rename" ? target : here()
    if (!at) return
    const doc = view.state.doc
    const text = snapshot(doc)
    clear()
    target = at
    setMode(operation)
    if (text === undefined) return setMessage(ctx.t("nav.error"))
    const token = new AbortController()
    request = token
    setPending(true)
    const data = await nav
      .request({ ...at, text, operation, ...(operation === "rename" ? { name: name().trim() } : {}) }, token.signal)
      .catch(() => undefined)
    if (token.signal.aborted || doc !== view.state.doc) return
    setPending(false)
    if (data?.status === "no-server") return setMessage(ctx.t("live.noServer"))
    if (data?.status === "unsupported") return setMessage(ctx.t("nav.unsupported"))
    if (data?.status !== "ready") return setMessage(ctx.t("nav.error"))
    if (operation === "definition" && data.items.length === 1) return visit(data.items[0])
    if (operation === "rename") preview = doc
    setReport(data)
    if (!data.items.length && !data.edits.length && !data.hover) setMessage(ctx.t("nav.empty"))
  }
  function apply() {
    const edits = report()?.edits
    if (!view || !nav || !edits?.length || view.state.doc !== preview || options.busy()) return
    const active = edits.find((edit) => edit.path === options.path)
    if ((active && active.original !== preview.toString()) || !nav.stage(edits))
      return setMessage(ctx.t("nav.conflict"))
    clear()
    if (active) options.replace(active.text)
    view.focus()
  }
  const toolbar = () => (
    <Show when={nav}>
      <div class="flex items-center flex-wrap gap-1 px-2 py-1 shrink-0">
        <Button
          variant="ghost"
          size="small"
          icon="outline-arrow-left"
          aria-label={ctx.t("nav.back")}
          title={ctx.t("nav.back")}
          disabled={options.busy() || !nav?.history.previous()}
          onClick={() => move(false)}
        />
        <Button
          variant="ghost"
          size="small"
          icon="outline-arrow-right"
          aria-label={ctx.t("nav.forward")}
          title={ctx.t("nav.forward")}
          disabled={options.busy() || !nav?.history.next()}
          onClick={() => move(true)}
        />
        <Button
          variant="ghost"
          size="small"
          title="F12"
          disabled={options.busy()}
          onClick={() => void run("definition")}
        >
          {ctx.t("nav.definition")}
        </Button>
        <Button
          variant="ghost"
          size="small"
          title="Shift+F12"
          disabled={options.busy()}
          onClick={() => void run("references")}
        >
          {ctx.t("nav.references")}
        </Button>
        <Button
          variant="ghost"
          size="small"
          title="F2"
          disabled={options.busy() || !options.writable()}
          onClick={rename}
        >
          {ctx.t("nav.rename")}
        </Button>
        <Button variant="ghost" size="small" disabled={options.busy()} onClick={() => void run("hover")}>
          {ctx.t("nav.info")}
        </Button>
      </div>
      <Show when={mode()}>
        <div
          class="px-2 pb-1 text-12-regular text-text-weak shrink-0"
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation()
              clear()
              view?.focus()
            }
          }}
        >
          <div class="flex items-center gap-1">
            <Show
              when={mode() === "rename" && !report()?.edits.length}
              fallback={
                <span class="flex-1">
                  {ctx.t(
                    mode() === "rename"
                      ? "nav.preview"
                      : mode() === "hover"
                        ? "nav.info"
                        : mode() === "references"
                          ? "nav.references"
                          : "nav.definition",
                  )}
                </span>
              }
            >
              <form
                class="flex min-w-0 flex-1 items-center gap-1"
                onSubmit={(event) => {
                  event.preventDefault()
                  if (!pending() && name().trim()) void run("rename")
                }}
              >
                <TextField
                  class="min-w-0 flex-1"
                  label={ctx.t("nav.newName")}
                  hideLabel
                  value={name()}
                  onChange={setName}
                  disabled={pending()}
                  ref={(el: HTMLInputElement) =>
                    queueMicrotask(() => {
                      el.focus()
                      el.select()
                    })
                  }
                />
                <Button size="small" variant="outline" type="submit" disabled={!name().trim() || pending()}>
                  {ctx.t("nav.preview")}
                </Button>
              </form>
            </Show>
            <Show when={report()?.edits.length}>
              <Button size="small" variant="outline" disabled={options.busy()} onClick={apply}>
                {ctx.t("nav.apply")}
              </Button>
            </Show>
            <Button
              size="small"
              variant="ghost"
              icon="close"
              aria-label={ctx.t("nav.close")}
              onClick={() => {
                clear()
                view?.focus()
              }}
            />
          </div>
          <Show when={message() || pending() || report()?.truncated}>
            <span role="status">{pending() ? ctx.t("nav.loading") : message() || ctx.t("editor.limit")}</span>
          </Show>
          <div class="max-h-36 overflow-y-auto">
            <Show when={report()?.hover}>
              <div class="whitespace-pre-wrap break-words font-mono">{report()?.hover}</div>
            </Show>
            <For each={report()?.items}>
              {(item) => (
                <Button size="small" variant="ghost" class="w-full justify-start" onClick={() => visit(item)}>
                  <span class="truncate">
                    {item.path}:{item.line}:{item.character + 1} · {item.label}
                  </span>
                </Button>
              )}
            </For>
            <For each={report()?.edits}>
              {(edit) => (
                <div class="truncate" title={edit.path}>
                  {edit.path} · {edit.count} → {name()}
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>
    </Show>
  )
  return {
    mount(editor: EditorView) {
      view = editor
    },
    Controls: toolbar,
    extension: !nav
      ? []
      : [
          EditorView.contentAttributes.of({ "aria-keyshortcuts": "F2 F12 Shift+F12 Alt+ArrowLeft Alt+ArrowRight" }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) clear()
          }),
          EditorView.domEventHandlers({
            keydown(event) {
              if (event.isComposing) return false
              if (event.key === "F12") void run(event.shiftKey ? "references" : "definition")
              else if (event.key === "F2") rename()
              else if (event.altKey && (event.key === "ArrowLeft" || event.key === "ArrowRight"))
                move(event.key === "ArrowRight")
              else if (event.key === "Escape" && mode()) clear()
              else return false
              event.preventDefault()
              event.stopPropagation()
              return true
            },
          }),
          hoverTooltip(
            async (editor, pos) => {
              const doc = editor.state.doc
              const word = editor.state.wordAt(pos)
              if (!word || options.busy() || mode()) return null
              const text = snapshot(doc)
              if (text === undefined) return null
              hover?.abort()
              const token = new AbortController()
              hover = token
              const data = await nav
                .request({ ...position(options.path, doc, pos), text, operation: "hover" }, token.signal)
                .catch(() => undefined)
              if (token.signal.aborted || editor.state.doc !== doc || !data?.hover || Redact.containsSecret(data.hover))
                return null
              const value = data.hover
              return {
                pos: word.from,
                end: word.to,
                above: true,
                create() {
                  const dom = document.createElement("div")
                  dom.className =
                    "max-w-sm max-h-48 overflow-auto p-2 whitespace-pre-wrap break-words bg-surface-base text-text-strong font-mono text-12-regular"
                  dom.textContent = value
                  return { dom }
                },
              }
            },
            { hoverTime: 450, hideOnChange: true },
          ),
        ],
  }
}
