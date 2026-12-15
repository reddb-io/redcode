import type { BuiltinIconName } from "./icon";
export type ToolbarSide = "left" | "right";
export interface ExpandableToolbarContract {
    /** Accessible name for this set of commands. */
    label: string;
    /** Auto expands towards the larger free side of the parent. */
    direction?: ToolbarSide | "auto";
    /** Overlay covers adjacent content. Push participates in flex layout. */
    mode?: "overlay" | "push";
    /** Outside corners only. Theme uses the design system radius, pill becomes a circle for one button. */
    radius?: "theme" | "square" | "pill";
    /** Keep the first N commands available next to the trigger. */
    visibleActions?: number;
    /** Keep the actions open until dismissed. */
    pinned?: boolean;
    /** Accessible name for the collapsed or preview trigger. */
    pinLabel?: string;
    /** Accessible name for the pinned trigger. */
    collapseLabel?: string;
}
export interface ToolbarAction<Glyph = never> {
    /** Stable identity within the toolbar. */
    id: string;
    /** Accessible name and default tooltip. */
    label: string;
    /** A built-in glyph or a renderer-specific icon. */
    icon: BuiltinIconName | Glyph;
    /** Adjacent actions with different groups get a separator. */
    group?: string;
    /** Override the tooltip, for example to include a shortcut. */
    tooltip?: string;
    /** Set for a toggle command, omit for a regular button. */
    pressed?: boolean;
    /** Keep unavailable commands visible but skip them during navigation. */
    disabled?: boolean;
    /** Run only when activated. */
    run: () => void;
}
export declare function partitionActions<T>(actions: readonly T[], count: number): readonly [T[], T[]];
/** The trigger sits between fixed and revealed commands. Separators never create new ends. */
export declare function toolbarLayout(fixed: readonly {
    group?: string;
}[], extra: readonly unknown[], side: ToolbarSide, open: boolean, mode: ExpandableToolbarContract["mode"]): {
    readonly width: string | undefined;
    readonly cap: (index: number) => ToolbarSide | "both" | "none";
};
/** Shared DOM interaction policy. The framework owns rendering and pinned state. */
export declare function connectToolbar(root: HTMLElement, preview: (open: boolean) => void, setPinned: (pinned: boolean) => void, orient: (side: ToolbarSide) => void): () => void;
