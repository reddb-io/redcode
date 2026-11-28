---
"@reddb-io/redcode": patch
---

Recover interrupted model streams even when a successful response carried a stale retry hint. Avoid reloading local plugins for changes inside Git metadata and installed dependency directories. End stale MCP event subscriptions when their connection changes.

Keep the TUI model picker responsive with large catalogs and add Find in conversation via `/find`. Search earlier conversations in the current project with an explicit history grant, and preserve subagent references through compaction and project moves.

Release finished Claude delegation processes when idle and resume the saved Claude session if a follow-up arrives.
