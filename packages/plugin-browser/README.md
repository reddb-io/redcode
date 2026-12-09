# Browser plugin

`@opencode/plugin-browser` exposes the desktop browser through Code Mode.
The server owns tools, invocation scope, and permissions; the desktop owns tabs,
CDP, captured traffic, evaluations, and capture files. Core only registers the
plugin. Neither endpoint imports the other's implementation.

The plugin registers the upstream-compatible `browser` skill through `ctx.skill.transform`.
A request such as “Check the configured directory on the dashboard, apply the Active filter and tell me how many items remain” should lead to a tab inspection, a filter action and a verified result in the conversation.
Direct tools return the observed page in their text content. Code Mode reads the same structured result.
Codex and Claude harness runs use their explicitly bound Computer Use host and its advertised tools.

```js
const state = await tools.browser.tabs.list({})
const reusable = state.tabs.find((tab) => tab.url === "about:blank" || tab.url === "https://example.com/")
const tab = reusable
  ? await tools.browser.navigate({ tabID: reusable.id, url: "https://example.com" })
  : await tools.browser.tabs.open({ url: "https://example.com" })
return await tools.browser.snapshot({ tabID: tab.id })
```

List tabs first and reuse a suitable tab with `navigate` when moving to another page or subject. Keep a separate tab for intentional comparisons, references still in use, or an explicit user request. Preserve unfinished user forms and unrelated work. Close agent-created tabs when their work is finished and they are no longer needed. `tabs.open` deliberately creates a separate tab; it does not silently replace another page.

Desktop links to a URL already open in the same session focus its existing tab. Right-click a workbench tab to close it, other tabs, all tabs, or tabs to its left/right in that group; fixed tabs are preserved. Closing a browser tab cancels its pending operations and disposes its native page and associated resources.

All page operations require a `tabID` returned by `browser.tabs.open/list`.
Focus selects the visible Review tab, not an implicit command target. Discover
current signatures with `search({ namespace: "browser" })`.
Screenshots require a focused, visible tab; call `browser.tabs.focus` first.

## Tools

- Tabs: `tabs.list`, `tabs.open`, `tabs.focus`, `tabs.close`.
- Navigation: `navigate`, `back`, `forward`, `reload`, `stop`, `frames`.
- Observation: `snapshot`, `find`, `evaluate`, `wait`, `screenshot`.
- Input: `click`, `hover`, `drag`, `fill`, `fill_form`, `select`, `check`, `press`, `scroll`, `dialog`.
- Files: `files.upload`, `files.drop`, `files.list`, `files.get`.
- Diagnostics: `console`, `network.list`, `network.get`.
- Performance: `trace.start`, `trace.stop`, `trace.analyze`, `cpu.start`, `cpu.stop`, `cpu.analyze`.
- Memory: `heap.snapshot`, `heap.summary`, `heap.query`, `heap.object`, `heap.compare`.
- Audits: `lighthouse` (accessibility, SEO, best practices).

The source of truth for inputs, descriptions, and outputs is
`Browser.Operations` in `@opencode/plugin-browser/rpc`.

The plugin entrypoint only composes its two owners: `connection.ts` manages
desktop attachments and pending RPC requests; `tools.ts` runs the tool workflow.
Server-local file IO stays in `files.ts`. The public `rpc.ts` entrypoint remains
pure and does not load any of these runtime modules.

## Tests

Run `bun test` and `bun typecheck` from this package for its contract checks.
Native browser coverage lives with the desktop implementation
(`packages/desktop/test/browser-native.test.ts`), not in this package.

## RPC

The plugin-owned contract is `@opencode/plugin-browser/rpc`. This entrypoint
contains only schemas and descriptions; it does not load the server plugin or
filesystem code. The desktop subscribes
to control events before starting `attach` with `version: 4`. The attachment call
stays pending for its lifetime. A matching `attached` event is the readiness barrier.

- `state` publishes the authoritative tab inventory. Tab lookups read only this
  inventory, so the desktop must publish `state` and wait for its acknowledgment
  before sending `result` for `tabs.open` or `tabs.close`.
- `control` announces a request ID or cancellation; it never broadcasts arguments,
  script source, file bytes, or browser results on the server-wide event feed.
- `command` retrieves the pending request through authenticated RPC.
- `result` completes it. The plugin validates the selected operation's output.
- Inspection commands return only target/source metadata. Execution checks that
  the approved target has not changed while permission was pending.
