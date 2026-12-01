export const DISPLAY_FRACTION_DIGITS = 3

export function displayNumberFormat(locale: string, options?: Intl.NumberFormatOptions) {
  return new Intl.NumberFormat(locale, { ...options, maximumFractionDigits: DISPLAY_FRACTION_DIGITS })
}

export function displayPriceFormat(locale: string, currency?: "USD") {
  const format = displayNumberFormat(locale, currency ? { style: "currency", currency } : undefined).format
  const minimum = 10 ** -DISPLAY_FRACTION_DIGITS
  return (value: number) => (value > 0 && value < minimum ? `<${format(minimum)}` : format(value))
}
