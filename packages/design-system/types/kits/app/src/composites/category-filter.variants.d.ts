import { type VariantProps } from "@reddb-io/design-system/base/recipes";
/** One independently selectable category in a CategoryFilter. */
export interface CategoryFilterOption {
    /** Stable native form value. */
    value: string;
    /** Visible category name. */
    label: string;
    /** Matching results for this choice, including zero. Omit when unknown. */
    count?: number;
    /** Present but unavailable to pointer and keyboard selection. */
    disabled?: boolean;
}
/** Token-only arrangement around canonical Base Fieldset and Checkbox contracts. */
export declare const categoryFilter: import("tailwind-variants").TVReturnType<{
    grouped: {
        true: {
            trigger: string;
            count: string;
            indicator: string;
            list: string;
        };
    };
    collapsible: {
        true: {
            root: string;
            list: string;
            row: string;
        };
    };
}, {
    root: string;
    list: string;
    option: string;
    row: string;
    count: string;
    trigger: string;
    indicator: string;
}, undefined, {
    grouped: {
        true: {
            trigger: string;
            count: string;
            indicator: string;
            list: string;
        };
    };
    collapsible: {
        true: {
            root: string;
            list: string;
            row: string;
        };
    };
}, {
    root: string;
    list: string;
    option: string;
    row: string;
    count: string;
    trigger: string;
    indicator: string;
}, import("tailwind-variants").TVReturnType<{
    grouped: {
        true: {
            trigger: string;
            count: string;
            indicator: string;
            list: string;
        };
    };
    collapsible: {
        true: {
            root: string;
            list: string;
            row: string;
        };
    };
}, {
    root: string;
    list: string;
    option: string;
    row: string;
    count: string;
    trigger: string;
    indicator: string;
}, undefined, unknown, unknown, undefined>>;
export type CategoryFilterVariants = VariantProps<typeof categoryFilter>;
