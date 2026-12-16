import fs from "node:fs/promises"
import { createRequire } from "node:module"
import path from "node:path"
import { pathToFileURL } from "node:url"
import { expect, test } from "bun:test"
import { EditorNavigate } from "@opencode/schema/filesystem"
import { renamePreview } from "../src/handlers/editor-navigate"
import { editorTargets } from "../src/handlers/editor-search"
import { Effect, Schedule, Schema } from "effect"
import { tmpdirScoped } from "../../core/test/fixture/tmpdir"
import { it } from "../../core/test/lib/effect"
import { startServer } from "./fixture/server"

it.live(
  "live checks invalidate cached TypeScript diagnostics between successive unsaved edits",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      // Launch the workspace's pinned TypeScript binary directly so the fixture
      // owns the language server process on Windows as well as on Unix.
      const native = createRequire(import.meta.resolve("@typescript/native-preview/package.json"))
      const pkg = native.resolve(`@typescript/native-preview-${process.platform}-${process.arch}/package.json`)
      const executable = path.join(path.dirname(pkg), "lib", process.platform === "win32" ? "tsgo.exe" : "tsgo")
      const lsp = {
        typescript: { disabled: true },
        oxlint: { disabled: true },
        eslint: { disabled: true },
        biome: { disabled: true },
        native: { command: [executable, "--lsp", "--stdio"], extensions: [".ts"] },
      }
      const config = path.join(tmp.path, "config")
      yield* Effect.promise(() => Bun.write(path.join(config, "opencode.json"), JSON.stringify({ lsp })))
      const server = yield* startServer(config)
      yield* Effect.promise(async () => {
        const directory = path.join(tmp.path, "workspace")
        await fs.mkdir(directory)
        const file = path.join(directory, "main.ts")
        const text = "export const price: number = 5\n"
        await fs.writeFile(file, text)
        const other = path.join(directory, "use.ts")
        const original = "import { price } from './main'\r\nexport const total = price * 2\r\n"
        await fs.writeFile(other, original)
        await fs.writeFile(path.join(directory, "tsconfig.json"), "{}")
        const url = new URL("/api/experimental/fs/editor-check", server.base)
        url.searchParams.set("location[directory]", directory)
        const check = async (value: string) => {
          const res = await fetch(url, {
            method: "POST",
            headers: { ...server.headers, "content-type": "application/json" },
            body: JSON.stringify({ path: "main.ts", text: `// 🚀\nexport const price: number = ${value}\n` }),
          })
          expect(res.status).toBe(200)
          return (await res.json()).data
        }
        const bad = await check("'wrong'")
        expect(bad.status).toBe("ready")
        expect(bad.items[0].line).toBe(2)
        expect(bad.items[0].severity).toBe("error")
        expect(await check("42")).toEqual({ status: "ready", items: [], truncated: false })
        expect((await check("false")).items[0].message).not.toBe(bad.items[0].message)
        expect(await check("0")).toEqual({ status: "ready", items: [], truncated: false })
        const snapshot = "import { price } from './main'\n/* 🚀 */ export const total = price * 3\n"
        url.pathname = "/api/experimental/fs/editor-navigate"
        const navigate = async (operation: string, name?: string, declaration = false) => {
          const response = await fetch(url, {
            method: "POST",
            headers: { ...server.headers, "content-type": "application/json" },
            body: JSON.stringify(
              declaration
                ? { path: "main.ts", text, line: 1, character: 14, operation, name }
                : {
                    path: "use.ts",
                    text: snapshot,
                    line: 2,
                    character: snapshot.split("\n")[1].indexOf("price") + 1,
                    operation,
                    name,
                  },
            ),
          })
          expect(response.status).toBe(200)
          return (await response.json()).data
        }
        const definition = await navigate("definition")
        expect(definition.items[0]).toMatchObject({ path: "main.ts", line: 1, character: 13 })
        expect((await navigate("references")).items).toHaveLength(3)
        expect((await navigate("hover")).hover).toContain("price")
        const alias = await navigate("rename", "unitCost")
        expect(alias.edits[0].text).toContain("unitCost * 3")
        const rename = await navigate("rename", "unitCost", true)
        expect(rename.status).toBe("ready")
        expect(rename.edits).toHaveLength(2)
        expect(rename.edits).toContainEqual({
          path: "use.ts",
          original,
          text: original.replaceAll("price", "unitCost").replaceAll("\r\n", "\n"),
          count: 2,
        })
        expect(rename.edits).toContainEqual({
          path: "main.ts",
          original: text,
          text: text.replace("price", "unitCost"),
          count: 1,
        })
        expect((await navigate("rename", "not a name")).status).toBe("unsupported")
        expect(await fs.readFile(other, "utf8")).toBe(original)
        expect(await fs.readFile(file, "utf8")).toBe(text)
      })
    }),
  90_000,
)

