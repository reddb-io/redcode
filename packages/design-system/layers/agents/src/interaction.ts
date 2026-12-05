import { type Decision, type DecisionReply, answerForDecision } from "./decision.ts";

/** The states shown by a decision while its host saves the answer. */
export type DecisionStatus = "editing" | "submitting" | "error" | "submitted" | "closed";

/** A renderer-independent snapshot of the user's input and submission state. */
export interface DecisionSnapshot {
  /** ID of the selected option, or an empty string before selection. */
  readonly optionId: string;
  /** User-owned draft, preserved across a failed submission. */
  readonly notes: string;
  /** Current lifecycle state. */
  readonly status: DecisionStatus;
}

/** Saves an answer for the active decision. The signal is aborted on close. */
export type SaveDecision = (answer: DecisionReply, signal: AbortSignal) => void | Promise<void>;

/** Provides a stable snapshot and subscription for a host's native controls. */
export function createDecisionInteraction(decision: Decision, save: SaveDecision) {
  let snapshot: DecisionSnapshot = { optionId: "", notes: "", status: "editing" };
  let pending: AbortController | undefined;
  const listeners = new Set<() => void>();
  const options = new Set(decision.options.map(option => option.id));

  const editable = () => snapshot.status === "editing" || snapshot.status === "error";
  const publish = (next: DecisionSnapshot) => {
    snapshot = next;
    for (const listener of listeners) listener();
  };

  return {
    /** Display data for the canonical radio group, notes field and submit button. */
    form: {
      question: decision.question,
      options: decision.options.map(option => ({ value: option.id, label: option.label })),
      notesLabel: decision.notesLabel,
      submitLabel: decision.submitLabel,
      evidence: decision.evidence,
    },
    getSnapshot: () => snapshot,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    select(optionId: string) {
      if (editable() && options.has(optionId) && optionId !== snapshot.optionId) {
        publish({ ...snapshot, optionId, status: "editing" });
      }
    },
    editNotes(notes: string) {
      if (editable() && decision.notesLabel && notes !== snapshot.notes) {
        publish({ ...snapshot, notes, status: "editing" });
      }
    },
    async submit(): Promise<boolean> {
      if (!editable()) return false;
      const answer = answerForDecision(decision, snapshot.optionId, decision.notesLabel ? snapshot.notes : undefined);
      if (!answer) return false;
      const attempt = new AbortController();
      pending = attempt;
      publish({ ...snapshot, status: "submitting" });
      try {
        if (attempt.signal.aborted) return false;
        await save(answer, attempt.signal);
        if (pending !== attempt) return false;
        publish({ ...snapshot, status: "submitted" });
        return true;
      } catch {
        if (pending === attempt) publish({ ...snapshot, status: "error" });
        return false;
      } finally {
        if (pending === attempt) pending = undefined;
      }
    },
    close() {
      if (snapshot.status === "closed") return;
      const attempt = pending;
      pending = undefined;
      attempt?.abort();
      publish({ ...snapshot, status: "closed" });
      listeners.clear();
    },
  };
}
