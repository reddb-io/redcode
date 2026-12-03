import { type ReactNode } from "react";
export type { NavbarLogo } from "../../src/core/navbar";
import type { NavbarContract } from "../../src/core/contracts/navbar";
export interface NavbarProps extends NavbarContract {
    /** Custom identity rendered in place of the standard Logo in both arrangements. */
    brand?: ReactNode;
    /** Inline controls alongside the identity, present in both arrangements. */
    leading?: ReactNode;
    /** Trailing controls in the rail and compact panel. */
    actions?: ReactNode;
    /** Reports changes to the compact panel's open state. */
    onOpenChange?: (open: boolean) => void;
    /** Additional landmark classes. */
    className?: string;
}
export declare function Navbar(props: NavbarProps): import("react").JSX.Element;
