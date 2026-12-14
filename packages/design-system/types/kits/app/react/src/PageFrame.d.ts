import type { ComponentPropsWithRef, ReactNode } from "react";
import type { PageFrameContract } from "../../src/core/contracts/pageframe";
export interface PageFrameProps extends PageFrameContract, Omit<ComponentPropsWithRef<"div">, keyof PageFrameContract | "children"> {
    /** Custom header context replacing the generated Breadcrumbs trail. */
    context?: ReactNode;
    /** Page-level trailing actions or status badges rendered on the right edge of PageHeading. */
    actions?: ReactNode;
    /** Main page sections (Cards, DataTables, Charts), spaced automatically by layout rhythm. */
    children?: ReactNode;
    /** Optional secondary inspector column rendered beside main content in `layout="detail"`. */
    aside?: ReactNode;
    /** Extra classes merged onto the outer PageFrame root. */
    className?: string;
}
export declare function PageFrame({ title, description, layout, breadcrumbs, breadcrumbsLabel, context, actions, children, aside, className, ...rest }: PageFrameProps): import("react").JSX.Element;
