"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useId, useRef, useState } from "react";
import { watchInlineEditExit } from "../../src/core/focus-scope.js";
import { Button } from "./Button.js";
import { Input } from "./Input.js";
import { Textarea } from "./Textarea.js";
import { Select } from "./Select.js";
import { Icon } from "./Icon.js";
import { quietControl } from "../../src/quiet-control.variants.js";
import { inlineEdit } from "../../src/inline-edit.variants.js";
import { useFormEditContext } from "./form-edit-context.js";
import { createInlineEditSession, inlineEditDraftError, inlineEditEmpty, inlineEditReadValue } from "../../src/core/inline-edit.js";
function InlineEdit({
  label,
  description,
  icon,
  presentation = "text",
  layout = "stacked",
  control = "input",
  options,
  searchPlaceholder,
  emptyText,
  suffix,
  rows = 3,
  activateOnClick,
  saveOnBlur = false,
  editVisibility,
  sourceLabel,
  savedLabel = "Saved",
  inputType = "text",
  value,
  editing,
  defaultEditing = false,
  onValueChange,
  onEditingChange,
  validate,
  onConfirm,
  disabled = false,
  required = true,
  maxLength,
  emptyLabel: suppliedEmptyLabel,
  editLabel = "Edit",
  saveLabel = "Save",
  cancelLabel = "Cancel",
  actionStyle = "text",
  clearable = false,
  clearLabel = "Clear",
  requiredMessage = "Enter a value.",
  unavailableMessage,
  saveErrorMessage = "Could not save. Try again.",
  className,
  ref
}) {
  const id = useId();
  const emptyLabel = suppliedEmptyLabel ?? "Untitled";
  const formCtx = useFormEditContext();
  const formControlled = formCtx?.getMode() === "form" && !disabled;
  const isEmpty = inlineEditEmpty(value);
  const localEditor = Boolean(formCtx) && !formControlled;
  const resolvedVisibility = editVisibility ?? (presentation === "field" && !isEmpty ? "hover" : "always");
  const clickToEdit = activateOnClick ?? presentation === "field";
  const styles = inlineEdit({
    editVisibility: resolvedVisibility,
    presentation,
    layout,
    empty: isEmpty,
    withIcon: Boolean(icon),
    withSuffix: Boolean(suffix) && control === "input"
  });
  const [localEditing, setLocalEditing] = useState(defaultEditing);
  const active = formControlled ? Boolean(formCtx?.getEditing()) : editing ?? localEditing;
  const [state, setState] = useState(() => ({ draft: value, error: "", saving: false }));
  const isSaving = state.saving || Boolean(formControlled && formCtx?.getSaving());
  const [justSaved, setJustSaved] = useState(false);
  const savedTimer = useRef(void 0);
  const sessionRef = useRef(null);
  const session = sessionRef.current ??= createInlineEditSession(value, setState);
  const input = useRef(null);
  const textareaEl = useRef(null);
  const selectEl = useRef(null);
  const EditorContainer = localEditor ? "div" : "form";
  const formEl = useRef(null);
  const readRow = useRef(null);
  const previous = useRef({ active: false, value });
  const restoreFocus = useRef(false);
  function focusEditor() {
    if (control === "textarea") {
      textareaEl.current?.focus();
      textareaEl.current?.select();
    } else if (control === "select") {
      selectEl.current?.focus();
    } else {
      input.current?.focus();
      input.current?.select();
    }
  }
  const latestProps = useRef({ value, control, options, unavailableMessage, required, requiredMessage, validate, onValueChange, draft: state.draft });
  latestProps.current = { value, control, options, unavailableMessage, required, requiredMessage, validate, onValueChange, draft: state.draft };
  useEffect(() => {
    const was = previous.current;
    if (value !== was.value || active !== was.active) session.reset(value);
    if (!formControlled && active && (!was.active || value !== was.value)) focusEditor();
    if (!formControlled && !active && restoreFocus.current) {
      readRow.current?.querySelector("button")?.focus();
      restoreFocus.current = false;
    }
    previous.current = { active, value };
  }, [active, value, session, control, formControlled]);
  useEffect(() => {
    if (!formCtx || !formControlled) return;
    return formCtx.register({
      id,
      isDirty: () => session.state.draft !== latestProps.current.value,
      validate: () => {
        const err = inlineEditDraftError(session.state.draft, latestProps.current);
        setState((prev) => ({ ...prev, error: err }));
        return err;
      },
      focus: () => focusEditor(),
      commit: () => {
        const { draft, value: cur, onValueChange: cb } = latestProps.current;
        if (draft !== cur) cb?.(draft);
        session.reset(draft);
      },
      reset: () => {
        session.reset(latestProps.current.value);
      }
    });
  }, [formCtx, formControlled, id, session]);
  function updateDraft(next) {
    session.change(next);
    if (formControlled) formCtx?.notifyDraftChange();
  }
  useEffect(() => () => {
    session.invalidate();
    if (savedTimer.current !== void 0 && typeof window !== "undefined") window.clearTimeout(savedTimer.current);
  }, [session]);
  const focusOnError = useRef(true);
  useEffect(() => {
    if (!formControlled && active && state.error && !state.saving && focusOnError.current) focusEditor();
  }, [active, state.error, state.saving, control, formControlled]);
  function requestEditing(next, restore = true) {
    if (next && disabled) return;
    if (!next) restoreFocus.current = restore;
    if (editing === void 0) setLocalEditing(next);
    onEditingChange?.(next);
  }
  function flashSaved() {
    if (presentation !== "field" || typeof window === "undefined") return;
    setJustSaved(true);
    if (savedTimer.current !== void 0) window.clearTimeout(savedTimer.current);
    savedTimer.current = window.setTimeout(() => setJustSaved(false), 1800);
  }
  async function save(restore = true) {
    if (disabled || session.state.saving) return;
    focusOnError.current = restore;
    const result = await session.save({ control, options, unavailableMessage, required, requiredMessage, saveErrorMessage, validate, confirm: onConfirm });
    if (result.status === "committed") {
      onValueChange?.(result.value);
      requestEditing(false, restore);
      flashSaved();
    }
  }
  function cancel() {
    if (!session.state.saving) {
      session.reset(value);
      requestEditing(false);
    }
  }
  async function clearValue() {
    if (disabled || !clearable) return;
    focusOnError.current = true;
    const result = await session.clear({ saveErrorMessage, confirm: onConfirm });
    if (result.status === "committed") {
      onValueChange?.("");
      requestEditing(false);
      flashSaved();
    }
  }
  const exit = useRef(() => {
  });
  exit.current = () => {
    if (disabled || session.state.saving) return;
    if (session.state.draft === value) requestEditing(false, false);
    else void save(false);
  };
  useEffect(() => {
    if (active && !formControlled && saveOnBlur && formEl.current) {
      return watchInlineEditExit(formEl.current, () => exit.current());
    }
  }, [active, formControlled, saveOnBlur, localEditor]);
  const displayText = inlineEditReadValue(value, inputType, emptyLabel, control === "select" ? options ?? [] : void 0, unavailableMessage);
  const editorSize = !formControlled && presentation === "text" ? "sm" : "md";
  const needsColumnWrapper = layout === "row" || Boolean(description);
  const editorControl = /* @__PURE__ */ jsxs("div", { className: styles.field(), children: [
    icon && control === "input" && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.inputIcon(), children: /* @__PURE__ */ jsx(Icon, { icon, size: "sm", color: "current", focusable: "false" }) }),
    control === "textarea" ? /* @__PURE__ */ jsx(
      Textarea,
      {
        ref: textareaEl,
        rows,
        value: state.draft,
        placeholder: presentation === "field" ? emptyLabel : void 0,
        onValueChange: (next) => updateDraft(next),
        "aria-labelledby": `${id}-label`,
        form: localEditor ? "" : void 0,
        "aria-invalid": state.error ? "true" : void 0,
        "aria-describedby": state.error ? `${id}-error` : void 0,
        maxLength,
        required,
        disabled: disabled || isSaving,
        className: styles.input(),
        onKeyDown: (event) => {
          if (formControlled) return;
          if (event.key === "Escape" && !event.nativeEvent.isComposing && !session.state.saving) {
            event.preventDefault();
            event.stopPropagation();
            cancel();
          } else if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.nativeEvent.isComposing) {
            event.preventDefault();
            void save();
          }
        }
      }
    ) : control === "select" ? /* @__PURE__ */ jsx(
      Select,
      {
        ref: selectEl,
        options: options ?? [],
        placeholder: suppliedEmptyLabel,
        searchPlaceholder,
        emptyText,
        size: editorSize,
        value: state.draft,
        onValueChange: (next) => updateDraft(next),
        "aria-labelledby": `${id}-label`,
        form: localEditor ? "" : void 0,
        "aria-invalid": state.error ? "true" : void 0,
        "aria-describedby": state.error ? `${id}-error` : void 0,
        required,
        disabled: disabled || isSaving,
        className: styles.input(),
        onKeyDown: (event) => {
          if (formControlled) return;
          if (event.key === "Escape" && !session.state.saving) {
            event.preventDefault();
            event.stopPropagation();
            cancel();
          }
        }
      }
    ) : /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsx(
        Input,
        {
          ref: input,
          type: inputType,
          size: editorSize,
          value: state.draft,
          placeholder: presentation === "field" ? emptyLabel : void 0,
          onValueChange: (next) => updateDraft(next == null ? "" : String(next)),
          "aria-labelledby": `${id}-label`,
          form: localEditor ? "" : void 0,
          "aria-invalid": state.error ? "true" : void 0,
          "aria-describedby": state.error ? `${id}-error` : void 0,
          maxLength,
          required,
          disabled: disabled || isSaving,
          className: styles.input(),
          onKeyDown: (event) => {
            if (formControlled) return;
            if (event.key === "Escape" && !event.nativeEvent.isComposing && !session.state.saving) {
              event.preventDefault();
              event.stopPropagation();
              cancel();
            }
            if (event.key === "Enter" && (localEditor || event.nativeEvent.isComposing)) {
              event.preventDefault();
              if (!event.nativeEvent.isComposing) void save();
            }
          }
        }
      ),
      suffix && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.inputSuffix(), children: suffix })
    ] })
  ] });
  const editorBlock = /* @__PURE__ */ jsxs(Fragment, { children: [
    formControlled ? /* @__PURE__ */ jsx("div", { className: control === "textarea" ? styles.rowMultiline() : styles.row(), children: editorControl }) : /* @__PURE__ */ jsxs(
      EditorContainer,
      {
        ref: (node) => {
          formEl.current = node;
        },
        role: localEditor ? "group" : void 0,
        className: control === "textarea" ? styles.rowMultiline() : styles.row(),
        "aria-labelledby": `${id}-label`,
        "aria-busy": state.saving,
        onSubmit: localEditor ? void 0 : (event) => {
          event.preventDefault();
          void save();
        },
        onKeyDown: (event) => {
          if (!event.currentTarget.contains(event.target)) return;
          if (event.key === "Escape" && !event.defaultPrevented && !event.nativeEvent.isComposing && !session.state.saving) {
            event.preventDefault();
            event.stopPropagation();
            cancel();
          }
        },
        noValidate: localEditor ? void 0 : true,
        children: [
          editorControl,
          actionStyle === "icons" ? /* @__PURE__ */ jsxs("div", { className: control === "textarea" ? styles.multilineActions() : styles.iconActions(), children: [
            /* @__PURE__ */ jsx(
              Button,
              {
                type: localEditor ? "button" : "submit",
                onClick: localEditor ? () => void save() : void 0,
                size: "sm",
                "data-inline-edit-save": "",
                "aria-label": saveLabel,
                title: saveLabel,
                className: styles.iconActionBtn(),
                disabled: disabled || state.saving,
                loading: state.saving,
                children: /* @__PURE__ */ jsx(Icon, { icon: "check", size: "sm", color: "current", "aria-hidden": "true", focusable: "false", className: styles.actionIcon() })
              }
            ),
            /* @__PURE__ */ jsx(
              Button,
              {
                variant: "ghost",
                size: "sm",
                "data-inline-edit-cancel": "",
                "aria-label": cancelLabel,
                title: cancelLabel,
                className: styles.iconActionBtn(),
                disabled: state.saving,
                onClick: cancel,
                children: /* @__PURE__ */ jsx(Icon, { icon: "x", size: "sm", color: "current", "aria-hidden": "true", focusable: "false", className: styles.actionIcon() })
              }
            ),
            clearable ? /* @__PURE__ */ jsx(
              Button,
              {
                variant: "ghost",
                size: "sm",
                "data-inline-edit-clear": "",
                "aria-label": clearLabel,
                title: clearLabel,
                className: styles.iconActionClear(),
                disabled: disabled || state.saving || !value && !state.draft,
                onClick: () => void clearValue(),
                children: /* @__PURE__ */ jsx(Icon, { icon: "trash", size: "sm", color: "current", "aria-hidden": "true", focusable: "false", className: styles.actionIcon() })
              }
            ) : null
          ] }) : control === "textarea" ? /* @__PURE__ */ jsxs("div", { className: styles.multilineActions(), children: [
            clearable ? /* @__PURE__ */ jsx(
              Button,
              {
                variant: "ghost",
                size: editorSize,
                "data-inline-edit-clear": "",
                disabled: disabled || state.saving || !value && !state.draft,
                onClick: () => void clearValue(),
                children: clearLabel
              }
            ) : null,
            /* @__PURE__ */ jsx(Button, { variant: "ghost", size: editorSize, disabled: state.saving, onClick: cancel, children: cancelLabel }),
            /* @__PURE__ */ jsx(Button, { type: localEditor ? "button" : "submit", onClick: localEditor ? () => void save() : void 0, size: editorSize, disabled: disabled || state.saving, loading: state.saving, children: saveLabel })
          ] }) : /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx(Button, { type: localEditor ? "button" : "submit", onClick: localEditor ? () => void save() : void 0, size: editorSize, disabled: disabled || state.saving, loading: state.saving, children: saveLabel }),
            /* @__PURE__ */ jsx(Button, { variant: "ghost", size: editorSize, disabled: state.saving, onClick: cancel, children: cancelLabel }),
            clearable ? /* @__PURE__ */ jsx(
              Button,
              {
                variant: "ghost",
                size: editorSize,
                "data-inline-edit-clear": "",
                disabled: disabled || state.saving || !value && !state.draft,
                onClick: () => void clearValue(),
                children: clearLabel
              }
            ) : null
          ] })
        ]
      }
    ),
    state.error && /* @__PURE__ */ jsx("p", { id: `${id}-error`, role: "alert", className: styles.error(), children: state.error })
  ] });
  const readBlock = formControlled ? /* @__PURE__ */ jsx("div", { ref: readRow, className: styles.row(), children: /* @__PURE__ */ jsx("div", { "data-inline-edit-static": "", className: styles.fieldStatic(), children: /* @__PURE__ */ jsxs("span", { "data-inline-edit-value": "", className: styles.fieldValue(), children: [
    icon && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.icon(), children: /* @__PURE__ */ jsx(Icon, { icon, size: "sm", color: "current", focusable: "false" }) }),
    /* @__PURE__ */ jsx("span", { className: styles.readText(), children: displayText }),
    suffix && !isEmpty && /* @__PURE__ */ jsx("span", { className: styles.suffix(), children: suffix })
  ] }) }) }) : presentation === "field" ? /* @__PURE__ */ jsx("div", { ref: readRow, className: styles.row(), children: /* @__PURE__ */ jsxs(
    "button",
    {
      type: "button",
      "data-inline-edit-trigger": "",
      "aria-describedby": id + "-value",
      disabled,
      "aria-label": `${editLabel} ${label}`,
      className: quietControl({ ink: "foreground", class: styles.fieldTrigger() }),
      onClick: () => requestEditing(true),
      children: [
        /* @__PURE__ */ jsxs("span", { id: id + "-value", "data-inline-edit-value": "", className: styles.fieldValue(), children: [
          icon && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.icon(), children: /* @__PURE__ */ jsx(Icon, { icon, size: "sm", color: "current", focusable: "false" }) }),
          /* @__PURE__ */ jsx("span", { className: styles.readText(), children: displayText }),
          suffix && !isEmpty && /* @__PURE__ */ jsx("span", { className: styles.suffix(), children: suffix })
        ] }),
        /* @__PURE__ */ jsxs("span", { className: styles.fieldTrailing(), children: [
          justSaved && /* @__PURE__ */ jsxs("span", { "data-inline-edit-saved": "", role: "status", className: styles.savedBadge(), children: [
            "\u2713 ",
            savedLabel
          ] }),
          !disabled && /* @__PURE__ */ jsx(Icon, { icon: "pencil", size: "sm", color: "current", "aria-hidden": "true", focusable: "false", "data-inline-edit-pencil": "", className: styles.pencil() })
        ] })
      ]
    }
  ) }) : /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsxs("div", { ref: readRow, className: styles.row(), children: [
      /* @__PURE__ */ jsxs(
        "span",
        {
          "data-inline-edit-value": "",
          className: styles.value(),
          onClick: clickToEdit && !disabled ? () => requestEditing(true) : void 0,
          children: [
            icon && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.icon(), children: /* @__PURE__ */ jsx(Icon, { icon, size: "sm", color: "current", focusable: "false" }) }),
            /* @__PURE__ */ jsx("span", { className: styles.readText(), children: displayText }),
            suffix && !isEmpty && /* @__PURE__ */ jsx("span", { className: styles.suffix(), children: suffix })
          ]
        }
      ),
      /* @__PURE__ */ jsx(
        Button,
        {
          size: editorSize,
          variant: "ghost",
          className: styles.edit(),
          disabled,
          "aria-label": `${editLabel} ${label}`,
          onClick: () => requestEditing(true),
          children: editLabel
        }
      )
    ] }),
    presentation === "input" && /* @__PURE__ */ jsxs("p", { id: `${id}-status`, "data-saved-value": "", role: "status", className: styles.status(), children: [
      savedLabel,
      sourceLabel ? ` \xB7 ${sourceLabel}` : ""
    ] })
  ] });
  return /* @__PURE__ */ jsx(
    "div",
    {
      ref,
      role: "group",
      "aria-labelledby": `${id}-label`,
      "aria-describedby": presentation === "input" && !active ? `${id}-status` : void 0,
      className: styles.root({ class: className }),
      "data-inline-edit": "",
      "data-presentation": presentation,
      "data-layout": layout === "row" ? "row" : void 0,
      "data-empty": isEmpty ? "true" : void 0,
      "data-state": active ? state.saving ? "saving" : "editing" : "saved",
      children: needsColumnWrapper ? /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsxs("div", { className: styles.meta(), children: [
          /* @__PURE__ */ jsx("span", { id: `${id}-label`, className: styles.label(), children: label }),
          description && /* @__PURE__ */ jsx("p", { className: styles.description(), children: description })
        ] }),
        /* @__PURE__ */ jsx("div", { className: styles.controlColumn(), children: active ? editorBlock : readBlock })
      ] }) : /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsx("span", { id: `${id}-label`, className: styles.label(), children: label }),
        active ? editorBlock : readBlock
      ] })
    }
  );
}
export {
  InlineEdit
};
