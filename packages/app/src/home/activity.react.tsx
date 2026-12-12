/** @jsxImportSource react */
import { useState, useSyncExternalStore } from "react"
import type { ModelRef, SessionStatsInfo } from "@opencode/client/promise"
import { Card } from "@reddb-io/design-system/base/Card"
import { Select } from "@reddb-io/design-system/base/Select"
import { Button } from "@reddb-io/design-system/base/Button"
import { ErrorBoundary } from "@reddb-io/design-system/app/ErrorBoundary"
import { CompositeChart } from "@reddb-io/design-system/data/CompositeChart"
import { DashboardPeriodFilter } from "@reddb-io/design-system/data/DashboardPeriodFilter"
import type { DashboardPeriod } from "@reddb-io/design-system/data/dashboard-period"
import type { SharedLanguage } from "@/runtime/react/language"
import type { SharedSource } from "@/runtime/react/source"

type Snapshot = {
  language: SharedLanguage
  worktree: string | undefined
  worktrees: { directory: string; name: string; attention: number | undefined }[]
  period: DashboardPeriod | null
  timezone: string
  data: SessionStatsInfo | undefined
  connected: boolean
  error: boolean
  fetching: boolean
  filter: "running" | "attention" | ModelRef | undefined
  running: number | undefined
  attention: number | undefined
}

