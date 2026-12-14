import { formatCompactNumber, type CompactUnit, type Domain } from "../viz-core";
/** Keep the chart geometry and its interaction rows on one responsive pitch. */
export declare function chartRowSize(height: number): string;
/** Keep text on a legible surface even for a caller-supplied series color. */
export declare function chartLabelSurface(color: string): string;
export declare function seriesColor(index: number): string;
export type SemanticTone = "neutral" | "info" | "success" | "warning" | "danger";
export declare function semanticColor(tone?: SemanticTone): string;
export interface SmallMultipleSeries {
    readonly id: string;
    readonly label: string;
    readonly subtitle?: string;
    readonly values: readonly number[];
    readonly labels?: readonly string[];
    readonly color?: string;
}
export interface SmallMultipleTileModel {
    readonly id: string;
    readonly label: string;
    readonly subtitle?: string;
    readonly color: string;
    readonly latest: number;
    readonly deltaPercent: number | null;
    readonly linePath: string;
    readonly areaPath: string;
    readonly points: readonly {
        x: number;
        y: number;
        value: number;
        label: string;
    }[];
}
export declare function buildSmallMultiplesModel(series: readonly SmallMultipleSeries[], tileWidth?: number, tileHeight?: number, sharedScale?: boolean): {
    tiles: SmallMultipleTileModel[];
    sharedDomain: Domain;
};
export interface PercentilePoint {
    readonly x: number;
    readonly label?: string;
    readonly p50: number;
    readonly p90: number;
    readonly p95: number;
    readonly p99: number;
}
export interface PercentileFanGeometry {
    readonly width: number;
    readonly height: number;
    readonly padLeft: number;
    readonly padRight: number;
    readonly padTop: number;
    readonly padBottom: number;
    readonly yDomain: Domain;
    readonly band99Path: string;
    readonly band95Path: string;
    readonly band90Path: string;
    readonly medianPath: string;
    readonly xs: readonly number[];
    readonly ys50: readonly number[];
    readonly ys99: readonly number[];
}
export declare function buildPercentileFanGeometry(data: readonly PercentilePoint[], width: number, height: number): PercentileFanGeometry;
export interface StateTimelineSegment {
    readonly id?: string;
    readonly start: number;
    readonly end: number;
    readonly state: string;
    readonly tone?: SemanticTone;
    readonly color?: string;
    readonly detail?: string;
}
export interface StateTimelineRow {
    readonly id: string;
    readonly label: string;
    readonly segments: readonly StateTimelineSegment[];
}
export declare function stateSegmentColor(seg: StateTimelineSegment): string;
export declare function stateTimelineDomain(rows: readonly StateTimelineRow[]): Domain;
export interface HorizonSeries {
    readonly id: string;
    readonly label: string;
    readonly values: readonly number[];
    readonly labels?: readonly string[];
    readonly color?: string;
}
export declare function buildHorizonBandPaths(values: readonly number[], width: number, height: number, bands: number, maxVal: number): string[];
export interface BulletItem {
    readonly id: string;
    readonly label: string;
    readonly subtitle?: string;
    readonly value: number;
    readonly target: number;
    readonly max?: number;
    /** Qualitative threshold stops sorted ascending (e.g. `[60, 85, 100]`). */
    readonly ranges?: readonly [number, number, number];
    readonly unit?: CompactUnit;
    readonly color?: string;
}
export declare function bulletItemPercent(value: number, max: number): number;
export interface DumbbellItem {
    readonly id: string;
    readonly label: string;
    readonly before: number;
    readonly after: number;
    readonly group?: string;
}
export declare function dumbbellDomain(items: readonly DumbbellItem[]): Domain;
export interface FunnelStage {
    readonly id: string;
    readonly label: string;
    readonly value: number;
    readonly color?: string;
}
export interface FunnelStageModel {
    readonly id: string;
    readonly label: string;
    readonly value: number;
    readonly color: string;
    readonly ratioOfTop: number;
    readonly stepConversion: number;
    readonly dropOffPercent: number;
}
export declare function buildFunnelModel(stages: readonly FunnelStage[]): FunnelStageModel[];
export interface FunnelTrapezoid {
    readonly stage: FunnelStageModel;
    readonly y0: number;
    readonly y1: number;
    readonly midY: number;
    readonly topHalfWidth: number;
    readonly bottomHalfWidth: number;
    readonly midHalfWidth: number;
    readonly path: string;
    readonly valueText: string;
    readonly labelPlacement: "inside" | "outside";
    readonly labelX: number;
    readonly leaderStartX: number;
    readonly leaderEndX: number;
}
/**
 * Computes continuous connected trapezoid paths for a FunnelChart plus adaptive
 * inside/outside label placement so narrow stages (e.g. 6.6%) render their exact
 * value cleanly in the open space beside the funnel neck with zero truncation.
 */
export declare function buildFunnelTrapezoids(stages: readonly FunnelStageModel[], svgWidth: number, rowHeight: number, format: (value: number) => string): FunnelTrapezoid[];
export interface FlameNode {
    readonly id: string;
    readonly name: string;
    /** Total inclusive duration/bytes/samples of this frame (must be >= sum of children). */
    readonly value: number;
    /** Optional start offset within the root timeline (enables authentic async/wait gaps). */
    readonly start?: number;
    readonly category?: string;
    readonly children?: readonly FlameNode[];
}
export interface PositionedFlameFrame {
    readonly id: string;
    readonly name: string;
    readonly category?: string;
    readonly value: number;
    readonly selfValue: number;
    readonly selfRatio: number;
    readonly isWait: boolean;
    readonly depth: number;
    /** Normalized `[0..1]` start and width relative to the zoomed root frame. */
    readonly x0: number;
    readonly width: number;
    readonly startTime: number;
    readonly endTime: number;
    readonly percentOfRoot: number;
    readonly color: string;
    readonly node: FlameNode;
}
export interface FlameBreadcrumb {
    readonly id: string;
    readonly name: string;
    readonly value: number;
}
export interface FlameGraphLayout {
    readonly frames: readonly PositionedFlameFrame[];
    readonly maxDepth: number;
    readonly totalValue: number;
    readonly startTime: number;
    readonly rootTotal: number;
    readonly windowStartFrac: number;
    readonly windowWidthFrac: number;
    readonly breadcrumbs: readonly FlameBreadcrumb[];
    readonly ticks: readonly {
        frac: number;
        time: number;
    }[];
}
export declare function findFlameNode(root: FlameNode, id: string | null): FlameNode;
export declare function layoutFlameGraph(root: FlameNode, zoomedId?: string | null): FlameGraphLayout;
export { formatCompactNumber };
