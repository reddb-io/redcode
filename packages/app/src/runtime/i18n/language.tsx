import { flatten, resolveTemplate, translator, type Flatten } from "@solid-primitives/i18n"
import { createEffect, createMemo, type JSX } from "solid-js"
import { createStore } from "solid-js/store"
import { createSimpleContext } from "@opencode/ui/context"
import {
  I18nProvider,
  type UiI18n,
  pluralCategory,
  type UiI18nPluralLookupKey,
  type UiI18nPluralKey,
  type UiPluralCategory,
} from "@opencode/ui/context/i18n"
import en from "@/runtime/i18n/en"
import { dict } from "@opencode/ui/i18n/en"
import {
  createDesktopNativeBundle,
  DESKTOP_NATIVE_ENGLISH,
  type DesktopNativeBundle,
  type DesktopNativeLocale,
} from "@/runtime/i18n/desktop-native"

export type Locale = DesktopNativeLocale

export type Direction = "ltr" | "rtl"

type RawDictionary = typeof en & typeof dict

type Dictionary = Flatten<RawDictionary>

type AppI18nKey = Extract<keyof typeof en, string>

type AppI18nPluralKey = {
  [Key in AppI18nKey]: Key extends `${infer Base}.other` ? (`${Base}.one` extends AppI18nKey ? Base : never) : never
}[AppI18nKey]

type PluralKey = AppI18nPluralKey | UiI18nPluralKey

type AppI18nPluralLookupKey = `${AppI18nPluralKey}.${UiPluralCategory}`

type TranslationKey<Key extends Extract<keyof Dictionary, string>> = Key extends
  | AppI18nPluralLookupKey
  | UiI18nPluralLookupKey
  ? never
  : Key

export function richTemplateParts<Value>(template: string, params: Record<string, Value>) {
  return template
    .split(/({{\s*[^}]+?\s*}})/g)
    .filter(Boolean)
    .map((part) => {
      const match = part.match(/^{{\s*([^}]+?)\s*}}$/)

      if (!match) return part

      return params[match[1]] ?? ""
    })
}

export function localizedListParts<Value>(locale: string, items: readonly Value[]) {
  return new Intl.ListFormat(locale, { style: "long", type: "conjunction" })
    .formatToParts(items.map((_, index) => String(index)))
    .map((part) => (part.type === "element" ? items[Number(part.value)] : part.value))
}

const base = flatten({ ...en, ...dict })

export function loadInitialLocale(): Promise<Locale> {
  return Promise.resolve("en")
}

export const { use: useLanguage, provider: LanguageProvider } = createSimpleContext({
  name: "Language",
  gate: false,
  init: (props: { locale?: Locale; onNativeTranslations?: (bundle: DesktopNativeBundle) => void }) => {
    const locale = (): Locale => "en"
    const intl = () => "en"
    const [layout, setLayout] = createStore({ direction: undefined as Direction | undefined })
    const direction = createMemo(() => layout.direction ?? "ltr")

    const layoutLocale = createMemo(() => {
      if (!layout.direction) return intl()

      // Kobalte derives menu direction from locale rather than accepting a direction override.
      return layout.direction === "rtl" ? "ar" : "en"
    })

    const t = translator(() => base, resolveTemplate) as <Key extends Extract<keyof Dictionary, string>>(
      key: TranslationKey<Key>,
      params?: Record<string, string | number | boolean>,
    ) => string

    const pluralForm = (
      key: PluralKey,
      category: UiPluralCategory,
      params?: Record<string, string | number | boolean>,
    ) => {
      const current = base as Record<string, string>
      const candidate = `${key}.${category}`
      const fallback = `${key}.other`

      return resolveTemplate(current[candidate] ?? current[fallback] ?? fallback, params)
    }

    const plural = (key: PluralKey, count: number, params?: Record<string, string | number | boolean>) =>
      pluralForm(key, pluralCategory(intl(), count), { ...params, count })

    const tDynamic = <Key extends Extract<keyof Dictionary, string>>(
      _key: TranslationKey<Key>,
      source: string,
      params?: Record<string, string | number | boolean>,
    ) => resolveTemplate(source, params)

    const rich = <Key extends Extract<keyof Dictionary, string>, Value>(
      key: TranslationKey<Key>,
      params: Record<string, Value>,
    ) => {
      const current = base as Record<string, string>

      return richTemplateParts(current[key] ?? key, params)
    }

    const list = (items: readonly JSX.Element[]) => localizedListParts(intl(), items)

    createEffect(() => {
      if (typeof document !== "object") return
      document.documentElement.lang = intl()
      document.documentElement.dir = direction()
    })

    createEffect(() => {
      props.onNativeTranslations?.(createDesktopNativeBundle("en", (key) => base[key] ?? DESKTOP_NATIVE_ENGLISH[key]))
    })

    return {
      ready: () => true,
      locale,
      intl,
      direction,
      layoutLocale,
      t,
      tDynamic,
      plural,
      pluralForm,
      rich,
      list,
      setDirection(next: Direction) {
        setLayout("direction", next === "ltr" ? undefined : next)
      },
    }
  },
})

export function UiI18nBridge(props: { children?: JSX.Element }) {
  const language = useLanguage()

  return (
    <I18nProvider
      value={{
        locale: language.intl,
        layoutLocale: language.layoutLocale,
        t: language.t as UiI18n["t"],
        plural: language.plural,
        pluralForm: language.pluralForm,
      }}
    >
      {props.children}
    </I18nProvider>
  )
}
