import { createMemo, createSignal, ErrorBoundary, lazy, onCleanup, onMount, Show, Suspense, type JSX } from "solid-js"
import { Dynamic } from "solid-js/web"
import type { FileDiffInfo } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { createLatest, useExtension, type LineRange, type MountedSession, type SessionScreen } from "../sdk"
import type Review from "./index"
import type { Navigation } from "./navigation"
import { recoverable, sourceDocument, sourcePath, sourceText, type ReviewDraft, type Snapshot } from "./source"

const SourceEditor = lazy(() => import("./source-editor"))

type SourceRequest = {
  key: string
  line?: number
  character?: number
  path: string
  selection?: LineRange
  comment: (range: LineRange) => void
  session: string
  root: string
  patch: string
  mode: string
}

type SourceAction = (selected: () => LineRange | null, comment: (range: LineRange) => void) => JSX.Element

export function SourceFrame(props: {
  files: string[]
  dirty?: boolean
  bind: (editor?: EditorBinding) => void
  touch: (path: string, dirty: boolean) => void
  standalone?: { line?: number; character?: number; back: () => void }
  history: Navigation["history"]
  takeTransfer: (path: string) => boolean
  drafts: Map<string, ReviewDraft>
  refresh: () => void
  screen: SessionScreen
  session: MountedSession
  diff: Pick<FileDiffInfo, "file" | "patch"> & { status?: string }
  mode: string
  children: (action: SourceAction) => JSX.Element
}) {
  const ctx = useExtension<typeof Review>()
  const [request, setRequest] = createSignal<SourceRequest>()
  const [editing, setEditing] = createSignal(false)
  let openCurrent: (() => void) | undefined
  const [saving, setSaving] = createSignal(false)
  const storage = createMemo(() => ctx.stores.recovery(props.session))
  const stored = () =>
    props.session.server.local &&
    storage().value?.files.some((entry) => entry.root === props.screen.file.root && entry.path === path())
  const position = () => props.files.indexOf(props.diff.file)
  const back = () => {
    if (saving()) return
    setRequest(undefined)
    props.standalone?.back()
  }
  onMount(() => {
    props.bind({ active: () => !!request(), path: () => request()?.path, saving, back, open: () => openCurrent?.() })
    onCleanup(() => props.bind(undefined))
  })
  const key = () => JSON.stringify([props.session.key, props.screen.file.root, path()])
  const reopen = (target: SourceRequest) => {
    props.drafts.delete(target.key)
    props.touch(target.path, false)
    setEditing(false)
    setRequest({ ...target, patch: props.diff.patch, selection: undefined })
  }
  const path = () => props.diff.status !== "deleted" && props.screen.file.root && sourcePath(props.diff.file)
  const current = (target: SourceRequest) =>
    props.session.key === target.session &&
    props.screen.file.root === target.root &&
    props.mode === target.mode &&
    path() === target.path &&
    props.diff.patch === target.patch

  const action: SourceAction = (selected, comment) => (
    <Show when={storage().ready() && path()}>
      {(file) => {
        const open = () => {
          setSaving(false)
          setEditing(props.drafts.has(key()) || !!stored())
          props.touch(file(), editing())
          setRequest({
            key: key(),
            line: props.standalone?.line,
            character: props.standalone?.character,
            path: file(),
            selection: selected() ?? undefined,
            comment,
            session: props.session.key,
            root: props.screen.file.root,
            patch: props.diff.patch,
            mode: props.mode,
          })
        }
        onMount(() => {
          openCurrent = open
          onCleanup(() => {
            openCurrent = undefined
          })
          if (props.standalone || props.takeTransfer(props.diff.file)) open()
        })
        return (
          <Button size="small" variant="ghost" onClick={open}>
            {ctx.t(
              !request() && ((props.dirty ?? props.drafts.has(key())) || stored()) ? "source.resume" : "source.open",
            )}
          </Button>
        )
      }}
    </Show>
  )

  return (
    <div class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <div
        class="flex min-h-0 flex-1 flex-col"
        inert={!!request()}
        style={{ visibility: request() ? "hidden" : "visible" }}
      >
        {props.children(action)}
      </div>
      <Show when={request()} keyed>
        {(target) => (
          <div class="absolute inset-0 flex min-h-0 flex-col overflow-hidden">
            <div class="flex flex-wrap items-center gap-1 px-2 py-1 text-12-regular text-text-weak">
              <Button size="small" variant="outline" disabled={saving()} onClick={back}>
                {ctx.t("source.back")}
              </Button>
              <span class="min-w-0 flex-1 truncate text-text-strong" title={target.path}>
                {target.path.split("/").at(-1)}
              </span>
              <span>{ctx.t(editing() ? "source.draft" : "source.readonly")}</span>
              <Show when={position() >= 0 && props.files.length > 1 && key() === target.key}>
                <span>
                  {position() + 1} / {props.files.length}
                </span>
              </Show>
              <Show when={current(target) && !editing()}>
                <Button
                  size="small"
                  variant="ghost"
                  icon="refresh"
                  aria-label={ctx.t("source.reload")}
                  title={ctx.t("source.reload")}
                  onClick={() => setRequest({ ...target })}
                />
              </Show>
            </div>
            <Show
              when={current(target) || (editing() && key() === target.key)}
              fallback={<div class="p-3 text-12-regular">{ctx.t("source.stale")}</div>}
            >
              <ErrorBoundary fallback={<div class="p-3 text-12-regular">{ctx.t("source.unavailable")}</div>}>
                <SourcePanel
                  history={props.history}
                  touch={props.touch}
                  standalone={!!props.standalone}
                  changed={(dirty) => props.touch(target.path, dirty)}
                  drafts={props.drafts}
                  editing={setEditing}
                  saving={setSaving}
                  finish={(saved) => {
                    if (saved) props.refresh()
                    reopen(target)
                  }}
                  screen={props.screen}
                  session={props.session}
                  target={target}
                  comment={(range) => {
                    if (!current(target)) return
                    setRequest(undefined)
                    target.comment(range)
                  }}
                />
              </ErrorBoundary>
            </Show>
          </div>
        )}
      </Show>
    </div>
  )
}

