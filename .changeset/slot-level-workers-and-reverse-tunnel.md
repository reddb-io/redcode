---
"@reddb-io/redcode": minor
---

Enable continuous slot-level multi-batch worker scheduling (removing the single-batch global bottleneck and allowing idle workers to join or leave mid-run) and add outbound reverse WebSocket worker tunnels (`/api/workers/tunnel` + `redcode workers connect`) with scoped worker reconnect tokens for NAT and Kubernetes workers.
