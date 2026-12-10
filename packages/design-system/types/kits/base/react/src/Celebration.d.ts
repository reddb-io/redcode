import { type ReactNode } from "react";
import type { CelebrationContract } from "../../src/core/contracts/celebration";
export interface CelebrationProps extends CelebrationContract {
    /** Wrapped trigger, badge, or milestone surface. */
    children?: ReactNode;
    /** Extra classes merged onto the root wrapper. */
    className?: string;
}
export declare function Celebration({ intensity, tone, active, triggerKey, motion, triggerOnClick, children, className, }: CelebrationProps): import("react").JSX.Element;
