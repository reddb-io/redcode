function validateEditBatch(fields, form) {
  let firstInvalid;
  for (const field of fields) {
    if (field.validate() && !firstInvalid) firstInvalid = field;
  }
  if (firstInvalid) {
    firstInvalid.focus();
    return false;
  }
  return form?.reportValidity() ?? true;
}
function defaultEditStatus(count) {
  if (!count) return "Editing form \xB7 Esc to cancel";
  return count + (count === 1 ? " unsaved change" : " unsaved changes");
}
const FORM_EDIT_CONTEXT_KEY = /* @__PURE__ */ Symbol("reddb:form-edit-context");
export {
  FORM_EDIT_CONTEXT_KEY,
  defaultEditStatus,
  validateEditBatch
};
