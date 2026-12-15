import { type ComponentPropsWithRef, type ReactNode } from "react";
import { type ToggleGroupOption } from "../../src/toggle-group.variants";
import { type ToggleGroupContract } from "../../src/core/toggle-group";
export type { ToggleGroupOption } from "../../src/toggle-group.variants";
export interface ToggleGroupProps extends ToggleGroupContract, Omit<ComponentPropsWithRef<"fieldset">, "children" | "name" | "value" | "defaultValue" | "disabled"> {
    /** Extra classes merged onto the native fieldset. */
    className?: string;
    /** Non-interactive visual content per segment, e.g. an Icon. The option label stays its accessible name. */
    optionContent?: (option: ToggleGroupOption) => ReactNode;
    /** Called with a newly selected option; reset does not emit a user change. */
    onValueChange?: (value: string) => void;
}
export declare function ToggleGroup({ legend, options, value, defaultValue, name, disabled, help, error, size: ownSize, className, overflow, listClass, optionClass, optionContent, onValueChange, ref, ...rest }: ToggleGroupProps): import("react").JSX.Element;
