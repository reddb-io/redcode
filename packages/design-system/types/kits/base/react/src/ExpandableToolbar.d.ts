import { type IconGlyph } from "./Icon";
import type { BuiltinIconName } from "../../src/core/icon";
import { type ExpandableToolbarContract, type ToolbarAction } from "../../src/core/expandable-toolbar";
export interface ExpandableToolbarProps extends ExpandableToolbarContract {
    /** Ordered commands, nearest the outside edge first. */
    actions: readonly ToolbarAction<IconGlyph>[];
    /** Glyph for the preview and collapsed states. */
    triggerIcon?: IconGlyph | BuiltinIconName;
    /** Glyph for dismissing the pinned toolbar. */
    closeIcon?: IconGlyph | BuiltinIconName;
    /** Notify the host when the trigger pins or dismisses the toolbar. */
    onPinnedChange?: (value: boolean) => void;
    /** Report preview and pinned visibility together. */
    onOpenChange?: (value: boolean) => void;
}
export declare function ExpandableToolbar(props: ExpandableToolbarProps): import("react").JSX.Element;
