import { expect, test } from "bun:test"
import { threadRoute } from "./thread-window"

test("only an exact server session route can seed a new window", () => {
  const route = "/server/c2VydmVy/session/ses_123"
  expect(threadRoute("#" + route)).toBe(route)
  for (const value of ["#/settings", "#https://example.org", "#//other", "#" + route + "?redirect=x", "#" + route + "/.."]) {
    expect(threadRoute(value)).toBeUndefined()
  }
})
