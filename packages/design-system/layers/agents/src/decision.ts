/** The official A2UI Basic Catalog used by decision surfaces. */
export const decisionCatalogId = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

/** Canonical Base Kit controls for the interactive entries in a decision surface. */
export const decisionControls = {
  ChoicePicker: "RadioGroup",
  TextField: "Textarea",
  Button: "Button",
} as const;

const submitEvent = "submitDecision";
const componentId = /^[A-Za-z_][A-Za-z0-9_]*$/;

export interface DecisionOption {
  /** Stable value returned to the host. */
  id: string;
  /** Visible label in the choice list. */
  label: string;
}

export interface DecisionEvidence {
  /** Catalog explicitly registered by the host. */
  catalogId: string;
  /** Component declared by that catalog with a string reference property. */
  component: string;
  /** Opaque reference resolved and authorized by the host. */
  reference: string;
}

export interface Decision {
  /** Stable identifier for this decision and its revision. */
  id: string;
  /** Visible question and accessible name of the choice group. */
  question: string;
  /** Currently valid choices, in display order. */
  options: readonly DecisionOption[];
  /** Visible label for the explicit submit action. */
  submitLabel: string;
  /** Visible label for optional notes. Omit to skip the notes input. */
  notesLabel?: string;
  /** Optional host-owned evidence rendered in the same surface. */
  evidence?: DecisionEvidence;
}

export interface DecisionReply {
  /** The selected option from the active decision. */
  optionId: string;
  /** Optional user-authored notes with surrounding whitespace trimmed. */
  notes?: string;
}

const binding = (path: string) => ({ "@path": path });

/** Projects a decision into an A2UI 1.0 createSurface message. */
export function createDecisionSurface(decision: Decision) {
  const optionIds = new Set(decision.options.map(({ id }) => id));
  if (!componentId.test(decision.id) || !decision.question.trim() || !decision.submitLabel.trim()
    || decision.options.length < 2 || optionIds.size !== decision.options.length
    || decision.options.some(option => !option.id.trim() || !option.label.trim())
    || decision.notesLabel?.trim() === "") {
    throw new TypeError("A decision requires a stable ID, labels and at least two unique choices.");
  }
  const evidence = decision.evidence;
  if (evidence && (evidence.catalogId === decisionCatalogId
    || !/^[A-Za-z][A-Za-z0-9+.-]*:\S+$/.test(evidence.catalogId)
    || !componentId.test(evidence.component) || !evidence.reference.trim())) {
    throw new TypeError("Decision evidence requires a host catalog, component and reference.");
  }

  return {
    version: "1.0" as const,
    createSurface: {
      surfaceId: decision.id,
      catalogId: decisionCatalogId,
      components: [
        {
          id: "root",
          component: "Column",
          children: [
            "question",
            ...(evidence ? ["evidence"] : []),
            "choice",
            ...(decision.notesLabel ? ["notes"] : []),
            "submit",
          ],
        },
        { id: "question", component: "Text", text: decision.question },
        ...(evidence ? [{
          id: "evidence",
          component: evidence.component,
          "@catalogId": evidence.catalogId,
          reference: evidence.reference,
        }] : []),
        {
          id: "choice",
          component: "ChoicePicker",
          "@accessibility": { label: decision.question },
          variant: "mutuallyExclusive",
          options: decision.options.map(({ id, label }) => ({ value: id, label })),
          value: binding("/choice"),
        },
        ...(decision.notesLabel ? [{
          id: "notes",
          component: "TextField",
          label: decision.notesLabel,
          variant: "longText",
          value: binding("/notes"),
        }] : []),
        {
          id: "submit",
          component: "Button",
          child: "submit_label",
          action: { event: {
            name: submitEvent,
            context: { choice: binding("/choice"), ...(decision.notesLabel ? { notes: binding("/notes") } : {}) },
          } },
        },
        { id: "submit_label", component: "Text", text: decision.submitLabel },
      ],
      dataModel: { choice: [] as string[], ...(decision.notesLabel ? { notes: "" } : {}) },
    },
  };
}

/** Interprets the SDK action payload for the active decision. Invalid or stale actions return undefined. */
export function readDecisionReply(decision: Decision, action: unknown): DecisionReply | undefined {
  if (!action || typeof action !== "object") return;
  const event = action as Record<string, unknown>;
  if (event.surfaceId !== decision.id || event.sourceComponentId !== "submit" || event.name !== submitEvent) return;
  if (!event.context || typeof event.context !== "object") return;
  const { choice, notes } = event.context as Record<string, unknown>;
  if (!Array.isArray(choice) || choice.length !== 1) return;
  return answerForDecision(decision, choice[0], notes);
}

export function answerForDecision(decision: Decision, optionId: unknown, notes: unknown): DecisionReply | undefined {
  if (typeof optionId !== "string" || !decision.options.some(option => option.id === optionId)) return;
  if (notes !== undefined && (!decision.notesLabel || typeof notes !== "string")) return;
  const text = typeof notes === "string" ? notes.trim() : "";
  return { optionId, ...(text ? { notes: text } : {}) };
}
