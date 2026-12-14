import { type VariantProps } from "@reddb-io/design-system/base/recipes";
export declare const pageFrame: import("tailwind-variants").TVReturnType<{
    layout: {
        /** Readable focused column for Profile, Organization, Billing, and Settings pages. */
        readonly settings: {
            readonly inner: "max-w-4xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Wide workspace column for DataTable resource lists, filters, and drawers. */
        readonly list: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Full-bleed dense layout for real-time KPIs, charts, and NOC wallboards. */
        readonly dashboard: {
            readonly inner: "max-w-none gap-[var(--reddb-spatial-layout-gap-sm)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-sm)]";
        };
        /** Wide entity workspace with main cards on the left and an optional right inspector rail. */
        readonly detail: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "grid grid-cols-1 items-start gap-[var(--reddb-spatial-layout-gap-md)]";
        };
    };
    hasAside: {
        true: {};
        false: {};
    };
}, {
    root: string;
    inner: string;
    header: string;
    body: string;
    main: string;
    aside: string;
}, undefined, {
    layout: {
        /** Readable focused column for Profile, Organization, Billing, and Settings pages. */
        readonly settings: {
            readonly inner: "max-w-4xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Wide workspace column for DataTable resource lists, filters, and drawers. */
        readonly list: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Full-bleed dense layout for real-time KPIs, charts, and NOC wallboards. */
        readonly dashboard: {
            readonly inner: "max-w-none gap-[var(--reddb-spatial-layout-gap-sm)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-sm)]";
        };
        /** Wide entity workspace with main cards on the left and an optional right inspector rail. */
        readonly detail: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "grid grid-cols-1 items-start gap-[var(--reddb-spatial-layout-gap-md)]";
        };
    };
    hasAside: {
        true: {};
        false: {};
    };
}, {
    root: string;
    inner: string;
    header: string;
    body: string;
    main: string;
    aside: string;
}, import("tailwind-variants").TVReturnType<{
    layout: {
        /** Readable focused column for Profile, Organization, Billing, and Settings pages. */
        readonly settings: {
            readonly inner: "max-w-4xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Wide workspace column for DataTable resource lists, filters, and drawers. */
        readonly list: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-md)]";
        };
        /** Full-bleed dense layout for real-time KPIs, charts, and NOC wallboards. */
        readonly dashboard: {
            readonly inner: "max-w-none gap-[var(--reddb-spatial-layout-gap-sm)]";
            readonly body: "flex flex-col gap-[var(--reddb-spatial-layout-gap-sm)]";
        };
        /** Wide entity workspace with main cards on the left and an optional right inspector rail. */
        readonly detail: {
            readonly inner: "max-w-6xl gap-[var(--reddb-spatial-layout-gap-md)]";
            readonly body: "grid grid-cols-1 items-start gap-[var(--reddb-spatial-layout-gap-md)]";
        };
    };
    hasAside: {
        true: {};
        false: {};
    };
}, {
    root: string;
    inner: string;
    header: string;
    body: string;
    main: string;
    aside: string;
}, undefined, unknown, unknown, undefined>>;
export type PageFrameVariants = VariantProps<typeof pageFrame>;