export function HomeActivityView(props: {
  source: SharedSource<Snapshot>
  chooseWorktree: (root: string | undefined) => void
  select: (period: DashboardPeriod | null) => void
  drill: (filter: "running" | "attention" | ModelRef) => void
  retry: () => void
}) {
  const view = useSyncExternalStore(props.source.subscribe, props.source.getSnapshot)
  const { language, data } = view
  const [expanded, setExpanded] = useState(false)
  const number = (value: number) => value.toLocaleString(language.intl)
  const date = (value: number | string | Date) =>
    new Date(value instanceof Date ? value.getTime() : value).toLocaleDateString(language.intl, {
      month: "short",
      day: "numeric",
      timeZone: "UTC",
    })
  return (
    <Card
      padding="sm"
      role="region"
      aria-label={language.t("home.activity.title")}
      className="mt-3 min-w-0"
    >
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
        <h2 className="m-0 text-eyebrow uppercase text-ink-muted">{language.t("home.activity.title")}</h2>
        <div className="flex min-w-0 max-w-full flex-wrap items-center gap-1">
          {view.worktrees.length > 1 && (
            <Select
              size="sm"
              className="max-w-52"
              aria-label={language.t("home.activity.worktree")}
              value={view.worktree ?? ""}
              options={[
                { value: "", label: language.t("home.activity.allWorktrees") },
                ...view.worktrees.map((tree) => ({
                  value: tree.directory,
                  label: tree.name,
                  description: tree.directory,
                })),
              ]}
              onValueChange={(value) => props.chooseWorktree(value || undefined)}
            />
          )}
          <div className="w-52 max-w-full [&_label]:sr-only">
            <DashboardPeriodFilter
              label={language.t("usage.period")}
              value={view.period}
              placeholder={language.t("home.activity.allTime")}
              customLabel={language.t("home.activity.choosePeriod")}
              presets={["today", "yesterday", "last_7d", "last_30d", "this_week", "this_month"]}
              labels={{
                this_week: language.t("home.activity.thisWeek"),
                this_month: language.t("home.activity.thisMonth"),
                today: language.t("home.activity.today"),
                yesterday: language.t("home.activity.yesterday"),
                last_7d: language.t("usage.sevenDays"),
                last_30d: language.t("usage.thirtyDays"),
              }}
              reportClock={{ timeZone: view.timezone }}
              onValueChange={props.select}
            />
          </div>
        </div>
      </div>
      <div
        className="my-1 flex flex-wrap items-center gap-1 border-b border-muted pb-1"
        role="group"
        aria-label={language.t("home.runtime.live")}
      >
        {(["running", "attention"] as const).map((kind) => (
          <Button
            key={kind}
            size="sm"
            variant="ghost"
            aria-pressed={view.filter === kind}
            onClick={() => props.drill(kind)}
          >
            {language.t(kind === "running" ? "home.activity.running" : "home.activity.needsMe")}
            <span className="tabular-nums text-ink-muted">{view[kind] === undefined ? "—" : number(view[kind])}</span>
          </Button>
        ))}
      </div>
      {view.worktrees.length > 1 && (
        <details className="mb-1 text-caption">
          <summary className="w-fit cursor-pointer text-ink-muted">{language.t("home.activity.worktrees")}</summary>
          <ul className="m-0 max-h-48 list-none overflow-y-auto p-0">
            {view.worktrees.map((tree) => (
              <li key={tree.directory} className="flex items-center justify-between gap-2">
                <span title={tree.directory} className="min-w-0 truncate">
                  {tree.name}
                </span>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={tree.attention === undefined}
                  aria-label={language.t("home.activity.needsMe") + " " + (tree.attention ?? "—") + " · " + tree.name}
                  onClick={() => {
                    props.chooseWorktree(tree.directory)
                    props.drill("attention")
                  }}
                >
                  {language.t("home.activity.needsMe")} <span className="tabular-nums">{tree.attention ?? "—"}</span>
                </Button>
              </li>
            ))}
          </ul>
        </details>
      )}
      {!view.connected || view.error ? (
        <div role="status" className="mt-1 flex flex-wrap items-center gap-2 text-caption text-ink-muted">
          {language.t(view.connected ? "home.activity.unavailable" : "home.runtime.notice.disconnected")}
          {view.connected && (
            <Button size="sm" variant="ghost" disabled={view.fetching} onClick={props.retry}>
              {language.t("common.retry")}
            </Button>
          )}
        </div>
      ) : !data ? (
        <p role="status" className="m-0 text-caption text-ink-muted">
          {language.t("common.loading")}
        </p>
      ) : (
        <>
          <div className="mt-1 flex flex-wrap items-end justify-between gap-x-4 gap-y-1">
            <dl className="m-0 flex min-w-0 flex-wrap gap-x-6 gap-y-1">
              {(
                [
                  ["home.activity.sessions", data.sessions],
                  ["home.activity.prompts", data.prompts],
                  ["usage.steps", data.steps],
                ] as const
              ).map(([label, value]) => (
                <div key={label}>
                  <dt className="text-caption text-ink-muted">{language.t(label)}</dt>
                  <dd className="m-0 text-lg font-medium tabular-nums">{number(value)}</dd>
                </div>
              ))}
            </dl>
            {(data.activity.length > 0 || data.models.length > 0) && (
              <Button size="sm" variant="ghost" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
                {language.t(expanded ? "home.activity.hideDetails" : "home.activity.showDetails")}
              </Button>
            )}
          </div>
          {!data.sessions && !data.subagents && !data.steps && (
            <p className="mb-0 mt-1 text-caption text-ink-muted">{language.t("usage.empty")}</p>
          )}
          {expanded && (data.activity.length > 0 || data.models.length > 0) && (
            <div className="mt-2 grid min-w-0 gap-x-5 gap-y-2 border-t border-muted pt-2 @lg:grid-cols-2">
              {data.activity.length > 0 && (
                <ErrorBoundary
                  title={language.t("usage.chartError")}
                  retryLabel={language.t("common.retry")}
                  resetKey={String(data.range.from)}
                >
                  <div className="min-w-0">
                    <h3 className="m-0 text-caption font-medium">{language.t("home.activity.daily")}</h3>
                    <CompositeChart
                      label={language.t("home.activity.daily")}
                      data={[
                        {
                          id: "steps",
                          kind: "column",
                          label: language.t("usage.steps"),
                          series: 1,
                          data: data.activity.map((point) => ({ x: Date.parse(point.date), y: point.steps })),
                        },
                      ]}
                      formatX={date}
                      className="[&_[data-composite-column]]:opacity-75"
                      height={68}
                      layout="dense"
                      presentation="minimal"
                      readout="overlay"
                      legend="hidden"
                      interactive
                      expandable={false}
                      loading="eager"
                    />
                    <div className="flex justify-between text-caption text-ink-muted">
                      <span>{date(data.activity[0]!.date)}</span>
                      {data.activity.length > 1 && <span>{date(data.activity.at(-1)!.date)}</span>}
                    </div>
                  </div>
                </ErrorBoundary>
              )}
              {data.models.length > 0 && (
                <table className="w-full table-fixed self-start text-caption">
                  <caption className="text-start font-medium">{language.t("home.activity.topModels")}</caption>
                  <colgroup>
                    <col />
                    <col className="w-12" />
                  </colgroup>
                  <thead className="sr-only">
                    <tr>
                      <th>{language.t("home.performance.models")}</th>
                      <th>{language.t("usage.steps")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.models
                      .toSorted((a, b) => b.steps - a.steps)
                      .slice(0, 3)
                      .map(({ model, steps }) => {
                        const name = `${model.providerID}/${model.id}${model.variant ? ` · ${model.variant}` : ""}`
                        return (
                          <tr key={name}>
                            <th scope="row" className="truncate text-start font-normal" title={name}>
                              <button
                                type="button"
                                className="block max-w-full truncate rounded-sm text-start hover:underline focus-visible:underline"
                                onClick={() => props.drill(model)}
                              >
                                {name}
                              </button>
                            </th>
                            <td className="w-12 text-end tabular-nums">{number(steps)}</td>
                          </tr>
                        )
                      })}
                  </tbody>
                </table>
              )}
            </div>
          )}
        </>
      )}
    </Card>
  )
}
