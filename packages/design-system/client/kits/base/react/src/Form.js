"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useMemo, useRef, useState } from "react";
import { ControlSizeReactContext } from "./control-size-context.js";
import { Button } from "./Button.js";
import { form, formEditBar, formFields } from "../../src/form.variants.js";
import { FormEditReactContext } from "./form-edit-context.js";
import { defaultEditStatus, validateEditBatch } from "../../src/core/form-edit.js";
function Form({
  editMode,
  editing,
  defaultEditing = false,
  onEditingChange,
  onSavingChange,
  onConfirm,
  showActions = true,
  actionsAlign = "end",
  measure = "full",
  dividers = false,
  formatEditStatus = defaultEditStatus,
  editLabel = "Edit",
  saveLabel = "Save changes",
  cancelLabel = "Cancel",
  savedLabel = "Saved",
  saveErrorMessage = "Could not save changes. Try again.",
  onSubmit,
  onKeyDown,
  className,
  children,
  ...rest
}) {
  const [localEditing, setLocalEditing] = useState(defaultEditing);
  const active = editing ?? localEditing;
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState("");
  const [justSaved, setJustSaved] = useState(false);
  const [dirtyVersion, setDirtyVersion] = useState(0);
  const savedTimer = useRef(void 0);
  const fieldsRef = useRef(/* @__PURE__ */ new Map());
  const latest = useRef({ editMode, active, saving });
  latest.current = { editMode, active, saving };
  const barStyles = formEditBar({ actionsAlign });
  const fieldsClass = formFields({ measure, dividers });
  const dirtyCount = useMemo(() => {
    void dirtyVersion;
    let count = 0;
    for (const handle of fieldsRef.current.values()) {
      if (handle.isDirty()) count += 1;
    }
    return count;
  }, [dirtyVersion]);
  const contextValue = useMemo(
    () => ({
      getMode: () => latest.current.editMode ?? "field",
      getEditing: () => latest.current.active,
      getSaving: () => latest.current.saving,
      register: (handle) => {
        fieldsRef.current.set(handle.id, handle);
        setDirtyVersion((v) => v + 1);
        return () => {
          fieldsRef.current.delete(handle.id);
          setDirtyVersion((v) => v + 1);
        };
      },
      notifyDraftChange: () => setDirtyVersion((v) => v + 1)
    }),
    [editMode, active, saving]
  );
  useEffect(() => () => {
    if (savedTimer.current !== void 0 && typeof window !== "undefined") window.clearTimeout(savedTimer.current);
  }, []);
  function setEditingState(next) {
    setFormError("");
    if (editing === void 0) setLocalEditing(next);
    onEditingChange?.(next);
  }
  function cancelBatch() {
    if (saving) return;
    for (const handle of fieldsRef.current.values()) handle.reset();
    setDirtyVersion((v) => v + 1);
    setEditingState(false);
  }
  async function saveBatch() {
    setSaving(true);
    onSavingChange?.(true);
    try {
      await onConfirm?.();
      for (const handle of fieldsRef.current.values()) handle.commit();
      setDirtyVersion((v) => v + 1);
      setEditingState(false);
      if (typeof window !== "undefined") {
        setJustSaved(true);
        if (savedTimer.current !== void 0) window.clearTimeout(savedTimer.current);
        savedTimer.current = window.setTimeout(() => setJustSaved(false), 2e3);
      }
    } catch {
      setFormError(saveErrorMessage);
    } finally {
      setSaving(false);
      onSavingChange?.(false);
    }
  }
  function handleSubmit(event) {
    if (editMode === "form") {
      event.preventDefault();
      if (active) {
        if (saving) return;
        setFormError("");
        const skipNative = rest.noValidate || event.nativeEvent.submitter?.hasAttribute("formnovalidate");
        if (!validateEditBatch(fieldsRef.current.values(), skipNative ? void 0 : event.currentTarget)) return;
        void saveBatch();
      }
      onSubmit?.(event);
      return;
    }
    onSubmit?.(event);
  }
  function handleKeyDown(event) {
    onKeyDown?.(event);
    if (editMode === "form" && active && event.key === "Escape" && event.currentTarget.contains(event.target) && !event.defaultPrevented && !event.nativeEvent.isComposing && !saving) {
      event.preventDefault();
      cancelBatch();
    }
  }
  return /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: "md", children: /* @__PURE__ */ jsx(FormEditReactContext.Provider, { value: contextValue, children: /* @__PURE__ */ jsxs(
    "form",
    {
      ...rest,
      noValidate: editMode === "form" && active ? true : rest.noValidate,
      "data-edit-mode": editMode,
      "data-editing": editMode === "form" ? active ? "true" : "false" : void 0,
      "aria-busy": editMode === "form" && saving ? true : rest["aria-busy"],
      onSubmit: handleSubmit,
      onKeyDown: handleKeyDown,
      className: form({ dividers: measure === "full" && dividers, editBar: editMode === "form" && showActions, class: className }),
      children: [
        measure !== "full" ? /* @__PURE__ */ jsx("div", { "data-form-fields": "", className: fieldsClass, children }) : children,
        editMode === "form" && !showActions && formError ? /* @__PURE__ */ jsx("p", { role: "alert", className: barStyles.error(), children: formError }) : null,
        editMode === "form" && showActions ? /* @__PURE__ */ jsxs("div", { "data-form-edit-bar": "", className: barStyles.bar(), children: [
          /* @__PURE__ */ jsx("div", { children: formError ? /* @__PURE__ */ jsx("p", { role: "alert", className: barStyles.error(), children: formError }) : active ? /* @__PURE__ */ jsx("span", { className: barStyles.status(), children: formatEditStatus(dirtyCount) }) : justSaved ? /* @__PURE__ */ jsxs("span", { "data-form-saved": "", role: "status", className: barStyles.saved(), children: [
            "\u2713 ",
            savedLabel
          ] }) : null }),
          /* @__PURE__ */ jsx("div", { className: barStyles.actions(), children: active ? /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx(Button, { variant: "ghost", disabled: saving, onClick: cancelBatch, children: cancelLabel }),
            /* @__PURE__ */ jsx(Button, { type: "submit", variant: "primary", disabled: saving, loading: saving, children: saveLabel })
          ] }) : /* @__PURE__ */ jsx(
            Button,
            {
              type: "button",
              variant: "secondary",
              icon: "pencil",
              "data-form-edit-trigger": "",
              onClick: () => setEditingState(true),
              children: editLabel
            }
          ) })
        ] }) : null
      ]
    }
  ) }) });
}
export {
  Form
};
