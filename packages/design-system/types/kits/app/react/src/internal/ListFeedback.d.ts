import { type CollectionView } from "@reddb-io/design-system/base";
interface Props {
    view: CollectionView;
    errorMessage: string;
    refreshingLabel: string;
    retryLabel: string;
    onRetry?: () => void;
}
export declare function ListFeedback({ view, errorMessage, refreshingLabel, retryLabel, onRetry }: Props): import("react").JSX.Element | null;
export {};
