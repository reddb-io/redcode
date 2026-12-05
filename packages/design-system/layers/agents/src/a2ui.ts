import { createDecisionSurface, readDecisionReply, type Decision, type DecisionReply } from "./decision.ts";
import { createDecisionInteraction, type SaveDecision } from "./interaction.ts";

/** The subset of the A2UI Web Core surface used by the decision binding. */
export interface DecisionA2uiSurface {
  /** SDK data-model writer used for choice and notes bindings. */
  dataModel: { set(path: string, value: string | string[]): void };
  /** SDK components indexed by their A2UI IDs. */
  componentsModel: { get(id: string): { properties: Record<string, unknown> } | undefined };
  /** SDK action dispatch, using the source component ID to scope the event. */
  dispatchAction(payload: unknown, sourceComponentId: string): Promise<void>;
}

/** Runtime dependency supplied by the host, so the Layer can share its SDK instance and catalogs. */
export interface DecisionA2uiRuntime<Surface extends DecisionA2uiSurface> {
  /** Creates an isolated processor with the Basic Catalog and any host catalogs this decision uses. */
  createProcessor(onAction: (action: unknown) => void): {
    /** SDK model containing the surface once its message is accepted. */
    model: { getSurface(id: string): Surface | undefined };
    /** Processes the decision message and reports protocol validation errors. */
    processMessagesWithErrors(message: ReturnType<typeof createDecisionSurface>): readonly unknown[];
    /** Releases the processor and its surfaces when the host closes the decision. */
    dispose(): void;
  };
  /** Resolves the action against the active surface, including its dynamic bindings. */
  resolveAction(surface: Surface, declaration: Record<string, unknown>): unknown | Promise<unknown>;
}

/** Connects reusable decision controls to an A2UI processor and the host's save action. */
export function connectDecisionA2ui<Surface extends DecisionA2uiSurface>(
  decision: Decision,
  runtime: DecisionA2uiRuntime<Surface>,
  save: SaveDecision,
) {
  const message = createDecisionSurface(decision);
  let submitted: DecisionReply | undefined;
  const processor = runtime.createProcessor(action => { submitted = readDecisionReply(decision, action); });

  try {
    const errors = processor.processMessagesWithErrors(message);
    const surface = processor.model.getSurface(decision.id);
    const action = surface?.componentsModel.get("submit")?.properties.action;
    if (errors.length || !surface || !action || typeof action !== "object") {
      throw new TypeError("The A2UI processor could not open the decision surface.");
    }
    const declaration = action as Record<string, unknown>;
    const interaction = createDecisionInteraction(decision, async (answer, signal) => {
      submitted = undefined;
      surface.dataModel.set("/choice", [answer.optionId]);
      if (decision.notesLabel) surface.dataModel.set("/notes", answer.notes ?? "");
      const resolved = await runtime.resolveAction(surface, declaration);
      if (signal.aborted) return;
      if (!resolved || typeof resolved !== "object" || !("event" in resolved) || !resolved.event) {
        throw new TypeError("The A2UI processor could not resolve the decision action.");
      }
      await surface.dispatchAction(resolved.event, "submit");
      if (signal.aborted) return;
      if (!submitted) throw new TypeError("The A2UI action did not submit this decision.");
      await save(submitted, signal);
    });
    return {
      ...interaction,
      close() {
        if (interaction.getSnapshot().status === "closed") return;
        interaction.close();
        processor.dispose();
      },
    };
  } catch (error) {
    processor.dispose();
    throw error;
  }
}