test("rename blocks the whole edit when a range, version or target is unsafe", async () => {
  const root = path.resolve("project")
  const uri = pathToFileURL(path.join(root, "a.ts")).href
  const input = Schema.decodeUnknownSync(EditorNavigate)({
    path: "a.ts",
    text: "🚀 foo",
    line: 1,
    character: 3,
    operation: "rename",
    name: "bar",
  })
  const edit = (character: number) => ({
    range: { start: { line: 0, character }, end: { line: 0, character: 6 } },
    newText: "bar",
  })
  const change = { textDocument: { uri, version: 2 }, edits: [edit(3)] }
  const valid = await renamePreview(root, input, { documentChanges: [change] }, 2)
  expect(valid.edits).toEqual([{ path: "a.ts", original: "🚀 foo", text: "🚀 bar", count: 1 }])
  for (const value of [
    { documentChanges: [change, { kind: "delete", uri }] },
    { documentChanges: [{ ...change, textDocument: { uri, version: 1 } }] },
    { changes: { [uri]: [edit(1)] } },
    { changes: { [uri]: [edit(3), edit(4)] } },
    { changes: { [uri]: [edit(3)], [pathToFileURL(path.resolve("other.ts")).href]: [edit(3)] } },
  ]) {
    const result = await renamePreview(root, input, value, 2)
    expect(result.status).toBe("unsupported")
    expect(result.edits).toEqual([])
  }
})

test("editor targets normalize nested and workspace symbols without leaking unrelated paths", () => {
  const root = path.resolve("project")
  const file = path.join(root, "src/a #%.ts")
  const targets = editorTargets(root)
  const range = { start: { line: 1, character: 0 } }
  targets.symbols(
    [{ name: "Outer", range, children: [{ name: "Inner", selectionRange: { start: { line: 3 } } }] }],
    file,
  )
  targets.symbols([
    { name: "Workspace", location: { uri: pathToFileURL(file).href, range } },
    { name: "Outside", location: { uri: pathToFileURL(path.resolve("other.ts")).href, range } },
    { name: "Remote", location: { uri: "https://example.org/file.ts", range } },
    { name: "No position", location: { uri: pathToFileURL(file).href } },
    { name: "Invalid", range: { start: { line: -1 } } },
  ])
  expect(targets.result().items).toEqual([
    { path: "src/a #%.ts", line: 2, label: "Outer" },
    { path: "src/a #%.ts", line: 4, label: "Inner" },
    { path: "src/a #%.ts", line: 2, label: "Workspace" },
  ])
  for (let i = 0; i < 120; i++) targets.add(file, i + 1, "line")
  expect(targets.result().items).toHaveLength(100)
  expect(targets.result().truncated).toBe(true)
})

