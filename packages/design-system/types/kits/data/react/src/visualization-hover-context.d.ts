import { type PointerEvent as ReactPointerEvent } from "react";
export interface VisualizationHoverContextValue {
    readonly hoveredId: string | null;
    enter(id: string, label: string, event: ReactPointerEvent<SVGGElement>): void;
    move(event: ReactPointerEvent<SVGGElement>): void;
    leave(id: string): void;
}
export declare const VisualizationHoverContext: import("react").Context<VisualizationHoverContextValue | null>;
export declare function useVisualizationHover(): VisualizationHoverContextValue | null;
