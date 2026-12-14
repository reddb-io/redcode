export interface VizTableRow {
    readonly label: string;
    readonly values: Readonly<Record<string, string | number>>;
}
export declare function vizTableColumns(rows: readonly VizTableRow[]): string[];
export declare function serializeVizCsv(rows: readonly VizTableRow[], labelHeader?: string): string;
export declare function downloadTextFile(filename: string, content: string, mimeType: string): void;
export declare function exportStageSvg(stage: HTMLElement | null | undefined, filename: string): boolean;
export declare function slugifyFilename(title: string, ext: string): string;
