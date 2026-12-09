---
"@reddb-io/redcode": patch
---

Connect `redcode acp` to the managed background service by default (adding `--server` and `--standalone` flags) so editor sessions share live state with Desktop and TUI without spawning competing local servers. Replace unconditional 5-second TUI sidebar polling with live SSE event invalidation, skip write-lock fencing transactions on unfenced interactive sessions, serialize coordinator worker recovery against the observation pump, and clean up Claude harness streamed-message tracking on abnormal run exits.