it.live(
  "editor search finds saved workspace content and rejects unrelated LSP targets",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      const command = [process.execPath, path.resolve(import.meta.dir, "../../core/test/fixture/editor-lsp.ts")]
      yield* Effect.promise(() =>
        Bun.write(
          path.join(tmp.path, "config", "opencode.json"),
          JSON.stringify({ lsp: { reviewFixture: { command, extensions: [".rctest"] } } }),
        ),
      )
      const server = yield* startServer(path.join(tmp.path, "config"))
      yield* Effect.promise(async () => {
        const directory = path.join(tmp.path, "workspace")
        await fs.mkdir(directory)
        await fs.writeFile(path.join(directory, "search-me.ts"), "header\nlet v = 'a[Z]'\nlet w = 'az'\n")
        const url = new URL("/api/experimental/fs/editor-search", server.base)
        url.searchParams.set("location[directory]", directory)
        const search = async (kind: string, query: string, file?: string) => {
          const response = await fetch(url, {
            method: "POST",
            headers: { ...server.headers, "content-type": "application/json" },
            body: JSON.stringify({ kind, query, path: file }),
          })
          expect(response.status).toBe(200)
          return (await response.json()).data
        }
        const matches = await search("text", "a[z]")
        expect(matches.status).toBe("ready")
        expect(matches.items).toEqual([{ path: "search-me.ts", line: 2, label: "let v = 'a[Z]'" }])
        expect((await search("files", "")).items).toEqual([{ path: "search-me.ts", line: 1, label: "" }])
        expect((await search("files", "search-me")).items[0]?.path).toBe("search-me.ts")
        expect((await search("text", "")).items).toEqual([])
        expect((await search("outline", "", "../other.ts")).status).toBe("unavailable")
        expect((await search("problems", "", "missing.ts")).status).toBe("unavailable")
        const file = "editor #1.rctest"
        await fs.writeFile(path.join(directory, file), "// 🚀\nfn entry() {}\n")
        const check = async (text: string, target = file) => {
          const endpoint = new URL(url)
          endpoint.pathname = "/api/experimental/fs/editor-check"
          const response = await fetch(endpoint, {
            method: "POST",
            headers: { ...server.headers, "content-type": "application/json" },
            body: JSON.stringify({ path: target, text }),
          })
          expect(response.status).toBe(200)
          return (await response.json()).data
        }
        const broken = "// 🚀\nfn broken() {}\n"
        const clean = "// 🚀\nfn fixed() {}\n"
        const [a, b] = await Promise.all([check(broken), check(clean)])
        expect(a).toEqual({
          status: "ready",
          items: [{ line: 2, message: "Unknown binding", severity: "error" }],
          truncated: false,
        })
        expect(b).toEqual({ status: "ready", items: [], truncated: false })
        expect((await check(clean, "../other.rctest")).status).toBe("unavailable")
        expect((await check("\0")).status).toBe("unavailable")
        expect((await check("x".repeat(524289))).status).toBe("unavailable")
        expect(await fs.readFile(path.join(directory, file), "utf8")).toBe("// 🚀\nfn entry() {}\n")
        const expected = [{ path: file, line: 2, label: "entry" }]
        expect((await search("outline", "", file)).items).toEqual(expected)
        expect((await search("symbols", "ent")).items).toEqual(expected)
        expect((await search("problems", "", file)).items).toEqual([
          { path: file, line: 2, label: "Warning · Unused entry" },
        ])
      })
    }),
  90_000,
)

