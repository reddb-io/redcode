---
"@reddb-io/redcode": minor
---

Add first-class Google Antigravity CLI harness integration (`driver: "antigravity"`) over ACP v1 (`agy acp`), including a managed SHA-512 verified CLI installer, Google OAuth sign-in flow, official `agy usage --json` 5-hour and weekly quota tracking, interactive question routing, and full UI support across Electron and the native Rust GPUI desktop beta (`apps/desktop-gpui`).

Port major performance optimizations across Electron and Rust GPUI (rAF scroll and SSE coalescing, SQLite fast-path draft storage, bounded terminal scrollback and caches, unified Design System density and control sizing) along with upstream resilience and DX improvements: enriched ACP approval cards with real file paths, commands, and security warnings; default remote MCP connection pooling (`pool: false` opt-out); `ui://` MCP App resource catalog filtering; OpenAI structured refusal `content-filter` handling; password-protected PDF detection and Gemini native audio/video `read` support; plan-limit quota detection without retry loops; 25-second persistent PTY WebSocket keepalive; automatic Keep-Awake locks while agents run; per-session composer undo/redo history preserved across tab switches; `tok/s` burst spike suppression; and partial `.git` directory guards.
