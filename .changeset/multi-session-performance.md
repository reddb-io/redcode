---
"@reddb-io/redcode": patch
---

Avoid rereading loaded sessions when checking subagent activity in Electron. Keep streamed text and reasoning updates in the GPUI thread view when other panels do not need them.
