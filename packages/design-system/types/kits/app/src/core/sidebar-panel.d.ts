export declare const panelWidth: {
    readonly min: 208;
    readonly initial: 272;
    readonly max: 400;
    readonly step: 8;
};
export declare function resizePanel(commit: (width: number) => void): {
    start(element: HTMLElement, id: number, x: number, width: number): void;
    move(id: number, x: number): void;
    end(id: number): void;
    key(element: HTMLElement, key: string, width: number): boolean;
};