export type EditorBinding = {
  open: () => void
  active: () => boolean
  path: () => string | undefined
  saving: () => boolean
  back: () => void
}

function SourcePanel(props: {
  history: Navigation["history"]
  touch: (path: string, dirty: boolean) => void
  standalone: boolean
  changed: (dirty: boolean) => void
  drafts: Map<string, ReviewDraft>
  editing: (value: boolean) => void
  saving: (value: boolean) => void
  finish: (saved: boolean) => void
  screen: SessionScreen
  session: MountedSession
  target: SourceRequest
  comment: (range: LineRange) => void
}) {
  const ctx = useExtension<typeof Review>()
  const drafts = props.drafts
  const target = props.target
  const key = target.key
  const session = props.session
  const storage = ctx.stores.recovery(session)
  const matches = (file: { root: string; path: string }) => file.root === target.root && file.path === target.path
  const local = session.server.local && !!session.id
  const saved = local ? storage.value?.files.find(matches) : undefined
  let id = saved?.id
  const draft = drafts.get(key) ?? (saved && recoverable(saved) ? saved : undefined)
  const navigation: Navigation | undefined = session.server.local
    ? {
        history: props.history,
        async request(input, signal) {
          const response = await session.server.client.file.editorNavigate(
            { ...input, location: { directory: target.root } },
            { signal },
          )
          return response.data
        },
        stage(edits) {
          const others = edits.filter((edit) => edit.path !== target.path)
          const idFor = (path: string) => JSON.stringify([target.session, target.root, path])
          if (edits.some((edit) => sourcePath(edit.path) !== edit.path || !recoverable(edit))) return false
          if (
            others.some(
              (edit) =>
                drafts.has(idFor(edit.path)) ||
                storage.value?.files.some((entry) => entry.root === target.root && entry.path === edit.path),
            )
          )
            return false
          for (const edit of others) {
            drafts.set(idFor(edit.path), { original: edit.original, text: edit.text, staged: true })
            props.touch(edit.path, true)
          }
          return true
        },
      }
    : undefined
  function keep(snapshot: Snapshot) {
    if (!local || !recoverable(snapshot) || storage.value?.files.find(matches)?.id !== id || !crypto.randomUUID)
      return false
    const next = crypto.randomUUID()
    storage.update((state) => {
      const index = state.files.findIndex(matches)
      const item = { root: target.root, path: target.path, id: next, ...snapshot }
      if (index === -1) state.files.push(item)
      else state.files[index] = item
    })
    id = next
    return true
  }

  function finish(saved: boolean) {
    if (id) {
      const token = id
      storage.update((state) => {
        state.files = state.files.filter((item) => !matches(item) || item.id !== token)
      })
    }
    props.finish(saved)
  }

  async function read(signal: AbortSignal) {
    const bytes = await session.server.client.file.read(
      { path: target.path, location: { directory: target.root } },
      { signal },
    )
    if (signal.aborted) return
    const text = sourceText(bytes)
    if (text === undefined) return
    return { text, original: new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes) }
  }
  const source = createLatest(
    () => session.server.client,
    async (_, signal) => {
      const disk = await read(signal).catch(() => undefined)
      if (signal.aborted) return
      if (draft) return { text: draft.text, original: draft.original, changes: [], index: 0, disk }
      if (!disk) throw new Error(ctx.t("source.unavailable"))
      return { ...sourceDocument(disk.text, target.patch, target.selection), original: disk.original, disk }
    },
  )
  const openIn = () => {
    const live = ctx.uses.openIn()

    return live.status === "active" ? live.value : undefined
  }
  const pending = () => <div class="p-3 text-12-regular">{ctx.t("source.loading")}</div>

  return (
    <Show
      when={!source.error}
      fallback={
        <div role="alert" class="p-3 text-12-regular">
          {ctx.t("source.unavailable")}
        </div>
      }
    >
      <Show when={!source.loading && source.latest} keyed fallback={pending()}>
        {(document) => (
          <Suspense fallback={pending()}>
            <SourceEditor
              path={target.path}
              navigation={navigation}
              character={target.character}
              check={
                session.server.local
                  ? async (text, signal) => {
                      const result = await session.server.client.file.editorCheck(
                        {
                          location: { directory: target.root },
                          path: target.path,
                          text,
                        },
                        { signal },
                      )
                      return result.data
                    }
                  : undefined
              }
              line={target.line}
              standalone={props.standalone}
              changed={props.changed}
              draft={draft}
              checkpoint={saved}
              keep={local ? keep : undefined}
              read={() => read(ctx.signal)}
              editing={props.editing}
              saving={props.saving}
              finish={finish}
              remember={(draft) => (draft ? drafts.set(key, draft) : drafts.delete(key))}
              save={async (original, text) => {
                const result = await session.server.client.file.saveReview(
                  {
                    location: { directory: target.root },
                    path: target.path,
                    original,
                    text,
                  },
                  { signal: ctx.signal },
                )
                return result.data.status
              }}
              document={document}
              comment={props.comment}
              openIn={
                <Show when={openIn()}>
                  {(provider) => (
                    <Dynamic
                      component={provider().Button}
                      screen={props.screen}
                      session={props.session}
                      file={props.target.path}
                    />
                  )}
                </Show>
              }
            />
          </Suspense>
        )}
      </Show>
    </Show>
  )
}
