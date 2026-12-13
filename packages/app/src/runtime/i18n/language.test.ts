import { describe, expect, test } from "bun:test"
import { createComponent } from "solid-js"
import { render } from "solid-js/web"
import { LanguageProvider, loadInitialLocale, localizedListParts, richTemplateParts } from "./language"

test("starts in English even when a previous version saved another language", async () => {
  const key = "opencode.global.dat:language"
  const previous = localStorage.getItem(key)
  const { lang, dir } = document.documentElement
  const bundles: string[] = []
  localStorage.setItem(key, JSON.stringify({ locale: "fr" }))
  const dispose = render(
    () => createComponent(LanguageProvider, { onNativeTranslations: (bundle) => bundles.push(bundle.locale) }),
    document.createElement("div"),
  )
  try {
    expect(await loadInitialLocale()).toBe("en")
    expect(document.documentElement.lang).toBe("en")
    expect(bundles).toEqual(["en"])
  } finally {
    dispose()
    document.documentElement.lang = lang
    document.documentElement.dir = dir
    if (previous == null) localStorage.removeItem(key)
    else localStorage.setItem(key, previous)
  }
})

describe("rich English messages", () => {
  test("preserves rich slots at either end of a phrase", () => {
    const names = { type: "names" }
    expect(richTemplateParts("Written by {{names}}", { names })).toEqual(["Written by ", names])
    expect(richTemplateParts("{{names}} wrote this", { names })).toEqual([names, " wrote this"])
  })

  test("keeps list elements intact when adding English punctuation", () => {
    const items = [{ id: 1 }, { id: 2 }, { id: 3 }]
    expect(localizedListParts("en", items).filter((part) => typeof part !== "string")).toEqual(items)
  })
})
