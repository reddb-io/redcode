import type { ComponentPropsWithRef, ReactNode } from "react";
import { type HighlightContract } from "../../src/core/contracts/editorial";
export interface HighlightProps extends HighlightContract, Omit<ComponentPropsWithRef<"strong">, "title" | "children"> {
    /** Inline text to emphasize. */
    children: ReactNode;
}
export declare function Highlight({ variant, tone, className, children, ...rest }: HighlightProps): import("react").JSX.Element;
