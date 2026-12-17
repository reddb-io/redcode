import { copyFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import tokens from "../../vendor/design-system-gpui/rust/reddb-io-design-system-gpui/assets/tokens.json"
import { root } from "./product"

const assets = path.join(root, "vendor/design-system-gpui/rust/reddb-io-design-system-gpui/assets")
const shared = path.join(root, "apps/shared")
const sources = [
  path.join(import.meta.dir, "navigation.rs"),
  path.join(import.meta.dir, "session_sidebar.rs"),
  path.join(shared, "desktop_navigation.rs"),
  ...["home", "server", "activity", "settings", "help"].map((name) =>
    path.join(shared, "navigation-icons", name + ".svg"),
  ),
  ...["chevron-left", "chevron-right", "sliders-horizontal", "plus"].map((name) =>
    path.join(assets, "icons", name + ".svg"),
  ),
]

export const navigationSources = [
  path.join(import.meta.dir, "navigation.ts"),
  path.join(assets, "tokens.json"),
  ...sources,
]

export function installNavigation(dir: string) {
  const view = path.join(dir, "apps/desktop/src/shell/view")
  for (const file of sources) copyFileSync(file, path.join(view, path.basename(file)))

  // Compact SidebarRail sizing from the GPUI App kit. The gutter includes the divider.
  const s = tokens.spatial_roles.compact
  const width = s.control_height_md * 2 + s.inset_sm * 2
  const tile = width - s.gap_sm * 2 - 1
  const size = {
    rail: width,
    tile,
    tile_height: Math.ceil(Math.max(tile / 1.08, tokens.type.caption * 2.3 + tokens.type.body + 3 * s.gap_sm + 4)),
    caption: tokens.type.caption,
    body: tokens.type.body,
    radius: tokens.type.radius,
    gap: s.gap_sm,
    inset: s.inset_sm,
    icon_sm: s.icon_size_sm,
    icon_md: s.icon_size_md,
    icon_lg: s.icon_size_lg,
    control: s.control_height_md,
    target: s.target_min,
    edge: s.control_height_lg,
  }
  const constants = Object.entries(size).map(
    ([key, value]) => `pub const ${key.toUpperCase()}: f32 = ${value.toFixed(1)};`,
  )
  for (const role of [
    "canvas",
    "navigation",
    "sunken",
    "ink",
    "muted",
    "selected",
    "border",
    "hover",
    "raised",
  ] as const) {
    const pair = [tokens.palettes.light[role], tokens.palettes.dark[role]]
    if (pair.some((color) => !/^#[a-f0-9]{6}([a-f0-9]{2})?$/i.test(color)))
      throw new Error("Invalid navigation palette " + role)
    constants.push(`pub const ${role.toUpperCase()}: [&str; 2] = ${JSON.stringify(pair)};`)
  }
  writeFileSync(path.join(view, "navigation_tokens.rs"), constants.join("\n") + "\n")
  const chips = path.join(dir, "crates/session-view/src/composer/attachments/redcode_tokens.rs")
  writeFileSync(
    chips,
    [
      ["RADIUS", tokens.type.radius],
      ["GAP", s.gap_md],
      ["INSET", s.inset_sm],
      ["SMALL", s.gap_sm],
    ]
      .map(([key, value]) => `pub const ${key}: f32 = ${Number(value).toFixed(1)};`)
      .join("\n") + "\n",
  )
}
