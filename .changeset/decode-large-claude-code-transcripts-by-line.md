---
"@reddb-io/redcode": patch
---

Lower memory usage when importing large Claude Code sessions and subagents by decoding JSONL one line at a time and releasing unused raw tool logs.
