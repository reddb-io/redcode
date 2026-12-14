import { Compartment, EditorState, Text } from "@codemirror/state"
import { history, historyField, historyKeymap, undo, redo, defaultKeymap, indentWithTab } from "@codemirror/commands"
import { drawSelection, EditorView, keymap, lineNumbers } from "@codemirror/view"
import { createMemo, createSignal, onCleanup, onMount, Show, type JSX } from "solid-js"
import { Button } from "@opencode/ui/button"
import { useExtension, type LineRange } from "../sdk"
import type Review from "./index"
import { sourceHighlight } from "./highlight"
import { createLiveChecks, type Check } from "./live"
import { createNavigation, type Navigation } from "./navigation"
import {
  inverseEdit,
  uniformEndings,
  type Snapshot,
  type SourceDocument,
  type SourceRange,
  type ReviewDraft,
} from "./source"

const theme = EditorView.theme({
  "&": { height: "100%", color: "var(--text-base)", background: "var(--surface-base)" },
  ".cm-scroller": { overflow: "auto", fontFamily: "var(--font-family-mono, monospace)" },
  ".cm-gutters": { color: "var(--text-weak)", background: "transparent", border: "none" },
  ".cm-source-keyword": { color: "var(--syntax-keyword)", fontWeight: "600" },
  ".cm-live-error": { textDecoration: "underline wavy var(--syntax-critical)" },
  ".cm-live-warning": { textDecoration: "underline wavy var(--syntax-warning)" },
  ".cm-live-info": { textDecoration: "underline wavy var(--syntax-info)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": {
    backgroundColor: "var(--surface-interactive-base)",
  },
})

function DiskPane(props: { text: string; path: string }) {
  const ctx = useExtension<typeof Review>()
  let parent: HTMLDivElement | undefined
  onMount(() => {
    const highlight = sourceHighlight(props.path)
    const view = new EditorView({
      parent,
      doc: props.text,
      extensions: [
        lineNumbers(),
        highlight.extension,
        theme,
        EditorView.lineWrapping,
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        EditorView.contentAttributes.of({ tabindex: "0", "aria-readonly": "true", "aria-label": ctx.t("source.disk") }),
      ],
    })
    const dispose = highlight.mount(view)
    onCleanup(() => {
      dispose()
      view.destroy()
    })
  })
  return (
    <div class="flex flex-col min-w-0 flex-1 border-r border-border-weak-base">
      <span class="px-2 py-1 text-12-regular text-text-weak">{ctx.t("source.disk")}</span>
      <div ref={parent} class="min-h-0 flex-1 overflow-hidden text-13-regular" />
    </div>
  )
}

export default function SourceEditor(props: {
  navigation?: Navigation
  character?: number
  path: string
  check?: Check
  standalone: boolean
  line?: number
  changed: (dirty: boolean) => void
  document: SourceDocument & { original: string; disk?: Snapshot }
  draft?: ReviewDraft
  checkpoint?: Snapshot
  keep?: (snapshot: Snapshot) => boolean
  read: () => Promise<Snapshot | undefined>
  editing: (value: boolean) => void
  saving: (value: boolean) => void
  remember: (draft?: ReviewDraft) => void
  finish: (saved: boolean) => void
  save: (original: string, text: string) => Promise<"saved" | "conflict" | "unavailable">
  comment: (range: LineRange) => void
  openIn?: JSX.Element
}) {
  const ctx = useExtension<typeof Review>()
  const [index, setIndex] = createSignal(props.document.index)
  const changes = () => props.document.changes
  const change = createMemo(() => changes()[index()])
  let view: EditorView | undefined
  let parent: HTMLDivElement | undefined
  let original = props.draft?.original ?? props.document.original
  let baseline = Text.of(
    original
      .replace(/^\uFEFF/, "")
      .replaceAll("\r\n", "\n")
      .split("\n"),
  )
  const writable = uniformEndings(original)
  const conflict = !!props.draft && props.document.disk?.original !== original
  const [disk, setDisk] = createSignal(conflict ? props.document.disk : undefined)
  const [local, setLocal] = createSignal<"none" | "kept" | "older" | "failed">(
    !props.checkpoint
      ? "none"
      : props.checkpoint.original === original && props.checkpoint.text === props.draft?.text
        ? "kept"
        : "older",
  )
  const [hasCopy, setHasCopy] = createSignal(!!props.checkpoint)
  const [editing, edit] = createSignal(!!props.draft)
  const [dirty, mark] = createSignal(!!props.draft && props.draft.text !== baseline.toString())
  const [confirm, ask] = createSignal(false)
  const [status, setStatus] = createSignal<"ready" | "saving" | "conflict" | "failed">(conflict ? "conflict" : "ready")
  const [copied, setCopied] = createSignal(false)
  const mode = new Compartment()
  const live = createLiveChecks(props.check, (line) => reveal({ start: line, end: line }))
  const busy = () => status() === "saving"
  const navigation = createNavigation({
    path: props.path,
    nav: props.navigation,
    busy,
    writable: () => writable && !disk(),
    replace(text) {
      if (!editing()) start(false)
      if (!view || !editing()) return
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } })
    },
  })
  let disposed = false
  let finished = false

  function settings() {
    const readonly = !editing() || busy()

    return [
      disk() ? EditorView.lineWrapping : [],
      EditorState.readOnly.of(readonly),
      EditorView.editable.of(!readonly),
      EditorView.contentAttributes.of({
        tabindex: "0",
        "aria-label": ctx.t("source.editor"),
        "aria-readonly": String(readonly),
      }),
    ]
  }

  function start(revert: boolean) {
    if (!view || !writable || editing()) return
    props.editing(true)
    edit(true)
    view.dispatch({ effects: mode.reconfigure(settings()) })
    const range = change()
    const inverse = revert && range && inverseEdit(props.document.text, range)

    if (inverse) view.dispatch({ changes: inverse, scrollIntoView: true })
    view.focus()
  }

  function finish(saved: boolean) {
    finished = true
    props.finish(saved)
  }

  function keep() {
    if (!view || busy() || !props.keep || !dirty()) return
    if (!props.keep({ original, text: view.state.doc.toString() })) return setLocal("failed")
    setHasCopy(true)
    setLocal("kept")
  }

  function useDisk() {
    const current = disk()
    if (!current || !view || busy() || !uniformEndings(current.original)) return
    original = current.original
    baseline = Text.of(current.text.split("\n"))
    mark(!view.state.doc.eq(baseline))
    props.changed(dirty() || hasCopy())
    if (hasCopy()) setLocal("older")
    setDisk(undefined)
    setStatus("ready")
    view.dispatch({ effects: mode.reconfigure(settings()) })
    view.focus()
  }

  async function save() {
    if (!view || !editing() || busy() || confirm() || !dirty() || status() === "conflict") return
    const text = view.state.doc.toString()
    if (/[\uD800-\uDFFF]/u.test(text)) {
      setStatus("failed")
      return
    }
    ask(false)
    setStatus("saving")
    props.saving(true)
    view.dispatch({ effects: mode.reconfigure(settings()) })
    const result = await props.save(original, text).catch(() => "unavailable")

    if (disposed || ctx.signal.aborted) return
    if (result === "conflict") {
      const comparison = await props.read().catch(() => undefined)
      if (disposed || ctx.signal.aborted) return
      setDisk(comparison)
    }
    props.saving(false)
    if (result === "saved") return finish(true)
    setStatus(result === "conflict" ? "conflict" : "failed")
    view.dispatch({ effects: mode.reconfigure(settings()) })
  }

  function copy() {
    if (!view) return
    const text = view.state.doc
    function select() {
      if (disposed || view?.state.doc !== text) return
      view.focus()
      view.dispatch({ selection: { anchor: 0, head: text.length } })
    }
    if (!navigator.clipboard) return select()
    void navigator.clipboard.writeText(text.toString()).then(() => {
      if (!disposed && view?.state.doc === text) setCopied(true)
    }, select)
  }

  function reveal(range: SourceRange) {
    if (!view) return
    const anchor = view.state.doc.line(range.start).from
    const head = view.state.doc.line(range.end).to

    view.dispatch({ selection: { anchor, head }, effects: EditorView.scrollIntoView(anchor, { y: "center" }) })
    view.focus()
  }

  function move(delta: number) {
    const next = (index() + changes().length + delta) % changes().length

    setIndex(next)
    reveal(changes()[next])
  }

  onMount(() => {
    const highlight = sourceHighlight(props.path)
    view = new EditorView({
      parent,
      doc: props.draft?.staged ? baseline : (props.draft?.text ?? props.document.text),
      extensions: [
        lineNumbers(),
        drawSelection(),
        highlight.extension,
        live.extension,
        navigation.extension,
        mode.of(settings()),
        history(),
        props.draft?.history ? historyField.init(() => props.draft?.history) : [],
        keymap.of([
          {
            key: "Mod-s",
            run: () => {
              void save()
              return true
            },
          },
          ...historyKeymap,
          ...defaultKeymap,
          indentWithTab,
        ]),
        EditorState.changeFilter.of(() => editing() && !busy()),
        EditorView.updateListener.of((update) => {
          if (!update.docChanged) return
          mark(!update.state.doc.eq(baseline))
          props.changed(dirty() || hasCopy())
          if (hasCopy()) setLocal("older")
          ask(false)
          setCopied(false)
        }),
        theme,
      ],
    })
    const dispose = highlight.mount(view)
    live.mount(view)
    navigation.mount(view)
    // Secondary tabs are lazy. Record their pending rename as one native undo step on first open.
    if (props.draft?.staged) {
      view.dispatch({ changes: { from: 0, to: baseline.length, insert: props.draft.text } })
    }
    const initial = change()

    const line = props.line
    if (line && Number.isSafeInteger(line) && line >= 1 && line <= view.state.doc.lines) {
      if (props.character === undefined) reveal({ start: line, end: line })
      else {
        const row = view.state.doc.line(line)
        const anchor = row.from + Math.min(row.length, props.character)
        view.dispatch({ selection: { anchor }, effects: EditorView.scrollIntoView(anchor, { y: "center" }) })
        view.focus()
      }
    } else if (initial && !editing()) reveal(initial)
    onCleanup(() => {
      disposed = true
      dispose()
      if (!finished && view && editing()) {
        props.remember(
          dirty() || hasCopy()
            ? {
                original,
                text: view.state.doc.toString(),
                history: view.state.field(historyField),
              }
            : undefined,
        )
      }
      view?.destroy()
    })
  })

  return (
    <>
      <div class="flex flex-wrap gap-1 items-center px-2 py-1 border-b border-border-weak-base text-12-regular text-text-weak">
        <Show
          when={!editing()}
          fallback={
            <Show
              when={!confirm()}
              fallback={
                <>
                  <Button variant="danger" size="small" onClick={() => finish(false)}>
                    {ctx.t("source.confirm")}
                  </Button>
                  <Button variant="ghost" size="small" onClick={() => ask(false)}>
                    {ctx.t("source.cancel")}
                  </Button>
                </>
              }
            >
              <Button
                variant="outline"
                size="small"
                disabled={!dirty() || busy() || status() === "conflict"}
                onClick={() => void save()}
              >
                {ctx.t(busy() ? "source.saving" : "source.save")}
              </Button>
              <Button variant="ghost" size="small" disabled={busy()} onClick={() => view && undo(view)}>
                {ctx.t("source.undo")}
              </Button>
              <Button variant="ghost" size="small" disabled={busy()} onClick={() => view && redo(view)}>
                {ctx.t("source.redo")}
              </Button>
              <Show when={props.keep}>
                <Button
                  size="small"
                  variant="ghost"
                  title={ctx.t("source.keepHint")}
                  disabled={!dirty() || busy() || local() === "kept"}
                  onClick={keep}
                >
                  {ctx.t(local() === "kept" ? "source.kept" : "source.keep")}
                </Button>
              </Show>
              <Show when={disk()}>
                {(version) => (
                  <Button
                    size="small"
                    variant="outline"
                    disabled={busy() || !uniformEndings(version().original)}
                    onClick={useDisk}
                  >
                    {ctx.t("source.useBase")}
                  </Button>
                )}
              </Show>
              <Button
                variant="ghost"
                size="small"
                disabled={busy()}
                onClick={() => (dirty() || hasCopy() ? ask(true) : finish(false))}
              >
                {ctx.t(dirty() || hasCopy() ? "source.discard" : "source.done")}
              </Button>
            </Show>
          }
        >
          <Show
            when={change()}
            fallback={
              <Show when={!props.standalone}>
                <span>{ctx.t("source.unverified")}</span>
              </Show>
            }
          >
            {(range) => (
              <>
                <Button
                  size="small"
                  variant="ghost"
                  disabled={changes().length < 2}
                  aria-label={ctx.t("source.previous")}
                  icon="outline-arrow-left"
                  onClick={() => move(-1)}
                />
                <span aria-live="polite">
                  {index() + 1} / {changes().length} · L{range().start}
                  {range().end === range().start ? "" : `–${range().end}`}
                </span>
                <Button
                  size="small"
                  variant="ghost"
                  disabled={changes().length < 2}
                  aria-label={ctx.t("source.next")}
                  icon="outline-arrow-right"
                  onClick={() => move(1)}
                />
                <Button
                  size="small"
                  variant="ghost"
                  onClick={() => props.comment({ start: range().start, end: range().end, side: "additions" })}
                >
                  {ctx.t("source.comment")}
                </Button>
                <Show when={writable && range().before}>
                  <Button size="small" variant="ghost" onClick={() => start(true)}>
                    {ctx.t("source.revert")}
                  </Button>
                </Show>
              </>
            )}
          </Show>
          <Show when={writable}>
            <Button size="small" variant="outline" onClick={() => start(false)}>
              {ctx.t("source.edit")}
            </Button>
          </Show>
          <div class="ml-auto">{props.openIn}</div>
        </Show>
      </div>
      <navigation.Controls />
      <live.Controls />
      <Show when={editing() && !busy() && (dirty() || hasCopy() || status() !== "ready")}>
        <div role="status" class="flex gap-1 items-center px-2 py-1 text-12-regular text-text-weak">
          <span class="flex-1">
            {ctx.t(
              status() === "conflict"
                ? disk()
                  ? "source.conflict"
                  : "source.noComparison"
                : status() === "failed"
                  ? "source.failed"
                  : "source.local",
            )}
            <Show when={local() !== "none"}>
              <span class="block">
                {ctx.t(
                  local() === "kept"
                    ? "source.currentCopy"
                    : local() === "older"
                      ? "source.olderCopy"
                      : "source.keepFailed",
                )}
              </span>
            </Show>
          </span>
          <Button variant="ghost" size="small" onClick={copy}>
            {ctx.t(copied() ? "source.copied" : "source.copy")}
          </Button>
        </div>
      </Show>
      <Show when={props.line}>
        <div class="px-2 py-1 text-12-regular text-text-weak">
          {ctx.t("editor.savedLine", { line: props.line ?? 1 })}
          <Show when={dirty()}> · {ctx.t("editor.shifted")}</Show>
        </div>
      </Show>
      <div class="flex min-h-0 flex-1 overflow-hidden">
        <Show when={disk()} keyed>
          {(version) => <DiskPane text={version.text} path={props.path} />}
        </Show>
        <div class="flex flex-col min-w-0 flex-1">
          <Show when={disk()}>
            <span class="px-2 py-1 text-12-regular text-text-weak">{ctx.t("source.yours")}</span>
          </Show>
          <div ref={parent} class="min-h-0 flex-1 overflow-hidden text-13-regular" />
        </div>
      </div>
    </>
  )
}