it.live(
  "review saves compare exact bytes, preserve BOM and CRLF and serialize concurrent writers",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      const server = yield* startServer(path.join(tmp.path, "config"))
      yield* Effect.promise(async () => {
        const directory = path.join(tmp.path, "workspace")
        const name = "review #100%.ts"
        const file = path.join(directory, name)
        const original = "\uFEFFfirst\r\nsecond\r\n"
        await fs.mkdir(directory)
        await fs.writeFile(file, original)
        const url = new URL("/api/experimental/fs/review-save", server.base)
        url.searchParams.set("location[directory]", directory)
        const save = async (text: string, base = original, target = name) => {
          const result = await fetch(url, {
            method: "POST",
            headers: { ...server.headers, "content-type": "application/json" },
            body: JSON.stringify({ path: target, original: base, text }),
          })
          expect(result.status).toBe(200)
          return (await result.json()).data.status
        }

        expect(await save("draft", original.slice(1))).toBe("conflict")
        expect(await save("draft", original, "../outside.ts")).toBe("unavailable")
        expect(await save("draft", original, file)).toBe("unavailable")
        expect(await save("draft", original, "missing.ts")).toBe("unavailable")
        expect(await save("draft\0")).toBe("unavailable")
        expect(await save("draft", "a\r\nb\n")).toBe("unavailable")
        expect(await fs.readFile(file, "utf8")).toBe(original)
        const results = await Promise.all([save("left\n🚀\n"), save("right\n🚀\n")])
        expect(results.toSorted()).toEqual(["conflict", "saved"])
        const winner = results[0] === "saved" ? "left" : "right"
        const saved = "\uFEFF" + winner + "\r\n🚀\r\n"
        expect(await fs.readFile(file, "utf8")).toBe(saved)
        expect(await save(winner + "\n🚀\n")).toBe("saved")
        const external = saved.replace("🚀", "🧪")
        await fs.writeFile(file, external)
        expect(await save("replace", saved)).toBe("conflict")
        expect(await fs.readFile(file, "utf8")).toBe(external)
        expect(await fs.readdir(directory)).toEqual([name])
      })
    }),
  60_000,
)

it.live(
  "browsing parents and siblings reuses the current Location and its MCP process",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      const current = path.join(tmp.path, "root", "current")
      const starts = path.join(tmp.path, "starts")
      yield* Effect.promise(async () => {
        await fs.mkdir(current, { recursive: true })
        await fs.mkdir(path.join(tmp.path, "root", ".git"))
        await fs.mkdir(path.join(tmp.path, "root", "sibling", "nested"), { recursive: true })
        await fs.writeFile(path.join(tmp.path, "root", "sibling", "file.txt"), "outside")
        await fs.writeFile(starts, "")
        await fs.writeFile(
          path.join(tmp.path, "root", "opencode.json"),
          JSON.stringify({
            mcp: {
              servers: {
                filesystem: {
                  type: "local",
                  command: [process.execPath, path.join(import.meta.dir, "fixture", "mcp-starts.cjs"), starts],
                },
              },
            },
          }),
        )
      })
      const server = yield* startServer(path.join(tmp.path, "config"))
      const list = (directory: string) =>
        Effect.promise(async () => {
          const url = new URL("/api/fs/list", server.base)
          url.searchParams.set("location[directory]", current)
          url.searchParams.set("path", directory)
          const response = await fetch(url, { headers: server.headers })
          expect(response.status).toBe(200)
          const result = await response.json()
          expect(result.location.directory).toBe(current)
          return result.data
        })
      const loaded = Effect.promise(async () => {
        const response = await fetch(new URL("/api/debug/location", server.base), { headers: server.headers })
        expect(response.status).toBe(200)
        return response.json()
      })
      const count = Effect.promise(
        async () => (await fs.readFile(starts, "utf8")).trim().split("\n").filter(Boolean).length,
      )

      yield* list(".")
      expect(yield* loaded).toEqual([{ directory: current }])
      expect(
        yield* count.pipe(
          Effect.repeat({ while: (n) => n === 0, schedule: Schedule.spaced("25 millis") }),
          Effect.timeout("5 seconds"),
        ),
      ).toBe(1)

      yield* list("..")
      const sibling = yield* list("../sibling")
      expect(sibling).toEqual([
        { path: path.join("..", "sibling", "nested") + path.sep, type: "directory" },
        { path: path.join("..", "sibling", "file.txt"), type: "file" },
      ])
      expect(yield* list(path.join(tmp.path, "root", "sibling"))).toEqual(sibling)
      yield* list("../sibling/nested")
      yield* list("../sibling")
      expect(yield* loaded).toEqual([{ directory: current }])
      expect(yield* count).toBe(1)
    }),
  15_000,
)

