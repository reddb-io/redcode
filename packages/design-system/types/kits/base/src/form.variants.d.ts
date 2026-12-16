import { type VariantProps } from "./tv";
export declare const form: import("tailwind-variants").TVReturnType<{
    dividers: {
        false: string;
        true: string;
    };
    editBar: {
        true: string;
        false: string;
    };
}, undefined, "grid gap-[var(--reddb-spatial-layout-gap-md)]", {
    dividers: {
        false: string;
        true: string;
    };
    editBar: {
        true: string;
        false: string;
    };
}, undefined, import("tailwind-variants").TVReturnType<{
    dividers: {
        false: string;
        true: string;
    };
    editBar: {
        true: string;
        false: string;
    };
}, undefined, "grid gap-[var(--reddb-spatial-layout-gap-md)]", unknown, unknown, undefined>>;
export declare const formFields: import("tailwind-variants").TVReturnType<{
    measure: {
        full: string;
        prose: string;
        content: string;
    };
    dividers: {
        false: string;
        true: string;
    };
}, undefined, "grid min-w-0 gap-[var(--reddb-spatial-layout-gap-md)]", {
    measure: {
        full: string;
        prose: string;
        content: string;
    };
    dividers: {
        false: string;
        true: string;
    };
}, undefined, import("tailwind-variants").TVReturnType<{
    measure: {
        full: string;
        prose: string;
        content: string;
    };
    dividers: {
        false: string;
        true: string;
    };
}, undefined, "grid min-w-0 gap-[var(--reddb-spatial-layout-gap-md)]", unknown, unknown, undefined>>;
export declare const formEditBar: import("tailwind-variants").TVReturnType<{
    actionsAlign: {
        start: {
            bar: string;
            actions: string;
        };
        end: {
            bar: string;
            actions: string;
        };
    };
}, {
    bar: string;
    status: string;
    saved: string;
    error: string;
    actions: string;
    pencil: string;
}, undefined, {
    actionsAlign: {
        start: {
            bar: string;
            actions: string;
        };
        end: {
            bar: string;
            actions: string;
        };
    };
}, {
    bar: string;
    status: string;
    saved: string;
    error: string;
    actions: string;
    pencil: string;
}, import("tailwind-variants").TVReturnType<{
    actionsAlign: {
        start: {
            bar: string;
            actions: string;
        };
        end: {
            bar: string;
            actions: string;
        };
    };
}, {
    bar: string;
    status: string;
    saved: string;
    error: string;
    actions: string;
    pencil: string;
}, undefined, unknown, unknown, undefined>>;
export type FormVariants = VariantProps<typeof form>;
export type FormFieldsVariants = VariantProps<typeof formFields>;
export type FormEditBarVariants = VariantProps<typeof formEditBar>;
