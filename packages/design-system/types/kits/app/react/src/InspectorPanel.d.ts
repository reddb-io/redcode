import { type ReactNode } from "react";
import type { InspectorPanelContract } from "../../src/core/contracts/inspectorpanel";
export interface InspectorPanelProps extends InspectorPanelContract {
    /** Identity of the inspected item. */
    heading?: ReactNode;
    /** Previous, next and close controls. */
    actions?: ReactNode;
    /** View selector below the heading. */
    views?: ReactNode;
    /** Details for the current view. */
    children?: ReactNode;
    /** Additional root classes. */
    className?: string;
}
export declare function InspectorPanel({ label, scrollLabel, heading, actions, views, children, className }: InspectorPanelProps): import("react").JSX.Element;
