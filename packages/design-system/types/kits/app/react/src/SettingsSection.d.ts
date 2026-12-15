import { type ReactNode } from "react";
import type { SettingsSectionContract } from "../../src/core/contracts/settingssection";
export interface SettingsSectionProps extends SettingsSectionContract {
    /** Decorative leading glyph. */
    icon?: ReactNode;
    /** Content controlled by this section. */
    children?: ReactNode;
    /** Local commands below the content. */
    actions?: ReactNode;
    /** Requests the next disclosure state. */
    onOpenChange?: (open: boolean) => void;
    /** Additional root classes. */
    className?: string;
}
export declare function SettingsSection({ title, count, open, onOpenChange, icon, children, actions, className }: SettingsSectionProps): import("react").JSX.Element;
