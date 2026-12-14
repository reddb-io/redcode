import { createMemo, createSignal, For, onMount, Show } from "solid-js"
import type { FileEditorSearchInput } from "@opencode/client/promise"
import { Redact } from "@opencode/util/redact"
import { Button } from "@opencode/ui/button"
import { createLatest, useExtension, type MountedSession } from "../sdk"
import type Review from "./index"
import { sourcePath } from "./source"

export type EditorTab = { path: string; dirty: boolean }
export type EditorTarget = { path: string; line?: number; character?: number }

type Mode = FileEditorSearchInput["kind"]
const modes = ["files", "text", "symbols", "outline", "problems"] as const
const documentMode = (mode: Mode) => mode === "outline" || mode === "problems"

export function EditorTools(props: {
  tabs: EditorTab[]
  session: MountedSession
  root: string
  active?: string
  busy: boolean
  activate: (path: string) => void
  close: (path: string) => void
  jump: (target: EditorTarget) => void
}) {
  const ctx = useExtension<typeof Review>()
  const [expanded, expand] = createSignal(false)
  const basename = (path: string) => path.split("/").at(-1)
  const labels = createMemo(() => {
    const counts = new Map<string, number>()
    for (const tab of props.tabs) {
      const name = basename(tab.path) ?? tab.path
      counts.set(name, (counts.get(name) ?? 0) + 1)
    }
    return props.tabs.map((tab) => {
      const name = basename(tab.path) ?? tab.path
      return { ...tab, name: counts.get(name) === 1 ? name : tab.path }
    })
  })
  return (
    <div class="shrink-0 min-w-0 border-b border-border-weak-base">
      <div class="flex items-center gap-1 overflow-x-auto px-2 py-1">
        <Button
          size="small"
          variant="outline"
          class="shrink-0"
          disabled={props.busy}
          onClick={() => expand(!expanded())}
        >
          {ctx.t(expanded() ? "editor.close" : "editor.open")}
        </Button>
        <For each={labels()}>
          {(tab) => (
            <div class="flex items-center shrink-0" data-editor-tab={tab.path} data-dirty={String(tab.dirty)}>
              <Button
                size="small"
                variant={props.active === tab.path ? "outline" : "ghost"}
                title={tab.path}
                aria-pressed={props.active === tab.path}
                disabled={props.busy}
                onClick={() => {
                  expand(false)
                  props.activate(tab.path)
                }}
              >
                <Show when={tab.dirty}>
                  <span aria-hidden="true" class="text-text-interactive-base">
                    ●{" "}
                  </span>
                </Show>
                <span class="max-w-48 truncate">{tab.name}</span>
              </Button>
              <Button
                variant="ghost"
                size="small"
                icon="close"
                disabled={props.busy || tab.dirty}
                title={tab.dirty ? ctx.t("editor.unsaved") : ctx.t("editor.closeTab", { file: tab.name })}
                aria-label={ctx.t("editor.closeTab", { file: tab.name })}
                onClick={() => props.close(tab.path)}
              />
            </div>
          )}
        </For>
      </div>
      <Show when={expanded()}>
        <WorkspaceSearch
          session={props.session}
          root={props.root}
          file={props.active}
          busy={props.busy}
          close={() => expand(false)}
          jump={(target) => {
            expand(false)
            props.jump(target)
          }}
        />
      </Show>
    </div>
  )
}

function WorkspaceSearch(props: {
  session: MountedSession
  root: string
  file?: string
  busy: boolean
  close: () => void
  jump: (target: EditorTarget) => void
}) {
  const ctx = useExtension<typeof Review>()
  const [kind, choose] = createSignal<Mode>("files")
  const [query, setQuery] = createSignal("")
  const [request, submit] = createSignal<{ id: symbol; input: FileEditorSearchInput; file?: string }>()
  const live = () => {
    const target = request()
    if (target && target.file === props.file && target.input.location?.directory === props.root) return target
  }
  const search = createLatest(live, async (target, signal) => {
    const response = await props.session.server.client.file.editorSearch(target.input, { signal })
    if (signal.aborted) return
    return { id: target.id, data: response.data }
  })
  const response = () => (search.latest?.id === live()?.id ? search.latest?.data : undefined)
  const items = createMemo(() =>
    (response()?.items ?? [])
      .slice(0, 100)
      .filter(
        (hit) =>
          sourcePath(hit.path) === hit.path &&
          !Redact.containsSecret(hit.path) &&
          !Redact.containsSecret(hit.label) &&
          Number.isSafeInteger(hit.line) &&
          hit.line > 0,
      ),
  )
  const disabled = () =>
    props.busy || search.loading || (documentMode(kind()) && !props.file) || (kind() === "text" && !query().trim())
  const status = () => {
    if (!live()) return "editor.hint"
    if (search.loading) return "editor.pending"
    const data = response()
    if (search.error || !data || data.status === "unavailable") return "editor.error"
    if (data.status === "no-server") return "editor.noServer"
    if (!items().length) return "editor.empty"
    if (data.truncated) return "editor.limit"
    return "editor.results"
  }
  let input: HTMLInputElement | undefined
  onMount(() => input?.focus())
  return (
    <div
      class="px-2 pb-2 flex flex-col gap-1"
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.stopPropagation()
          props.close()
        }
      }}
    >
      <div class="flex flex-wrap gap-1">
        <For each={modes}>
          {(mode) => (
            <Button
              variant={mode === kind() ? "outline" : "ghost"}
              size="small"
              aria-pressed={mode === kind()}
              disabled={documentMode(mode) && !props.file}
              onClick={() => {
                submit(undefined)
                choose(mode)
                input?.focus()
              }}
            >
              {ctx.t(`editor.${mode}`)}
            </Button>
          )}
        </For>
      </div>
      <form
        class="flex gap-2"
        onSubmit={(event) => {
          event.preventDefault()
          if (disabled()) return
          submit({
            id: Symbol(),
            file: props.file,
            input: {
              kind: kind(),
              query: query().trim(),
              location: { directory: props.root },
              ...(documentMode(kind()) ? { path: props.file } : {}),
            },
          })
        }}
      >
        <input
          type="search"
          ref={input}
          value={query()}
          aria-label={ctx.t("editor.query")}
          placeholder={ctx.t("editor.query")}
          class="flex-1 min-w-0 rounded-md border border-border-weak-base bg-transparent px-2 text-13-regular text-text-strong"
          maxlength={512}
          onInput={(event) => {
            submit(undefined)
            setQuery(event.currentTarget.value)
          }}
        />
        <Button type="submit" size="small" variant="outline" disabled={disabled()}>
          {ctx.t("editor.run")}
        </Button>
      </form>
      <span role="status" class="text-12-regular text-text-weak">
        {ctx.t(status())}
      </span>
      <div class="max-h-48 overflow-y-auto">
        <For each={items()}>
          {(item) => (
            <button
              type="button"
              disabled={props.busy}
              class="w-full flex items-baseline gap-2 px-1 py-1 rounded-md text-left hover:bg-surface-base-hover text-12-regular"
              onClick={() => props.jump({ path: item.path, line: kind() === "files" ? undefined : item.line })}
            >
              <span class="shrink-0 max-w-[65%] truncate text-text-strong" title={item.path}>
                {item.path}
                {kind() === "files" ? "" : ":" + item.line}
              </span>
              <span class="truncate text-text-weak">{item.label}</span>
            </button>
          )}
        </For>
      </div>
    </div>
  )
}
