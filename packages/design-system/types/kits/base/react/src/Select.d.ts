import { type ComponentPropsWithRef } from "react";
import { type SelectSize } from "../../src/select.variants";
import { type SelectOption } from "../../src/core/choices";
import type { SearchOptions } from "../../src/core/choice-search";
import type { SearchSelectContract } from "../../src/core/contracts/searchselect";
export type { SelectOption } from "../../src/core/choices";
export interface SelectProps extends Omit<ComponentPropsWithRef<"select">, "value" | "size" | "placeholder">, Pick<SearchSelectContract, "searchPlaceholder" | "emptyText"> {
    /** Hint for the empty trigger. Null uses the empty option label or the default hint. */
    placeholder?: string | null;
    /** Flat caller-owned options; native children can append options and optgroups. */
    options?: readonly SelectOption[];
    /** Performs an API search. Defaults to local fuzzy matching. */
    searchOptions?: SearchOptions;
    /** Controlled native value, including arrays for a multiple select. */
    value?: ComponentPropsWithRef<"select">["value"];
    /** Initial uncontrolled native value, including arrays for multiple selection. */
    defaultValue?: ComponentPropsWithRef<"select">["defaultValue"];
    /** Called with the first selected native value; onChange retains selectedOptions and its native React event. */
    onValueChange?: (value: string) => void;
    /** The control height step, matching Button's `size` (default `md`). */
    size?: SelectSize | null;
    /** The native `size` attribute: the number of visible rows. */
    htmlSize?: number;
}
export declare function Select({ options, searchOptions, placeholder, searchPlaceholder, emptyText, value, size, htmlSize, className, children, onChange, onValueChange, ref, ...rest }: SelectProps): import("react").JSX.Element;
