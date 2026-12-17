---
"@reddb-io/redcode": patch
---

Keep Rune responsive during startup by starting deferred plugins once per window and yielding before initializing the first plugin. Use precompiled plugins and an optimized script interpreter in local builds. Keep saved accounts in reach in GPUI and refresh the active account after switching.
