import { copyFileSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import upstream from "./upstream.json"

export const root = path.resolve(import.meta.dir, "../..")
export const workspace = path.join(root, "vendor/opencode-rune")
export const icon = path.join(root, "packages/design-system/platform/favicon.ico")
export const symbol = path.join(root, "packages/design-system/client/kits/base/src/marks/reddb-symbol-color.svg")

function brandDesktop(dir: string) {
  // These marks are drawn as vector paths and bypass the English string table.
  const svg = readFileSync(symbol, "utf8")
  const body = svg.slice(svg.indexOf("<path"), svg.lastIndexOf("</svg>")).trim()
  if (!svg.includes('viewBox="0 0 100 100"') || !body.startsWith("<path") || body.includes('"###'))
    throw new Error("Unexpected design system symbol")
  const app = path.join(dir, "apps/desktop/src")
  writeFileSync(
    path.join(app, "redcode_brand.rs"),
    `
use rune::{El, Icon, TextStyle, row, icon, text};
use crate::palette::Pal;

static MARK: Icon = Icon {
    name: "redcode-symbol", view: 100.0, body: r###"${body}"###,
};

pub fn wordmark(p: &Pal, size: f32) -> El {
    row().key("redcode-brand").w_full().justify_center().center_y().gap(size*0.28)
        .child(icon(&MARK, size))
        .child(text("Redcode").font(TextStyle::new(size*0.85, 620.0).lh(size*1.10)).color(p.text))
}
`,
  )
  function replace(file: string, pattern: RegExp, replacement: string) {
    const src = readFileSync(file, "utf8")
    if (!pattern.test(src)) throw new Error("Review native branding for " + file)
    writeFileSync(file, src.replace(pattern, replacement))
  }
  replace(path.join(app, "lib.rs"), /^mod app;$/m, "mod app;\nmod redcode_brand;")
  const issues = "https://github.com/reddb-io/redcode/issues"
  replace(
    path.join(app, "shell/view/home/projects.rs"),
    /https:\/\/opencode\.ai\/desktop-feedback/,
    issues + "/new",
  )
  const menu = path.join(app, "shell/menus/app_menu.rs")
  replace(menu, /https:\/\/github\.com\/anomalyco\/opencode\/issues\/new\?template=(feature-request|bug-report)\.yml/g,
    issues + "/new?template=$1.yml")
  replace(
    path.join(app, "shell/view/draft.rs"),
    /\.child\(crate::egg::view::wordmark\([^\n]+/,
    ".child(crate::redcode_brand::wordmark(p, if width < 560.0 { 28.0 } else { 40.0 }))",
  )
  replace(
    path.join(app, "workspace/servers/connect_screen/view.rs"),
    /\/\/\/ 160 pt OpenCode wordmark[^]*?\n\}/,
    "fn brand_wordmark(p: &Pal) -> El {\n    crate::redcode_brand::wordmark(p, 28.0).mb(16.0)\n}",
  )
  replace(
    path.join(dir, "features/settings/src/pages/about.rs"),
    /    let ink = p\.muted;\s+let \(stem, weak\)[^\n]+\s+let wordmark = wordmark\([^\n]+/,
    `    let wordmark = col().items_center().gap(6.0)
        .child(text("Redcode").key("settings-about-wordmark").font(TextStyle::new(26.0, 620.0)).color(p.text))
        .child(credit_line::<H>(p, "settings-about-upstream", "A fork of OpenCode".to_owned(),
            &[("OpenCode".to_owned(), "${upstream.repository.replace(/\.git$/, "")}".to_owned())]).color(p.muted));`,
  )
}

export function prepare(dir: string) {
  const manifest = readFileSync(path.join(dir, "Cargo.toml"), "utf8")
  const pins = manifest.split("\n").filter((line) => line.includes('git = "https://github.com/anomalyco/rune"'))
  if (!pins.length || pins.some((line) => !line.includes('rev = "' + upstream.rune + '"'))) {
    throw new Error("Unexpected Rune revision in the desktop workspace")
  }

  // Rune generates its string table from this manifest. Keep the upstream message keys.
  const locales = path.join(dir, "crates/opencode-i18n/locales")
  const file = path.join(locales, "locales.json")
  const config = JSON.parse(readFileSync(file, "utf8"))
  config.locales = config.locales.filter((locale: { id: string }) => locale.id === "en")
  if (config.locales.length !== 1) throw new Error("Missing English desktop messages")
  writeFileSync(file, JSON.stringify(config, null, 2) + "\n")
  for (const layer of ["official", "rune"]) {
    const source = path.join(locales, layer, "en.json")
    const messages: Record<string, string> = JSON.parse(readFileSync(source, "utf8"))
    for (const [key, value] of Object.entries(messages)) {
      // The trademark and the original contributors belong to the upstream project.
      if (key === "settings.about.trademark") continue
      if (key === "settings.about.writtenByNames" || key === "settings.about.illustratedByNames") {
        messages[key] = "OpenCode " + value.charAt(0).toLowerCase() + value.slice(1)
        continue
      }
      // Provider and account names refer to external services, even in Redcode.
      if (/provider|console|zen|billing|usage|account|auth|\.go\./i.test(key)) continue
      messages[key] = value.replace(/\bOpenCode\b(?! (?:Zen|Go|Console)\b)/g, "Redcode")
    }
    writeFileSync(source, JSON.stringify(messages, null, 2) + "\n")
  }
  copyFileSync(icon, path.join(dir, "apps/desktop/assets/icon-dev/icon.ico"))
  brandDesktop(dir)
}
