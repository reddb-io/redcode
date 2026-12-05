# Agents Layer

Use this opt-in Layer to describe a decision once, project it to standard A2UI
1.0 messages, and read the selected answer. The host owns whether a question is
needed, which choices are allowed, persistence and navigation.

## Sync

Add `"layers": ["agents"]` to a pinned `design-system.manifest.json`.
Keep the host's explicit `framework` and existing Kit selection. In React and
Svelte the Layer is `@reddb-io/design-system/agents`. In native Rust it is
`reddb_design_system_gpui::agents`. The Layer has no runtime SDK dependency.

```ts
import { createDecisionSurface, readDecisionReply } from "@reddb-io/design-system/agents";

const decision = {
  id: "migration_scope_r1",
  question: "How should existing integrations transition?",
  options: [
    { id: "compatible", label: "Keep both versions available" },
    { id: "cutover", label: "Switch all integrations together" },
  ],
  notesLabel: "Context for the plan (optional)",
  submitLabel: "Apply to plan",
};

const message = createDecisionSurface(decision);
// Pass message to the host's A2UI processor.
// In its action callback, use readDecisionReply(decision, action).
```

Bind `ChoicePicker` to Base `RadioGroup`, `TextField` to Base `Textarea`,
and `Button` to Base `Button`. The choice binding is a single-entry array
and the notes binding is a string. Send the explicit `submit` action.
The same answer contract can drive a CLI selection with numbered options.

To include a product-owned surface, pass an `evidence` object with a
registered `catalogId`, its `component` and an opaque `reference`.
The host registers that A2UI catalog and resolves the reference in the
current product scope. This can be a design revision, session or plugin
result. The decision reply contains the selected ID and optional user
notes. The supplied evidence remains in the host.

Use an ID scoped to the decision and its revision, and validate the reply
against the active decision before applying it. Use the host's ordinary
conversation path when the request already resolves the choice.

## Use the same form behavior in each renderer

Open an A2UI decision by supplying the SDK instance your application already
uses, plus its save action. The Layer wires the data bindings, resolves the
event, validates the answer, and suppresses overlapping submissions.

```ts
import { DataContext, MessageProcessor, basicCatalog } from "@a2ui/web_core/v1_0";
import { connectDecisionA2ui } from "@reddb-io/design-system/agents";

const interaction = connectDecisionA2ui(decision, {
  createProcessor: (onAction) => new MessageProcessor([basicCatalog], onAction),
  resolveAction: (surface, action) => new DataContext(surface, "/").resolveAction(action),
}, async (answer, signal) => {
  const response = await fetch("/api/decision", {
    method: "POST",
    body: JSON.stringify(answer),
    headers: { "Content-Type": "application/json" },
    signal,
  });
  if (!response.ok) throw new Error("Decision could not be saved");
});
```

Render `interaction.form` using the Base controls above. In React, use
`useSyncExternalStore(interaction.subscribe, interaction.getSnapshot, interaction.getSnapshot)`.
In Svelte, wrap the subscription with `readable(interaction.getSnapshot(), set =>
interaction.subscribe(() => set(interaction.getSnapshot())))`. The latter can be
subscribed with the usual Svelte store syntax. Wire the radio group to
`select`, the textarea to `editNotes`, and the button to `submit`.
The snapshot identifies submission and failure states and keeps entered values
available for recovery. Call `close` on unmount or when the decision is retired.

For host-owned evidence, add the corresponding catalog to the processor and
render `interaction.form.evidence` through the application's reference resolver.
For a direct UI without an A2UI processor, use `createDecisionInteraction`
with the same decision and save callback. GPUI and Rust terminal hosts use
`DecisionInteraction`, correlating each `begin_submission` with its
`finish_submission`. The layer does not own the host's visual composition.
