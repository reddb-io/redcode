import { type ConfigPickerContract } from "../../src/core/contracts/configpicker";
export interface ConfigPickerProps extends ConfigPickerContract {
    /** Called when a primary item (and optional sub-option) is selected. */
    onSelect?: (itemId: string, subOptionId?: string) => void;
    /** Reports open/close transitions. */
    onOpenChange?: (open: boolean) => void;
    /** Extra classes merged onto the root wrapper. */
    className?: string;
}
export declare function ConfigPicker({ label, heading, items, value, subValue, placeholder, searchable, searchPlaceholder, emptyMessage, side, open, defaultOpen, disabled, footerPanel, onSelect, onOpenChange, className, }: ConfigPickerProps): import("react").JSX.Element;
