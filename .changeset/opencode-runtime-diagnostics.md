---
"@reddb-io/redcode": patch
---

Keep malformed background-service settings intact and identify the invalid fields without printing credential values. Include the request method and endpoint in generic provider HTTP errors. Show the matching part of long lines in grep previews.

Validate MCP entries independently, preserve the OAuth scope when the provider omits it on sign-in, and ignore malformed saved dynamic client registrations. Include local MCP stderr in debug diagnostics with redaction.

Show which server schedules an automation, which conversation it wakes, and its workspace directory in Delivery.
