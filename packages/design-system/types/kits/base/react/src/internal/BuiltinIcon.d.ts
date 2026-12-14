import type { ComponentPropsWithRef } from "react";
import { type BuiltinIconName, type IconColor, type IconSize } from "../../../src/core/icon";
interface Props extends Omit<ComponentPropsWithRef<"svg">, "color" | "height" | "stroke" | "strokeWidth" | "width"> {
    icon: BuiltinIconName;
    size: IconSize;
    color?: IconColor;
}
export declare function BuiltinIcon({ icon, size, color, ...rest }: Props): import("react").JSX.Element;
export {};
