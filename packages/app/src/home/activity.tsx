import { useLanguage } from "@/runtime/i18n/language"
import { sharedLanguage } from "@/runtime/react/language"
import { sharedSource } from "@/runtime/react/source"
import { ReactView } from "@/runtime/react/view"
import type { HomeDrilldown } from "./drilldown"
import { HomeActivityView } from "./activity.react"

export function HomeActivity(props: { dashboard: HomeDrilldown }) {
  const language = useLanguage()
  const dashboard = props.dashboard
  const source = sharedSource(() => ({
    language: sharedLanguage(language),
    worktree: dashboard.worktree(),
    worktrees: dashboard.worktrees(),
    period: dashboard.period(),
    timezone: dashboard.timezone,
    data: dashboard.stats.data,
    connected: dashboard.connected(),
    error: dashboard.stats.isError,
    fetching: dashboard.stats.isFetching,
    filter: dashboard.filter(),
    running: dashboard.runningCount(),
    attention: dashboard.attentionCount(),
  }))
  return (
    <ReactView
      component={HomeActivityView}
      props={{
        source,
        chooseWorktree: dashboard.chooseWorktree,
        select: dashboard.setPeriod,
        drill: dashboard.select,
        retry: () => void dashboard.stats.refetch(),
      }}
    />
  )
}
