import { type CompactUnit } from "../viz-core";
import { type ColorToken } from "./chart-color";
export interface DashboardFacetOption {
    readonly id: string;
    readonly label: string;
    readonly count?: number;
}
export interface DashboardFacet {
    readonly id: string;
    readonly label: string;
    readonly options: readonly DashboardFacetOption[];
}
export interface GaugeGeometry {
    readonly fraction: number;
    readonly clampedValue: number;
    readonly tone: "success" | "warning" | "danger";
    readonly fillColor: string;
    readonly trackPath: string;
    readonly warningTrackPath: string;
    readonly dangerTrackPath: string;
    readonly valuePath: string;
    readonly targetPoint: {
        x: number;
        y: number;
    } | null;
    readonly formattedValue: string;
}
/**
 * Computes wide 200-degree speedometer SVG arc paths (including subtle warning
 * and danger threshold track bands), semantic tone, and optional target tick
 * coordinates for a full-bleed wallboard gauge (`viewBox="0 0 160 88"`).
 */
export declare function computeGaugeGeometry(value: number, min?: number, max?: number, warningAt?: number, dangerAt?: number, target?: number, unit?: CompactUnit, cx?: number, cy?: number, radius?: number, color?: ColorToken): GaugeGeometry;
