---
"@reddb-io/redcode": patch
---

Keep the latest 15 messages when switching tabs in Electron and GPUI. Inactive tabs shrink to 10 messages after five minutes and three after thirty minutes. When available system memory falls to 10% or less, release inactive previews and fetch a fresh page on return. Drafts and pending messages stay available.
