---
"@reddb-io/redcode": patch
---

Fix the first Task Planner preview in newly opened directories by waiting for model providers to finish loading. Recover from brief worker disconnects during checkout preparation and result collection without dispatching duplicate tasks.
