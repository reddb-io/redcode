import { type VariantProps } from "@reddb-io/design-system/base/recipes";
export declare const storeNavigation: import("tailwind-variants").TVReturnType<{
    [key: string]: {
        [key: string]: import("tailwind-variants").ClassValue | {
            root?: import("tailwind-variants").ClassValue;
            announcement?: import("tailwind-variants").ClassValue;
            navbar?: import("tailwind-variants").ClassValue;
        };
    };
} | {
    [x: string]: {
        [x: string]: import("tailwind-variants").ClassValue | {
            root?: import("tailwind-variants").ClassValue;
            announcement?: import("tailwind-variants").ClassValue;
            navbar?: import("tailwind-variants").ClassValue;
        };
    };
} | {}, {
    root: string;
    announcement: string;
    navbar: string;
}, undefined, {
    [key: string]: {
        [key: string]: import("tailwind-variants").ClassValue | {
            root?: import("tailwind-variants").ClassValue;
            announcement?: import("tailwind-variants").ClassValue;
            navbar?: import("tailwind-variants").ClassValue;
        };
    };
} | {}, {
    root: string;
    announcement: string;
    navbar: string;
}, import("tailwind-variants").TVReturnType<unknown, {
    root: string;
    announcement: string;
    navbar: string;
}, undefined, unknown, unknown, undefined>>;
export type StoreNavigationVariants = VariantProps<typeof storeNavigation>;
