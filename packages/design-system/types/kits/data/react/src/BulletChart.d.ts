import { type BulletItem } from "../../src/core/dense-charts";
export type { BulletItem };
export interface BulletChartProps {
    /** Bullet rows displaying actual value, target marker, and optional qualitative bands. */
    items: readonly BulletItem[];
    /** Accessible chart description. */
    label?: string;
    /** Optional custom value formatter overriding each item's `unit`. */
    format?: (value: number, item: BulletItem) => string;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function BulletChart({ items, label, format, className, }: BulletChartProps): import("react").JSX.Element;
export default BulletChart;
