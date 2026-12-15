import { type ReactNode } from "react";
import type { SettingsOverviewContract } from "../../src/core/contracts/settingsoverview";
export interface SettingsOverviewProps extends SettingsOverviewContract {
    /** Search, title or density controls beside the disclosure action. */
    toolbar?: ReactNode;
    /** Settings sections in reading order. */
    children?: ReactNode;
    /** Reports the requested closed keys after toggling the visible groups. */
    onCollapsedChange?: (keys: readonly string[]) => void;
    /** Additional root classes. */
    className?: string;
}
export declare function SettingsOverview({ label, sections, collapsed, expandLabel, collapseLabel, onCollapsedChange, toolbar, children, className }: SettingsOverviewProps): import("react").JSX.Element;
