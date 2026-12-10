---
"@reddb-io/redcode": minor
---

Add autonomous PR review workflows: a dedicated read-only `review` built-in agent, portable `Review.Report` schema, `AutonomousReview` prompt builder/parser with `present_view` + `checkpoint` gating, and the `redcode review` CLI supporting local reviews, Worker Pool offloading (`--worker`/`--tag`), and durable Automation PR watchers (`--watch`).
