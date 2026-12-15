/** @jsxImportSource react */
import { forwardRef, useLayoutEffect, useRef, useState } from "react"
import { DropdownMenu } from "@reddb-io/design-system/base/DropdownMenu"
import { ExpandableToolbar } from "@reddb-io/design-system/base/ExpandableToolbar"
import type { IconGlyph, IconGlyphProps } from "@reddb-io/design-system/base/Icon"
import type { IconName } from "@opencode/ui/icons/catalog"
import { Icon } from "./icon.react"

export type PanelAction = {
  id: string
  label: string
  icon: IconName
  group?: string
  keys?: readonly string[]
  pressed?: boolean
  disabled?: boolean
  run: () => void
}

// Keep glyph identities stable across panel updates, including between pointer down and release.
const glyphs = new Map<IconName, IconGlyph>()
function glyph(name: IconName) {
  const cached = glyphs.get(name)
  if (cached) return cached
  const item = forwardRef<SVGSVGElement, IconGlyphProps>(({ size, color, className }, ref) => (
    <Icon ref={ref} name={name} width={size} height={size} color={color} className={className} />
  ))
  glyphs.set(name, item)
  return item
}

export function PanelToolbar(props: { area: "session" | "layout"; actions: readonly PanelAction[] }) {
  const host = useRef<HTMLDivElement>(null)
  const [compact, setCompact] = useState(false)
  const layout = props.area === "layout"
  const label = layout ? "Layout actions" : "More session actions"
  const count = props.actions.length

  useLayoutEffect(() => {
    const element = host.current
    const container = element?.closest(layout ? ".session-review-v2-tabs-bar" : '[data-slot="session-chat-panel"]')
    const controls = element?.closest(layout ? '[data-slot="session-side-panel-actions"]' : '[role="toolbar"]')
    if (!element || !container || !controls) return

    // Exclude the toolbar's own width so pinning or animating it cannot flip the layout back and forth.
    const measure = () => {
      const slot = element.getBoundingClientRect()
      const peers = controls.getBoundingClientRect().width - slot.width
      // Keep space for the active tab and launcher, or the project and running indicator.
      const reserve = layout ? 4 : 3
      setCompact(container.clientWidth < peers + slot.height * (count + 1 + reserve) + 24)
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    observer.observe(controls)
    observer.observe(element)
    return () => observer.disconnect()
  }, [layout, count])

  if (!count) return null
  return (
    <div
      ref={host}
      className="flex shrink-0 items-center"
      style={{ height: "max(var(--reddb-spatial-control-height-md), var(--reddb-spatial-target-min))" }}
    >
      {compact ? (
        <DropdownMenu
          triggerLabel={label}
          contentLabel={label}
          trigger={<Icon name="outline-dots" />}
          variant="ghost"
          align="end"
          items={props.actions.map((item) => ({
            id: item.id,
            label: item.label,
            icon: glyph(item.pressed ? "check" : item.icon),
            disabled: item.disabled,
            shortcut: item.keys,
            onselect: item.run,
          }))}
        />
      ) : (
        <ExpandableToolbar
          label={label}
          pinLabel={label}
          collapseLabel={layout ? "Collapse layout actions" : "Collapse session actions"}
          triggerIcon={glyph("outline-dots")}
          direction="left"
          mode="push"
          actions={props.actions.map((item) => ({
            ...item,
            icon: glyph(item.icon),
            tooltip: item.keys?.length ? [item.label, item.keys.join(" ")].join(" · ") : item.label,
          }))}
        />
      )}
    </div>
  )
}