it.live(
  "sandboxes repository documents on full, partial, head and cached reads",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      const current = path.join(tmp.path, "project")
      const document = "<!doctype html><title>Preview</title><p>Repository document</p>"
      yield* Effect.promise(async () => {
        await fs.mkdir(current)
        await Bun.write(path.join(current, "page.html"), document)
        await Bun.write(path.join(current, "image.svg"), '<svg xmlns="http://www.w3.org/2000/svg"/>')
      })
      const server = yield* startServer(path.join(tmp.path, "config"))
      const request = (name: string, init?: BunFetchRequestInit) =>
        Effect.promise(() => {
          const url = new URL(`/api/fs/read/${name}`, server.base)
          url.searchParams.set("location[directory]", current)
          return fetch(url, { ...init, headers: { ...server.headers, ...init?.headers } })
        })
      const full = yield* request("page.html")
      expect(full.status).toBe(200)
      expect(full.headers.get("content-type")).toBe("text/plain; charset=utf-8")
      expect(full.headers.get("content-disposition")).toBe(
        `attachment; filename="page.html"; filename*=UTF-8''page.html`,
      )
      expect(full.headers.get("content-security-policy")).toBe(
        "default-src 'none'; img-src 'self'; media-src 'self'; sandbox",
      )
      expect(full.headers.get("x-content-type-options")).toBe("nosniff")
      expect(yield* Effect.promise(() => full.text())).toBe(document)
      const etag = full.headers.get("etag")
      if (!etag) return yield* Effect.die(new Error("Missing ETag"))

      yield* Effect.forEach(
        [
          { name: "image.svg", init: {}, status: 200 },
          { name: "page.html", init: { method: "HEAD" }, status: 200 },
          { name: "page.html", init: { headers: { Range: "bytes=0-14" } }, status: 206 },
          { name: "page.html", init: { headers: { "If-None-Match": etag } }, status: 304 },
          { name: "page.html", init: { headers: { Range: "bytes=999-" } }, status: 416 },
        ],
        (entry) =>
          Effect.gen(function* () {
            const response = yield* request(entry.name, entry.init)
            expect(response.status).toBe(entry.status)
            expect(response.headers.get("content-security-policy")).toBe(
              "default-src 'none'; img-src 'self'; media-src 'self'; sandbox",
            )
            expect(response.headers.get("content-disposition")).toContain(`filename="${entry.name}"`)
            expect(response.headers.get("x-content-type-options")).toBe("nosniff")
            const body = yield* Effect.promise(() => response.text())
            if (entry.status === 206) expect(body).toBe(document.slice(0, 15))
            if (entry.status === 304 || entry.init.method === "HEAD") expect(body).toBe("")
          }),
      )
    }),
  15_000,
)

