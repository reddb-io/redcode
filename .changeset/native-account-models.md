---
"@reddb-io/redcode": patch
---

Refresh account models from the Rune and GPUI pickers without clearing the search. Show cached catalogs when discovery fails. Separate GPUI favorites and recent models by provider, search the entire settings catalog and ignore late replies from canceled sign-ins.

Wait for provider initialization on the first connection request. Return a recoverable error for unavailable sign-in methods.
