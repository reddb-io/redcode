import { createEffect, createResource, createSignal, onCleanup } from "solid-js"
import { useClient } from "../context/client"
import { useTheme } from "../context/theme"
import { DialogSelect } from "../ui/dialog-select"
import { errorMessage } from "../util/error"

export function DialogDesignJobs(props: { sessionID: string }) {
  const client = useClient()
  const theme = useTheme().surface("dialog")
  const controller = new AbortController()
  const [operating, setOperating] = createSignal(false)
  const [error, setError] = createSignal("")
  const [designs] = createResource(() =>
    client.api.session.design.list({ sessionID: props.sessionID }, { signal: controller.signal }),
  )
  const design = () => (designs.error ? undefined : designs()?.find((item) => item.revision && !item.ended))
  const [jobs, { refetch }] = createResource(
    () => design()?.id,
    (designID) =>
      client.api.session.design.jobs({ sessionID: props.sessionID, designID }, { signal: controller.signal }),
  )
  const active = (status: string) => status === "queued" || status === "running"
  const timestamp = (value: number | string | undefined) => (typeof value === "number" ? value : undefined)
  const current = () =>
    jobs.error
      ? []
      : (jobs() ?? [])
          .filter(
            (job) =>
              (job.input.format === "verify" || job.input.format === "audit") &&
              job.input.revision === design()?.revision,
          )
          .toSorted((left, right) => (timestamp(right.created) ?? 0) - (timestamp(left.created) ?? 0))
  createEffect(() => {
    if (!current().some((job) => active(job.status))) return
    const timer = setInterval(() => {
      if (!jobs.loading) void refetch()
    }, 2500)
    onCleanup(() => clearInterval(timer))
  })
  onCleanup(() => controller.abort())
  const options = () =>
    current().map((job) => {
      const label = job.input.format === "verify" ? "Verify feedback notes" : "Audit design quality"
      const start = timestamp(job.started) ?? timestamp(job.created)
      const elapsed = start === undefined ? undefined : Math.max(0, Math.floor(((timestamp(job.finished) ?? Date.now()) - start) / 1000))
      return {
        value: job,
        title: `${label} · ${job.status}${elapsed === undefined ? "" : ` · ${elapsed}s`}`,
        description: job.error?.split("\n")[0],
      }
    })
  return (
    <DialogSelect
      title={design()?.name ? `Design review jobs · ${design()?.name}` : "Design review jobs"}
      options={options()}
      renderFilter={false}
      onSelect={() => {}}
      emptyView={
        <text fg={theme.text.muted}>
          {designs.loading || jobs.loading ? "Loading review jobs…" : "No review jobs for the current revision."}
        </text>
      }
      footer={
        error() || designs.error || jobs.error ? (
          <text fg={theme.text.feedback.error.base}>{error() || errorMessage(designs.error ?? jobs.error)}</text>
        ) : undefined
      }
      actions={[
        {
          command: "design.jobs.manage",
          title: "Cancel or retry verification",
          bind: "ctrl+r",
          disabled: (option) => {
            const job = option?.value
            return (
              operating() ||
              !job ||
              (job.input.format !== "verify" && !active(job.status)) ||
              job.status === "completed"
            )
          },
          onTrigger: ({ value: job }) => {
            const endpoint = client.endpoint
            if (!endpoint) return setError("Design jobs require a server connection.")
            const running = active(job.status)
            const base = `/design/session/${encodeURIComponent(props.sessionID)}/${encodeURIComponent(job.designID)}/job`
            const url = new URL(running ? `${base}/${encodeURIComponent(job.id)}/cancel` : base, endpoint.url)
            setError("")
            setOperating(true)
            const headers = new Headers(endpoint.headers)
            headers.set("content-type", "application/json")
            void fetch(url, {
              method: "POST",
              headers,
              body: JSON.stringify(running ? {} : job.input),
              signal: controller.signal,
            })
              .then(async (response) => {
                if (!response.ok) throw new Error(`Design job request returned HTTP ${response.status}.`)
                await refetch()
              })
              .catch((cause) => {
                if (!controller.signal.aborted) setError(errorMessage(cause))
              })
              .finally(() => setOperating(false))
          },
        },
      ]}
    />
  )
}
