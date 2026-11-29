import { expect, test } from "bun:test"
import { profileKey } from "./profile"

test("browser storage follows the local conversation across ports and never crosses remote accounts or conversations", () => {
  const server = { id: "sidecar", url: "http://127.0.0.1:4096" }
  const session = "ses_profile"
  const local = profileKey(server, session)
  expect(profileKey({ ...server, url: "http://127.0.0.1:5173" }, session)).toBe(local)
  expect(profileKey(server, "ses_other")).not.toBe(local)

  const remote = { id: "remote-a", url: "https://workspace.example.test", username: "alice", password: "example" }
  const key = profileKey(remote, session)
  expect(key).not.toBe(local)
  expect(profileKey({ ...remote, password: "rotated" }, session)).toBe(key)
  expect(profileKey({ ...remote, username: "bob" }, session)).not.toBe(key)
  expect(profileKey({ ...remote, id: "remote-b" }, session)).not.toBe(key)
  expect(profileKey({ ...remote, url: "https://workspace.example.test:8443" }, session)).not.toBe(key)
  expect(profileKey({ id: remote.id, url: remote.url }, session)).not.toBe(key)
})
