import type { ComponentPropsWithRef, ReactNode } from "react";
import { type BlockquoteContract } from "../../src/core/contracts/editorial";
export interface BlockquoteProps extends BlockquoteContract, Omit<ComponentPropsWithRef<"figure">, "title" | "children"> {
    /** Quoted material. */
    children: ReactNode;
}
export declare function Blockquote({ tone, attribution, cite, className, children, ...rest }: BlockquoteProps): import("react").JSX.Element;
