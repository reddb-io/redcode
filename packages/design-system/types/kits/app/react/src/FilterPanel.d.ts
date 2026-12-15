import { type ReactNode } from "react";
import type { FilterPanelContract } from "../../src/core/contracts/filterpanel";
export interface FilterPanelProps extends FilterPanelContract {
    /** Fixed search field above the choices. */
    search?: ReactNode;
    /** Persistent count, reset and other commands. */
    footer?: ReactNode;
    /** Reports all checked values by group. */
    onValueChange?: (value: Record<string, string[]>) => void;
    /** Additional root classes. */
    className?: string;
}
export declare function FilterPanel({ title, groups, value, resizable, search, footer, onValueChange, className }: FilterPanelProps): import("react").JSX.Element;
