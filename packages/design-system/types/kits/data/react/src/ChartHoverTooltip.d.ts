import { type ChartTooltipPayload } from "../../src/core/chart-tooltip";
export interface ChartHoverTooltipProps {
    payload: ChartTooltipPayload | null;
}
/**
 * Floating translucent hover tooltip shared by all React Data Kit charts (ADR 0065).
 * Mirrors `kits/data/src/internal/ChartHoverTooltip.svelte`.
 */
export declare function ChartHoverTooltip({ payload }: ChartHoverTooltipProps): import("react").JSX.Element | null;
