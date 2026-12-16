import type { ComponentPropsWithRef, ReactNode } from "react";
import { type CalloutContract } from "../../src/core/contracts/editorial";
export interface CalloutProps extends CalloutContract, Omit<ComponentPropsWithRef<"aside">, "title" | "children"> {
    /** Document content, shown while expanded. */
    children: ReactNode;
    /** Called after the reader toggles the note. */
    onOpenChange?: (open: boolean) => void;
}
export declare function Callout(props: CalloutProps): import("react").JSX.Element;
