import type { Locator, Page } from "@playwright/test"

export function selectTrigger(scope: Locator | Page, label: string) {
  const escaped = label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
  return scope.getByRole("button", { name: new RegExp(", " + escaped + "(?:, required)?$") })
}

export async function chooseOption(page: Page, scope: Locator | Page, label: string, ...options: string[]) {
  await selectTrigger(scope, label).click()
  const popup = page.getByRole("dialog", { name: label, exact: true })
  for (const option of options)
    await popup.getByRole("option").getByText(option, { exact: true }).click()
  if (options.length > 1) await page.keyboard.press("Escape")
}