it.live(
  "streams files with Range, conditional requests, confinement, and multi-megabyte byte integrity",
  () =>
    Effect.gen(function* () {
      const tmp = yield* tmpdirScoped()
      const current = path.join(tmp.path, "project")
      const outside = path.join(tmp.path, "outside")
      const largeBytes = Uint8Array.from({ length: 4 * 1024 * 1024 + 321 }, (_, i) => (i * 31 + (i >> 8)) & 0xff)

      yield* Effect.promise(async () => {
        await fs.mkdir(path.join(current, "nested"), { recursive: true })
        await fs.mkdir(outside, { recursive: true })
        await fs.writeFile(path.join(current, "clip.mp4"), "0123456789")
        await fs.writeFile(path.join(current, "empty.bin"), "")
        await fs.writeFile(path.join(current, "large.mp4"), largeBytes)
        await fs.writeFile(path.join(current, "notes.txt"), "compressible ".repeat(1024))
        await fs.writeFile(path.join(outside, "secret.txt"), "secret")
        await fs.symlink(outside, path.join(current, "escape-link"), "junction")
      })

      const server = yield* startServer(path.join(tmp.path, "config"))
      const readUrl = (relativePath: string) => {
        const url = new URL(`/api/fs/read/${relativePath}`, server.base)
        url.searchParams.set("location[directory]", current)
        return url
      }
      const request = (relativePath: string, init?: BunFetchRequestInit) =>
        Effect.promise(() =>
          fetch(readUrl(relativePath), {
            ...init,
            headers: {
              ...server.headers,
              ...init?.headers,
            },
          }),
        )

      // 1. Full 200 read headers and body
      const full = yield* request("clip.mp4")
      expect(full.status).toBe(200)
      expect(full.headers.get("accept-ranges")).toBe("bytes")
      expect(full.headers.get("content-length")).toBe("10")
      expect(full.headers.get("content-type")).toBe("video/mp4")
      expect(full.headers.get("content-disposition")).toContain('filename="clip.mp4"')
      expect(full.headers.get("content-encoding")).toBeNull()
      expect(full.headers.get("cache-control")).toBe("no-cache, no-transform")
      const etag = full.headers.get("etag")
      const lastModified = full.headers.get("last-modified")
      expect(etag).toMatch(/^W\/"[0-9a-f]+-[0-9a-f]+"$/)
      expect(lastModified).toBeTruthy()
      expect(yield* Effect.promise(() => full.text())).toBe("0123456789")

      // 2. HEAD probe (and HEAD with Range ignores Range)
      const head = yield* request("clip.mp4", { method: "HEAD", headers: { Range: "bytes=0-3" } })
      expect(head.status).toBe(200)
      expect(head.headers.get("accept-ranges")).toBe("bytes")
      expect(head.headers.get("content-length")).toBe("10")
      expect(head.headers.get("content-type")).toBe("video/mp4")
      expect(head.headers.get("content-disposition")).toContain('filename="clip.mp4"')
      expect(head.headers.get("content-range")).toBeNull()
      expect(head.headers.get("etag")).toBe(etag)
      expect(head.headers.get("last-modified")).toBe(lastModified)
      expect(yield* Effect.promise(() => head.text())).toBe("")

      // 3. Explicit, open-ended, clamped, and suffix Range forms -> 206 Partial Content
      yield* Effect.forEach(
        [
          ["bytes=0-0", "0", "bytes 0-0/10"],
          ["bytes=2-5", "2345", "bytes 2-5/10"],
          ["bytes=7-99", "789", "bytes 7-9/10"],
          ["bytes=6-", "6789", "bytes 6-9/10"],
          ["bytes=-3", "789", "bytes 7-9/10"],
          ["bytes=-99", "0123456789", "bytes 0-9/10"],
        ] as const,
        ([range, expectedBody, expectedContentRange]) =>
          Effect.gen(function* () {
            const partial = yield* request("clip.mp4", { headers: { Range: range } })
            expect({ range, status: partial.status }).toEqual({ range, status: 206 })
            expect(partial.headers.get("accept-ranges")).toBe("bytes")
            expect(partial.headers.get("content-range")).toBe(expectedContentRange)
            expect(partial.headers.get("content-length")).toBe(String(expectedBody.length))
            expect(partial.headers.get("content-type")).toBe("video/mp4")
            expect(partial.headers.get("content-disposition")).toContain('filename="clip.mp4"')
            expect(partial.headers.get("cache-control")).toBe("no-cache, no-transform")
            expect(partial.headers.get("etag")).toBe(etag)
            expect(partial.headers.get("last-modified")).toBe(lastModified)
            expect(yield* Effect.promise(() => partial.text())).toBe(expectedBody)
          }),
      )

      // 4. Unsatisfiable Range -> 416 with Content-Range: bytes */size
      yield* Effect.forEach(
        [
          ["clip.mp4", "bytes=10-12", 10],
          ["clip.mp4", "bytes=10-", 10],
          ["clip.mp4", "bytes=5-2", 10],
          ["clip.mp4", "bytes=-0", 10],
          ["empty.bin", "bytes=0-0", 0],
        ] as const,
        ([file, range, total]) =>
          Effect.gen(function* () {
            const unsatisfiable = yield* request(file, { headers: { Range: range } })
            expect({ file, range, status: unsatisfiable.status }).toEqual({ file, range, status: 416 })
            expect(unsatisfiable.headers.get("content-range")).toBe(`bytes */${total}`)
            expect(yield* Effect.promise(() => unsatisfiable.text())).toBe("")
          }),
      )

      // 5. Multi-range and malformed Range headers fall back to full 200
      yield* Effect.forEach(
        ["bytes=0-1, 4-5", "items=0-3", "bytes=", "bytes=-", "bytes=abc-def", "bytes=0-1-2"] as const,
        (range) =>
          Effect.gen(function* () {
            const fallback = yield* request("clip.mp4", { headers: { Range: range } })
            expect({ range, status: fallback.status }).toEqual({ range, status: 200 })
            expect(fallback.headers.get("content-range")).toBeNull()
            expect(fallback.headers.get("content-length")).toBe("10")
            expect(yield* Effect.promise(() => fallback.text())).toBe("0123456789")
          }),
      )

      // 6. Conditional requests: If-None-Match & If-Modified-Since -> 304 Not Modified
      if (!etag || !lastModified) return yield* Effect.die(new Error("Missing ETag or Last-Modified"))
      const strongEtag = etag.slice(2)
      yield* Effect.forEach(
        [
          ["If-None-Match", etag],
          ["If-None-Match", strongEtag],
          ["If-None-Match", `"other", ${etag}`],
          ["If-None-Match", "*"],
          ["If-Modified-Since", lastModified],
        ] as const,
        ([header, value]) =>
          Effect.gen(function* () {
            const notModified = yield* request("clip.mp4", { headers: { [header]: value } })
            expect(notModified.status).toBe(304)
            expect(notModified.headers.get("etag")).toBe(etag)
            expect(notModified.headers.get("last-modified")).toBe(lastModified)
            expect(notModified.headers.get("cache-control")).toBe("no-cache, no-transform")
            expect(yield* Effect.promise(() => notModified.text())).toBe("")
          }),
      )

      const modifiedSincePast = yield* request("clip.mp4", {
        headers: { "If-Modified-Since": "Wed, 01 Jan 2020 00:00:00 GMT" },
      })
      expect(modifiedSincePast.status).toBe(200)
      expect(yield* Effect.promise(() => modifiedSincePast.text())).toBe("0123456789")

      // Mismatched If-None-Match takes precedence over matching If-Modified-Since
      const mismatchIfNoneMatch = yield* request("clip.mp4", {
        headers: { "If-None-Match": 'W/"mismatch"', "If-Modified-Since": lastModified },
      })
      expect(mismatchIfNoneMatch.status).toBe(200)
      expect(yield* Effect.promise(() => mismatchIfNoneMatch.text())).toBe("0123456789")

      // 7. If-Range matching -> 206; If-Range mismatch -> full 200
      yield* Effect.forEach([etag, strongEtag, lastModified], (ifRange) =>
        Effect.gen(function* () {
          const matchedRange = yield* request("clip.mp4", {
            headers: { Range: "bytes=1-4", "If-Range": ifRange },
          })
          expect(matchedRange.status).toBe(206)
          expect(matchedRange.headers.get("content-range")).toBe("bytes 1-4/10")
          expect(yield* Effect.promise(() => matchedRange.text())).toBe("1234")
        }),
      )

      yield* Effect.forEach(['W/"stale"', '"stale"', "Wed, 01 Jan 2020 00:00:00 GMT", "not-a-date"], (ifRange) =>
        Effect.gen(function* () {
          const mismatchedRange = yield* request("clip.mp4", {
            headers: { Range: "bytes=1-4", "If-Range": ifRange },
          })
          expect(mismatchedRange.status).toBe(200)
          expect(mismatchedRange.headers.get("content-range")).toBeNull()
          expect(mismatchedRange.headers.get("content-length")).toBe("10")
          expect(yield* Effect.promise(() => mismatchedRange.text())).toBe("0123456789")
        }),
      )

      // 8. Confinement enforced (404 FileNotFoundError instead of 500)
      yield* Effect.forEach(["..%2Foutside%2Fsecret.txt", "escape-link/secret.txt", "nested"], (forbiddenPath) =>
        Effect.gen(function* () {
          const escaped = yield* request(forbiddenPath)
          expect({ forbiddenPath, status: escaped.status }).toEqual({ forbiddenPath, status: 404 })
          expect(yield* Effect.promise(() => escaped.json())).toMatchObject({
            _tag: "FileNotFoundError",
          })
        }),
      )

      // 9. Compressible files keep their exact Content-Length instead of being gzipped
      const text = yield* request("notes.txt", { headers: { "Accept-Encoding": "gzip" }, decompress: false })
      expect(text.status).toBe(200)
      expect(text.headers.get("content-encoding")).toBeNull()
      expect(text.headers.get("content-length")).toBe(String("compressible ".length * 1024))
      expect(yield* Effect.promise(() => text.text())).toBe("compressible ".repeat(1024))

      // 10. Multi-megabyte file streams byte-for-byte on full read and range slice
      const fullLarge = yield* request("large.mp4")
      expect(fullLarge.status).toBe(200)
      expect(fullLarge.headers.get("content-length")).toBe(String(largeBytes.length))
      const fullLargeReceived = new Uint8Array(yield* Effect.promise(() => fullLarge.arrayBuffer()))
      expect(fullLargeReceived.length).toBe(largeBytes.length)
      expect(Buffer.compare(fullLargeReceived, largeBytes)).toBe(0)

      const sliceStart = 1024 * 1024 + 17
      const sliceEnd = 2 * 1024 * 1024 + 519
      const partialLarge = yield* request("large.mp4", {
        headers: { Range: `bytes=${sliceStart}-${sliceEnd}` },
      })
      expect(partialLarge.status).toBe(206)
      expect(partialLarge.headers.get("content-range")).toBe(`bytes ${sliceStart}-${sliceEnd}/${largeBytes.length}`)
      expect(partialLarge.headers.get("content-length")).toBe(String(sliceEnd - sliceStart + 1))
      const partialLargeReceived = new Uint8Array(yield* Effect.promise(() => partialLarge.arrayBuffer()))
      expect(Buffer.compare(partialLargeReceived, largeBytes.subarray(sliceStart, sliceEnd + 1))).toBe(0)
    }),
  15_000,
)

