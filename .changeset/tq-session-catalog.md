---
"@reddb-io/redcode": patch
---

Let embedded Redcode hosts opt into one read-only session_tasks tool with optional status, priority and ID filters. It returns task rows, IDs or counts and respects session permissions and agent phase visibility.

Release the location's optional task catalog on plugin disposal, including any dedicated tq process.
