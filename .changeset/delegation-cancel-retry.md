---
"@reddb-io/redcode": patch
---

Keep a cancelled subagent attempt interrupted when its final response races cancellation. Retrying a task can use a new attempt while the parent retains the original result across server restarts.
