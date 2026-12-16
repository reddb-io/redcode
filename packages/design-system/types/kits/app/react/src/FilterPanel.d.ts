import { type ReactNode } from "react";
import type { FilterPanelContract } from "../../src/core/contracts/filterpanel";
export interface FilterPanelProps extends FilterPanelContract {
    /** Reports each search edit. */
    onQueryChange?: (query: string) => void;
    /** Removes a criterion owned by an external field. */
    onRemoveCriterion?: (id: string) => void;
    /** Handles reset atomically instead of the individual change callbacks. */
    onClear?: () => void;
    /** Fixed search field above the choices. */
    search?: ReactNode;
    /** Persistent count, reset and other commands. */
    footer?: ReactNode;
    /** Optional destinations sharing this panel. */
    navigation?: ReactNode;
    /** Optional toggle content, such as a filter icon. */
    trigger?: ReactNode;
    /** Additional header commands. */
    actions?: ReactNode;
    /** Insert additional fields after a category. */
    afterGroup?: (key: string) => ReactNode;
    /** Reports visibility when navigation is present. */
    onOpenChange?: (open: boolean) => void;
    /** Reports all checked values by group. */
    onValueChange?: (value: Record<string, string[]>) => void;
    /** Additional root classes. */
    className?: string;
}
export declare function FilterPanel({ title, groups, value, resizable, search, footer, onValueChange, className, searchLabel, placeholder, query, onQueryChange, showActive, criteria, onRemoveCriterion, removeLabel, clearable, clearLabel, resultLabel, onClear, navigation, trigger, actions, afterGroup, placement, defaultOpen, open, onOpenChange, filterLabel, grouped, activeCount }: FilterPanelProps): import("react").JSX.Element;
