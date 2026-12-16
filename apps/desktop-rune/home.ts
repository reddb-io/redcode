import { copyFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import { root } from "./product"
import tokens from "../../vendor/design-system-gpui/rust/reddb-io-design-system-gpui/assets/tokens.json"
import receipt from "../../packages/design-system/design-system.receipt.json"

export const homeSources = [
  path.join(import.meta.dir, "dashboard.rs"),
  path.join(import.meta.dir, "insights.rs"),
  path.join(root, "apps/shared/home_metrics.rs"),
  path.join(root, "vendor/design-system-gpui/rust/reddb-io-design-system-gpui/assets/tokens.json"),
  path.join(root, "packages/design-system/design-system.receipt.json"),
]

// Rune and GPUI have distinct view trees. Generate the native constants from the same vendored kit.
export function installHome(dir: string) {
  if (tokens.revision !== receipt.revision) throw new Error("Update the Rust and web design system together")
  const folder = path.join(dir, "apps/desktop/src/shell/view/home")
  for (const file of homeSources.filter((file) => file.endsWith(".rs")))
    copyFileSync(file, path.join(folder, path.basename(file)))
  const scale = tokens.spacing.comfortable
  const sizes = {
    gap: scale.gap,
    inset: scale.cell_inset,
    radius: tokens.type.panel_radius,
    heading: tokens.type.heading,
    caption: tokens.type.caption,
    body: tokens.type.body,
  }
  const constants = Object.entries(sizes).map(
    ([key, size]) => `pub const ${key.toUpperCase()}: f32 = ${size.toFixed(1)};`,
  )
  for (const scheme of ["light", "dark"] as const) {
    const palette = tokens.palettes[scheme]
    const colors = [
      palette.primary,
      ...tokens.series_colors[scheme].slice(0, 3),
      palette.success,
      palette.raised,
      palette.sunken,
      palette.ink,
      palette.muted,
      palette.border,
    ]
    if (colors.some((color) => !/^#[a-f0-9]{6}$/i.test(color))) throw new Error("Invalid Home palette")
    constants.push(`pub const ${scheme.toUpperCase()}: [&str; ${colors.length}] = ${JSON.stringify(colors)};`)
  }
  writeFileSync(path.join(folder, "home_tokens.rs"), constants.join("\n") + "\n")
}
