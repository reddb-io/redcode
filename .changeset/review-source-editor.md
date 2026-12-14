---
"@reddb-io/redcode": patch
---

Open source files directly from Agent Review in Electron and GPUI. Move between files, navigate verified changes, comment on a line, or revert a change into an editable draft. Undo, redo and optionally keep a local copy for recovery after restart. Compare conflicting edits side by side and choose a new base before saving explicitly.

Open workspace files in tabs, see unsaved edits and jump to matches in saved files. Use a connected language server to find symbols, explore the current file outline and navigate diagnostics.

Both editors highlight source code and offer optional live checks for local buffers. Select an issue to jump to its line. Checks include unsaved edits and run separately from the agent's language server.

Use F12 for definitions, Shift+F12 for references and Alt+Left or Alt+Right to retrace your jumps. Hover over a symbol or select Symbol info to inspect its type and documentation. F2 previews a rename across files and opens the changes as drafts for individual review and save.
