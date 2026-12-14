import { useQuery } from "@tanstack/solid-query"
import { batch, createSignal } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { sharedLanguage } from "@/runtime/react/language"
import { sharedSource } from "@/runtime/react/source"
import { ReactView } from "@/runtime/react/view"
import { ServerConnection } from "@/runtime/server/registry"
import { useGlobal } from "@/runtime/server/runtime"
import { AgentUsageView } from "./agents-usage.react"
import { limitRows, type UsageSettings } from "./usage-limits"

export default function AgentUsage(props: {
  server: ServerConnection.Any
  settings: UsageSettings
  update: (patch: UsageSettings) => void
}) {
  const language = useLanguage()
  const context = useGlobal().ensureServerCtx(props.server)
  const host = ServerConnection.key(props.server)
  const [to, setTo] = createSignal(Date.now())
  const days = () => props.settings.days ?? 7
  const project = () => props.settings.project ?? ""
  const connected = () => context.sdk.connection.status() === "connected"
  const limits = useQuery(() => ({
    queryKey: ["harnesses", host],
    enabled: connected() && !!props.settings.limits,
    queryFn: ({ signal }) => context.sdk.api.harness.list({ signal }),
    retry: false,
  }))
  const projects = useQuery(() => ({
    queryKey: ["usage-projects", host],
    enabled: connected() && !props.settings.limits,
    queryFn: ({ signal }) => context.sdk.api.project.list({}, { signal }),
    retry: false,
  }))
  const stats = useQuery(() => ({
    queryKey: ["usage-daily", host, project(), days(), to()],
    enabled: connected() && !props.settings.limits,
    queryFn: ({ signal }) => {
      const from = new Date(to())
      from.setDate(from.getDate() - days() + 1)
      from.setHours(0, 0, 0, 0)
      return context.sdk.api.session.stats(
        {
          from: from.getTime(),
          to: to(),
          project: project() || undefined,
          timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
          tools: "summary",
          series: "daily",
        },
        { signal },
      )
    },
    retry: false,
  }))
  const changeFilter = (patch: UsageSettings) =>
    batch(() => {
      props.update(patch)
      setTo(Date.now())
    })
  const services = {
    snapshot: sharedSource(() => ({
      language: sharedLanguage(language),
      connected: connected(),
      days: days(),
      project: project(),
      hiddenActivity: [...(props.settings.hiddenActivity ?? [])],
      hiddenCosts: [...(props.settings.hiddenCosts ?? [])],
      limits: props.settings.limits
        ? {
            rows: limitRows(limits.data?.providers ?? [], props.settings.target),
            targeted: !!props.settings.target,
            loading: limits.isFetching,
            failed: limits.isError || !connected(),
          }
        : undefined,
      projects: projects.data ?? [],
      projectsError: projects.isError,
      data: stats.data,
      loading: stats.isPending,
      error: stats.isError,
    })),
    selectPanel: (limits: boolean) => {
      if (limits !== !!props.settings.limits) props.update({ limits, target: undefined })
    },
    hideActivity: (hiddenActivity: readonly string[]) => props.update({ hiddenActivity }),
    hideCosts: (hiddenCosts: readonly string[]) => props.update({ hiddenCosts }),
    selectDays: (days: number) => changeFilter({ days }),
    selectProject: (project: string) => changeFilter({ project }),
    refresh: () => {
      if (props.settings.limits) {
        void limits.refetch()
        return
      }
      setTo(Date.now())
      void projects.refetch()
    },
  }
  return <ReactView component={AgentUsageView} props={{ services }} />
}
