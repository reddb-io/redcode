import { type ComponentPropsWithRef } from "react";
import { type FormEditContract } from "../../src/core/form-edit";
export interface FormProps extends ComponentPropsWithRef<"form">, FormEditContract {
    /** Reports changes to form-level editing state when `editMode="form"`. */
    onEditingChange?: (editing: boolean) => void;
    /** Reports whether form-level batch persistence is currently in flight. */
    onSavingChange?: (saving: boolean) => void;
    /** Optional async persistence hook invoked after all child fields validate in `editMode="form"`. */
    onConfirm?: () => void | Promise<void>;
}
/** Native submission, validation, reset and refs; supports optional form-level batch editing (`editMode="form"`). */
export declare function Form({ editMode, editing, defaultEditing, onEditingChange, onSavingChange, onConfirm, showActions, actionsAlign, measure, dividers, formatEditStatus, editLabel, saveLabel, cancelLabel, savedLabel, saveErrorMessage, onSubmit, onKeyDown, className, children, ...rest }: FormProps): import("react").JSX.Element;
