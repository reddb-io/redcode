import type { FormInfo } from "@opencode/client/promise"
import { Markdown } from "@opencode/session-ui/markdown"
import { Button } from "@opencode/ui/button"
import { For, Show } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"

type ChecklistItem = { label: string; status: "done" | "pending" | "warning" }

function parseChecklist(raw: unknown): ChecklistItem[] {
  if (!Array.isArray(raw)) return []
  return raw.flatMap((entry): ChecklistItem[] => {
    if (!entry || typeof entry !== "object") return []
    const label = "label" in entry && typeof entry.label === "string" ? entry.label.trim() : ""
    const status = "status" in entry && typeof entry.status === "string" ? entry.status : "pending"
    if (!label) return []
    return [{ label, status: status === "done" || status === "warning" ? status : "pending" }]
  })
}

function parseFiles(raw: unknown): string[] {
  if (!Array.isArray(raw)) return []
  return raw.filter((item): item is string => typeof item === "string" && item.trim().length > 0)
}

export function SessionCheckpointDock(props: { request: FormInfo; onSubmit: () => void }) {
  const data = useData()
  const language = useLanguage()
  const [state, setState] = createStore({ note: "", sending: false, error: "" })

  const summary = () =>
    typeof props.request.metadata?.summary === "string" ? props.request.metadata.summary : ""
  const checklist = () => parseChecklist(props.request.metadata?.checklist)
  const files = () => parseFiles(props.request.metadata?.files)
  const approveLabel = () =>
    typeof props.request.metadata?.approveLabel === "string" && props.request.metadata.approveLabel.trim()
      ? props.request.metadata.approveLabel.trim()
      : "Approve & continue"
  const rejectLabel = () =>
    typeof props.request.metadata?.rejectLabel === "string" && props.request.metadata.rejectLabel.trim()
      ? props.request.metadata.rejectLabel.trim()
      : "Reject"

  const respond = async (decision: "approve" | "request_changes" | "reject") => {
    if (state.sending) return
    setState({ sending: true, error: "" })
    const note = state.note.trim()
    props.onSubmit()
    try {
      await data.session.form.reply({
        sessionID: props.request.sessionID,
        formID: props.request.id,
        answer: { decision, ...(note ? { note } : {}) },
      })
    } catch (error) {
      setState("error", error instanceof Error ? error.message : String(error))
    } finally {
      setState("sending", false)
    }
  }

  return (
    <section
      aria-label={props.request.title}
      data-component="checkpoint-dock"
      class="min-w-0 overflow-hidden rounded-lg border border-border-weak-base bg-surface-raised-base"
    >
      <div class="flex items-center justify-between gap-2 border-b border-border-weak-base px-3 py-2">
        <span class="text-13-medium text-text-strong">{props.request.title}</span>
        <span class="rounded px-1.5 py-0.5 text-11-medium uppercase tracking-wide text-text-weak border border-border-weak-base">
          Checkpoint
        </span>
      </div>
      <div
        data-scrollable
        tabIndex={0}
        class="max-h-[min(34svh,20rem)] min-w-0 space-y-2.5 overflow-auto overscroll-contain px-3 py-2.5"
        onWheel={(event) => event.stopPropagation()}
      >
        <Show when={summary()}>
          <Markdown text={summary()} class="min-w-0 wrap-anywhere text-13-regular" deferUntilReady />
        </Show>
        <Show when={checklist().length > 0}>
          <ul class="space-y-1 text-12-regular">
            <For each={checklist()}>
              {(item) => (
                <li class="flex items-baseline gap-2">
                  <span
                    class={
                      item.status === "done"
                        ? "text-icon-success-base font-medium"
                        : item.status === "warning"
                          ? "text-icon-warning-base font-medium"
                          : "text-text-weak"
                    }
                  >
                    {item.status === "done" ? "✓" : item.status === "warning" ? "!" : "•"}
                  </span>
                  <span class="text-text-base">{item.label}</span>
                </li>
              )}
            </For>
          </ul>
        </Show>
        <Show when={files().length > 0}>
          <div class="flex flex-wrap gap-1.5">
            <For each={files()}>
              {(file) => (
                <code class="rounded border border-border-weak-base bg-surface-base px-1.5 py-0.5 text-11-regular text-text-weak">
                  {file}
                </code>
              )}
            </For>
          </div>
        </Show>
        <textarea
          rows={2}
          value={state.note}
          disabled={state.sending}
          placeholder="Optional note or requested changes..."
          class="w-full resize-y rounded border border-border-weak-base bg-surface-base px-2.5 py-1.5 text-12-regular text-text-strong placeholder:text-text-weak focus-visible:outline focus-visible:outline-1"
          onInput={(event) => setState("note", event.currentTarget.value)}
        />
      </div>
      <div class="flex min-w-0 flex-wrap items-center gap-2 border-t border-border-weak-base p-2">
        <Button
          type="button"
          variant="submit"
          size="small"
          disabled={state.sending}
          onClick={() => void respond("approve")}
        >
          {approveLabel()}
        </Button>
        <Button
          type="button"
          size="small"
          disabled={state.sending}
          onClick={() => void respond("request_changes")}
        >
          Request changes
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="small"
          disabled={state.sending}
          onClick={() => void respond("reject")}
        >
          {rejectLabel()}
        </Button>
        <Show when={state.error}>
          <div role="alert" class="w-full break-words px-1 text-12-regular text-text-weak">
            {language.t("common.requestFailed")} · {state.error}
          </div>
        </Show>
      </div>
    </section>
  )
}
