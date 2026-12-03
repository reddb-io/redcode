import { type DashboardPeriod, type DashboardPeriodFilterContract } from "../../src/dashboard-period";
export interface DashboardPeriodFilterProps extends DashboardPeriodFilterContract {
    /** Reports a completed calendar selection, relative shortcut or field clear. */
    onValueChange: (value: DashboardPeriod | null) => void;
}
export declare function DashboardPeriodFilter(props: DashboardPeriodFilterProps): import("react").JSX.Element;
export default DashboardPeriodFilter;
