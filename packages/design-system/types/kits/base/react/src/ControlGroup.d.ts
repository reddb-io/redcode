import type { ComponentPropsWithRef } from "react";
import type { ControlSize } from "../../src/core/control-size";
import { type ControlGroupOrientation } from "../../src/control-group.variants";
export interface ControlGroupProps extends Omit<ComponentPropsWithRef<"div">, "role"> {
    /** Accessible name for the related controls. */
    label: string;
    /** Visual flow without changing keyboard order. */
    orientation?: ControlGroupOrientation;
    /** Shared control height propagated to nested DS controls (ADR 0054). */
    size?: ControlSize;
}
export declare function ControlGroup({ label, orientation, size, className, ...rest }: ControlGroupProps): import("react").JSX.Element;
