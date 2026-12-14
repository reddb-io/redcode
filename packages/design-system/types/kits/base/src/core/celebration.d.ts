export declare const MOTION_LEVELS: readonly ["calm", "tactile", "expressive", "playful"];
export type MotionLevel = (typeof MOTION_LEVELS)[number];
export declare const CELEBRATION_INTENSITIES: readonly ["subtle", "spark", "celebrate"];
export type CelebrationIntensity = (typeof CELEBRATION_INTENSITIES)[number];
export declare const SPARK_COLOR_SLOTS: readonly ["primary", "success", "info", "warning"];
export type SparkColorSlot = (typeof SPARK_COLOR_SLOTS)[number];
export interface SparkParticle {
    id: number;
    /** Horizontal travel in px from origin. */
    dx: number;
    /** Vertical travel in px from origin. */
    dy: number;
    /** Particle diameter in px (tokenized to 4..7px range). */
    size: number;
    /** Stagger delay in ms. */
    delayMs: number;
    /** Flight duration in ms. */
    durationMs: number;
    /** Theme semantic slot used to paint this particle. */
    color: SparkColorSlot;
}
export interface CelebrationOptions {
    intensity?: CelebrationIntensity;
    motion?: MotionLevel;
    reducedMotion?: boolean;
    seed?: number;
}
/** The platform preference takes precedence over component and inherited motion. */
export declare function celebrationMotion(requested: MotionLevel | undefined, reduced: boolean): MotionLevel;
/** Compute deterministic radial spark particles for a positive-feedback moment. */
export declare function computeSparks(options?: CelebrationOptions): SparkParticle[];
