import type { ReactNode } from "react";
import { type SnackbarContract } from "../../src/core/contracts/snackbar";
export interface SnackbarProps extends SnackbarContract {
    /** Decorative content before the message. Defaults to the tone mark. */
    leading?: ReactNode;
    /** Decorative content inside the circular action. Requires a named action and takes precedence over its icon. */
    actionVisual?: ReactNode;
}
export declare function Snackbar({ message, tone, presentation, visible, position, motion, action, leading, actionVisual }: SnackbarProps): import("react").JSX.Element;