it.live("opens no file for HEAD and closes it when a download is aborted", () =>
  Effect.gen(function* () {
    if (process.platform !== "linux" && process.platform !== "darwin") return
    const tmp = yield* tmpdirScoped()
    const file = path.join(tmp.path, "large.bin")
    yield* Effect.promise(() => fs.writeFile(file, new Uint8Array(32 * 1024 * 1024)))
    const real = yield* Effect.promise(() => fs.realpath(file))
    const server = yield* startServer(path.join(tmp.path, "config"))
    const url = new URL("/api/fs/read/large.bin", server.base)
    url.searchParams.set("location[directory]", tmp.path)
    const openHandles = Effect.promise(async () => {
      if (process.platform === "darwin")
        return Bun.spawnSync(["lsof", "-p", String(process.pid), "-Fn"])
          .stdout.toString()
          .split("\n")
          .filter((line) => line === `n${real}`).length
      const fds = await fs.readdir("/proc/self/fd")
      const targets = await Promise.all(fds.map((fd) => fs.readlink(`/proc/self/fd/${fd}`).catch(() => "")))
      return targets.filter((target) => target === real).length
    })

    const head = yield* Effect.promise(() => fetch(url, { method: "HEAD", headers: server.headers }))
    expect(head.status).toBe(200)
    expect(head.headers.get("content-length")).toBe(String(32 * 1024 * 1024))
    expect(yield* openHandles).toBe(0)

    const controller = new AbortController()
    const download = yield* Effect.promise(() => fetch(url, { headers: server.headers, signal: controller.signal }))
    const reader = download.body?.getReader()
    yield* Effect.promise(async () => reader?.read())
    expect(yield* openHandles).toBe(1)
    controller.abort()
    expect(
      yield* openHandles.pipe(
        Effect.repeat({ until: (count) => count === 0, schedule: Schedule.spaced("25 millis") }),
        Effect.timeout("5 seconds"),
      ),
    ).toBe(0)
  }),
)
