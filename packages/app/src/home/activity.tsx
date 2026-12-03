import { useQuery } from "@tanstack/solid-query"
import { createSignal } from "solid-js"
import { resolveDashboardPeriod, type DashboardPeriod } from "@reddb-io/design-system/data/dashboard-period"
import { useLanguage } from "@/runtime/i18n/language"
import { sharedLanguage } from "@/runtime/react/language"
import { sharedSource } from "@/runtime/react/source"
import { ReactView } from "@/runtime/react/view"
import { ServerConnection } from "@/runtime/server/registry"
import type { HomeController } from "./model"
import { HomeActivityView } from "./activity.react"

export function HomeActivity(props: { home: HomeController }) {
  const language = useLanguage()
  const [period, setPeriod] = createSignal<DashboardPeriod | null>("last_7d")
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const stats = useQuery(() => {
    const server = props.home.server.focused()
    const context = props.home.server.focusedContext()
    const project = props.home.project.selected()?.id
    const selection = period()
    const connected = context?.sdk.connection.status() === "connected"
    return {
      queryKey: ["home-activity", server && ServerConnection.key(server), project, timezone, selection],
      enabled: connected && (!props.home.selection.value().directory || !!project),
      retry: false,
      staleTime: 60_000,
      queryFn: ({ signal }) => {
        const now = new Date()
        const range = selection && resolveDashboardPeriod(selection, now, timezone)
        return context!.sdk.api.session.stats(
          {
            from: range ? Date.parse(range.from) : undefined,
            to: range ? Date.parse(range.to) : now.getTime(),
            project,
            timezone,
            tools: "none",
          },
          { signal },
        )
      },
    }
  })
  const source = sharedSource(() => ({
    language: sharedLanguage(language),
    period: period(),
    timezone,
    data: stats.data,
    connected: props.home.server.focusedContext()?.sdk.connection.status() === "connected",
    error: stats.isError,
    fetching: stats.isFetching,
  }))
  return (
    <ReactView component={HomeActivityView} props={{ source, select: setPeriod, retry: () => void stats.refetch() }} />
  )
}
