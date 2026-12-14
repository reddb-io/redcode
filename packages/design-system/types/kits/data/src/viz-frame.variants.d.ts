import { type VariantProps } from "@reddb-io/design-system/base/recipes";
export declare const vizFrame: import("tailwind-variants").TVReturnType<{
    surface: {
        card: {
            root: string;
        };
        bare: {
            root: string;
        };
    };
    compact: {
        true: {
            root: string;
            header: string;
            title: string;
            stage: string;
        };
        false: {};
    };
}, {
    root: string;
    header: string;
    heading: string;
    title: string;
    subtitle: string;
    toolbar: string;
    stage: string;
    state: string;
    notice: string;
    legend: string;
    footer: string;
}, undefined, {
    surface: {
        card: {
            root: string;
        };
        bare: {
            root: string;
        };
    };
    compact: {
        true: {
            root: string;
            header: string;
            title: string;
            stage: string;
        };
        false: {};
    };
}, {
    root: string;
    header: string;
    heading: string;
    title: string;
    subtitle: string;
    toolbar: string;
    stage: string;
    state: string;
    notice: string;
    legend: string;
    footer: string;
}, import("tailwind-variants").TVReturnType<{
    surface: {
        card: {
            root: string;
        };
        bare: {
            root: string;
        };
    };
    compact: {
        true: {
            root: string;
            header: string;
            title: string;
            stage: string;
        };
        false: {};
    };
}, {
    root: string;
    header: string;
    heading: string;
    title: string;
    subtitle: string;
    toolbar: string;
    stage: string;
    state: string;
    notice: string;
    legend: string;
    footer: string;
}, undefined, unknown, unknown, undefined>>;
export type VizFrameVariants = VariantProps<typeof vizFrame>;
export type VizFrameSurface = NonNullable<VizFrameVariants["surface"]>;
