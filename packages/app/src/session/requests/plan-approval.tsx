import type { FormInfo } from "@opencode/client/promise"
import { createResizeObserver } from "@solid-primitives/resize-observer"
import { Markdown } from "@opencode/session-ui/markdown"
import { Button } from "@opencode/ui/button"
import { onCleanup, Show } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"

export function planApprovalMarkdown(request: FormInfo | undefined) {
  if (request?.metadata?.kind !== "question" || request.fields.length !== 1) return
  const [field] = request.fields
  if (field.type !== "string" || field.key !== "choice" || field.custom !== false || field.options?.length !== 2) return
  if (field.options[0]?.value !== "Execute" || field.options[1]?.value !== "Refine") return

  // Older servers identify the same plan_exit form through its title and options.
  if (request.metadata.presentation !== "plan" && request.title !== "Plan approval") return
  return field.description || undefined
}

export function SessionPlanApproval(props: {
  request: FormInfo
  markdown: string
  onSubmit: () => void
  onResize: () => void
}) {
  const data = useData()
  const language = useLanguage()
  const [state, setState] = createStore({ sending: false, error: "" })
  onCleanup(props.onResize)

  const respond = async (choice?: "Execute" | "Refine") => {
    if (state.sending) return
    setState({ sending: true, error: "" })
    const request = { sessionID: props.request.sessionID, formID: props.request.id }
    props.onSubmit()
    try {
      if (choice) await data.session.form.reply({ ...request, answer: { choice } })
      else await data.session.form.cancel(request)
    } catch (error) {
      setState("error", error instanceof Error ? error.message : String(error))
    } finally {
      setState("sending", false)
    }
  }

  return (
    <section
      ref={(element) => createResizeObserver(element, props.onResize)}
      aria-label={language.t("session.plan.approval")}
      class="min-w-0 overflow-hidden rounded-lg border border-border-weak-base"
    >
      <div class="px-3 pt-2 text-13-medium text-text-strong">{language.t("session.plan.approval")}</div>
      <div
        data-scrollable
        role="region"
        aria-label={language.t("session.plan.details")}
        tabIndex={0}
        class="max-h-[min(38svh,22rem)] min-w-0 overflow-auto overscroll-contain px-3 py-2 focus-visible:outline focus-visible:-outline-offset-1"
        onWheel={(event) => event.stopPropagation()}
      >
        <Markdown text={props.markdown} class="min-w-0 wrap-anywhere" deferUntilReady />
      </div>
      <div class="flex min-w-0 flex-wrap gap-2 border-t border-border-weak-base p-2">
        <Button
          type="button"
          variant="submit"
          size="small"
          disabled={state.sending}
          onClick={() => void respond("Execute")}
        >
          {language.t("session.plan.execute")}
        </Button>
        <Button type="button" size="small" disabled={state.sending} onClick={() => void respond("Refine")}>
          {language.t("session.plan.refine")}
        </Button>
        <Button type="button" variant="ghost" size="small" disabled={state.sending} onClick={() => void respond()}>
          {language.t("common.dismiss")}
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
