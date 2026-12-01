/** @jsxImportSource react */
import { KpiCard } from "@reddb-io/design-system/data/KpiCard"

export function PanelMetrics(props: { metrics: [string, number][] }) {
  return (
    <div className="mb-3 grid grid-cols-[repeat(auto-fit,minmax(6rem,1fr))] gap-2">
      {props.metrics.map(([label, value]) => (
        <KpiCard
          key={label}
          label={label}
          value={value.toLocaleString(undefined, { maximumFractionDigits: 3 })}
          className="rounded-md px-2 py-1.5 [&_[data-kpi-value]]:text-lg [&_[data-kpi-value]]:tabular-nums"
        />
      ))}
    </div>
  )
}