- `attach` returns `replaced` when another desktop takes ownership. That is not
  a retryable disconnect; the old desktop must not reclaim the session automatically.

The connection ID is correlation, not separate client authentication. Requests
are bound to their attachment and tab. Disconnect, replacement, session movement,
and unload fail outstanding work. Calls are not replayed automatically: a lost
response does not prove that a click or evaluation never happened.

## Files and remote servers

Upload paths are **server-local**. File bytes cross RPC and the desktop writes its
own temporary copy. Captures/downloads travel back as bounded bytes and are saved
to server-local temporary files. Returned `files[].path` values refer to that
server; bytes are not included in the model's structured output. Images are also
attached for the model to inspect. Temporary exports are not deleted on plugin
reload, so a returned path remains usable; they follow the host's temporary-file
lifetime.

Each transfer is limited to 5 MiB total. There is no shared filesystem assumption,
resumable file-transfer service or object store. Browsing uses the connected
server's network: `localhost:8000` reaches that server's port 8000, while Chromium
and page JavaScript still run on the desktop. Dev-server ports need not be public.

The desktop-only `/proxy` entrypoint relays Chromium's HTTP/CONNECT proxy
traffic, including WebSockets. When the server advertises `tunnel.ws.v1`, one
binary WebSocket per live attachment multiplexes TCP streams with bounded flow
control. The desktop gets a short-lived, single-use upgrade ticket over the
authenticated plugin RPC route. Older servers and blocked WebSocket upgrades
use the existing bounded `tunnel.open/read/write/close` RPCs. The binary data
path is based on [OpenCode #66217](https://github.com/anomalyco/opencode/pull/66217).
Network bytes never go onto the global event stream. Attachment closure releases
the sockets. After a disconnect, new streams negotiate again with a fresh ticket.
Existing streams fail and their bytes are never replayed. Both transports use the
connected server's network.
The tunnel resolves each destination once, validates every returned address and
connects to the selected numeric address. Private, loopback, link-local,
metadata and reserved ranges are denied unless the session approved
`browser.network.private` for that exact hostname and port. The approval is scoped to the
desktop attachment. Redirects and subresources cannot silently expand it to a
different LAN host, and DNS cannot retarget a validated socket through a second
lookup. Finished, interrupted and failed tunnels release their bounded pool slot.

Remote endpoints can use HTTPS and the existing server credentials. A reverse
proxy must allow long-lived event and attachment requests; the attachment RPC
stays open rather than sending response-body heartbeats.

Lighthouse audits use snapshot mode without changing device emulation or adding
an embedded report screenshot; use `browser.screenshot` for images. Trace exports
contain the target renderer process, not the whole desktop application. A tab
process change or trace-buffer loss is reported as an incomplete capture. Heap
summaries report shallow size, not computed retained size, and do not prove leaks.

All page-derived data is untrusted, including structured outputs. Schema
validation does not make page text an instruction or grant it authority.

Before an operation runs, the desktop inspects its current target without
performing the action. The server asks through a risk-specific permission:
`browser.observe`, `browser.navigate`, `browser.interact`, `browser.files`,
`browser.execute`, or `browser.profile`. Explicit loopback, link-local and
private-network targets also require `browser.network.private`. The approved
target key is sent back with the command so a navigation or element change
while permission is pending cancels the action instead of retargeting it.

## Recovering from errors

Errors name the failed operation and the next supported action. Refresh tab IDs
with `browser.tabs.list`, element refs with `browser.snapshot`, and frame IDs with
`browser.frames`. File and network request IDs must come from the same tab's
current listing. Trace, CPU, and heap files are not interchangeable.

A timeout, cancellation, or disconnection does not prove the action never ran.
Inspect the tab and completed files before repeating clicks, uploads, submissions,
or evaluations. Do not retry a permission denial through another tool or weaken
browser security to work around a TLS or unsupported-operation error.

File errors distinguish server-local upload paths from desktop capture files.
Pending/failed downloads and unavailable response bodies are not empty files.
Oversized output requires a smaller request or capture, not an identical retry.

URL and server-file resources participate in the session permission layer.
Navigation resolves hostnames before asking for private-network approval; the
server tunnel repeats and pins validation at connection time. Network firewalls
remain useful defense in depth, especially for capabilities supplied by custom
MCP servers that do not use this browser tunnel.

Disable through normal configuration:

```jsonc
{ "plugins": ["-opencode.browser"] }
```
