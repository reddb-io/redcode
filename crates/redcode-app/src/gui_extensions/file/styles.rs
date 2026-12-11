//! 1:1 port of `packages/gui-extensions/src/file/styles.ts`.

/// Inline stylesheet imported from `@opencode/ui/file-tree.css`.
pub const FILE_TREE_STYLES: &str = r#"@property --file-tree-v2-row-overlay {
  syntax: "<color>";
  inherits: true;
  initial-value: transparent;
}

[data-component="file-tree-v2"] {
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: max-content;
  min-width: 100%;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"] {
  --file-tree-v2-row-overlay: transparent;

  box-sizing: border-box;
  width: 100%;
  min-width: max-content;
  height: 28px;
  display: flex;
  align-items: center;
  justify-content: flex-start;
  gap: 6px;
  padding-inline-end: 8px;
  overflow: clip;
  border: none;
  border-radius: var(--reddb-radius-md);
  background-color: transparent;
  color: var(--v2-text-text-muted);
  text-align: start;
  cursor: pointer;
  scroll-margin-block: 8px;
  transition:
    background-color 120ms ease,
    color 120ms ease,
    --file-tree-v2-row-overlay 120ms ease;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-label"] {
  margin-inline-end: 12px;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-ignored] {
  color: var(--v2-text-text-muted);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"]:hover {
  --file-tree-v2-row-overlay: var(--ui-state-hover);

  background-color: var(--ui-state-hover);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-selected] {
  --file-tree-v2-row-overlay: var(--ui-state-pressed);

  color: var(--v2-text-text-base);
  background-color: var(--ui-state-pressed);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-selected]:hover {
  background-color: var(--ui-state-pressed);
}

[data-component="file-tree-v2"]
  [data-slot="file-tree-v2-context-trigger"][data-context-menu-open]
  [data-slot="file-tree-v2-row"]:not([data-selected]) {
  --file-tree-v2-row-overlay: var(--ui-state-hover);

  background-color: var(--ui-state-hover);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-guide"] {
  position: absolute;
  top: 0;
  margin-top: -2px;
  height: calc(100% + 2px);
  width: 1px;
  pointer-events: none;
  background-color: var(--v2-border-border-muted);
  opacity: 0;
}

[data-component="file-tree-v2"]:hover [data-slot="file-tree-v2-guide"] {
  opacity: 0.5;
}

[data-component="file-tree-v2"] .filetree-icon--mono {
  color: var(--v2-text-text-muted);
}

[data-component="file-tree-v2"] .filetree-iconpair .filetree-icon--color {
  opacity: 0;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-selected] .filetree-iconpair .filetree-icon--color {
  opacity: 1;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-selected] .filetree-iconpair .filetree-icon--mono {
  opacity: 0;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-chevron"] {
  color: var(--v2-text-text-muted);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-chevron"] svg {
  transition: transform 120ms ease;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-chevron"]:not([data-expanded]) svg {
  transform: rotate(-90deg);
}

[data-component="file-tree-v2"]:dir(rtl) [data-slot="file-tree-v2-chevron"]:not([data-expanded]) svg {
  transform: rotate(90deg);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-row"][data-selected] [data-slot="file-tree-v2-chevron"] {
  color: var(--v2-text-text-base);
}

[data-component="file-tree-v2"] .filetree-iconpair {
  position: relative;
  display: inline-flex;
  width: 16px;
  height: 16px;
}

[data-component="file-tree-v2"] .filetree-iconpair [data-component="file-icon"] {
  position: absolute;
  inset: 0;
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"] {
  box-sizing: border-box;
  flex: none;
  position: sticky;
  inset-inline-end: 8px;
  z-index: 1;
  display: flex;
  flex-direction: row;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  font-size: var(--reddb-type-caption-font-size);
  font-weight: var(--reddb-font-weight-medium);
  line-height: 1;
  letter-spacing: 0;
  text-align: center;
  text-transform: uppercase;
  font-variant-numeric: tabular-nums lining-nums;
  font-feature-settings:
    "tnum" on,
    "lnum" on;
  background:
    linear-gradient(var(--file-tree-v2-row-overlay), var(--file-tree-v2-row-overlay)), var(--v2-background-bg-base);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"]::before {
  content: "";
  position: absolute;
  inset-block: 0;
  inset-inline-end: 100%;
  width: 16px;
  pointer-events: none;
  background:
    linear-gradient(to right, transparent, var(--file-tree-v2-row-overlay)),
    linear-gradient(to right, transparent, var(--v2-background-bg-base));
}

[data-component="file-tree-v2"]:dir(rtl) [data-slot="file-tree-v2-change"]::before {
  background:
    linear-gradient(to left, transparent, var(--file-tree-v2-row-overlay)),
    linear-gradient(to left, transparent, var(--v2-background-bg-base));
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"]::after {
  content: "";
  position: absolute;
  inset-block: 0;
  inset-inline-start: 100%;
  width: 16px;
  pointer-events: none;
  background:
    linear-gradient(var(--file-tree-v2-row-overlay), var(--file-tree-v2-row-overlay)), var(--v2-background-bg-base);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"][data-change="modified"] {
  color: var(--v2-state-fg-info);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"][data-change="added"] {
  color: var(--v2-state-fg-success);
}

[data-component="file-tree-v2"] [data-slot="file-tree-v2-change"][data-change="deleted"] {
  color: var(--v2-state-fg-danger);
}"#;

/// Inline stylesheet imported from `./artifact-view.css`.
pub const ARTIFACT_VIEW_STYLES: &str = r#"/* The control defaults to a fixed 232px with equal segments; here it hugs its two labels. */
[data-slot="artifact-toolbar"] [data-slot="segmented-control-v2"] {
  width: auto;
}

[data-slot="artifact-toolbar"] [data-slot="segmented-control-v2-item"] {
  flex: 0 0 auto;
  padding: 0 14px;
}

/* Shrink-wrapped segments round the label box down a fraction; the ellipsis overflow then clips glyph edges. */
[data-slot="artifact-toolbar"] [data-slot="segmented-control-v2-item-label"] {
  overflow: visible;
  max-width: none;
}

[data-slot="artifact-stage"] {
  --artifact-check: color-mix(in oklch, var(--v2-text-text-base) 5%, transparent);
  background-color: var(--v2-background-bg-deep);
}

[data-slot="artifact-stage"][data-checker] {
  background-image:
    linear-gradient(45deg, var(--artifact-check) 25%, transparent 25%),
    linear-gradient(-45deg, var(--artifact-check) 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, var(--artifact-check) 75%),
    linear-gradient(-45deg, transparent 75%, var(--artifact-check) 75%);
  background-size: 16px 16px;
  background-position:
    0 0,
    0 8px,
    8px -8px,
    -8px 0;
}

[data-slot="artifact-media"] {
  display: block;
  border-radius: 4px;
  box-shadow:
    0 0 0 0.5px var(--v2-border-border-base),
    0 12px 32px -12px color-mix(in oklch, var(--v2-text-text-base) 25%, transparent);
}

[data-slot="artifact-stage"][data-zoom="fit"] [data-slot="artifact-media"] {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
}

[data-slot="artifact-stage"][data-zoom="fit"][data-overflow] [data-slot="artifact-media"] {
  cursor: zoom-in;
}

[data-slot="artifact-stage"][data-zoom="actual"] [data-slot="artifact-media"] {
  cursor: zoom-out;
}

[data-slot="artifact-table"] {
  border-collapse: separate;
  border-spacing: 0;
  font-variant-numeric: tabular-nums;
}

[data-slot="artifact-table"] th,
[data-slot="artifact-table"] td {
  padding: 5px 12px;
  border-bottom: 1px solid var(--v2-border-border-muted);
  border-inline-end: 1px solid var(--v2-border-border-muted);
  white-space: pre;
  max-width: 40ch;
  overflow: hidden;
  text-overflow: ellipsis;
  text-align: start;
  line-height: var(--line-height-compact);
}

[data-slot="artifact-table"] th {
  position: sticky;
  top: 0;
  z-index: 1;
  background: var(--v2-background-bg-layer-01);
  font-weight: var(--font-weight-medium);
  color: var(--v2-text-text-muted);
}

[data-slot="artifact-table"] tbody tr:hover td {
  background: color-mix(in oklch, var(--v2-text-text-base) 3%, transparent);
}

[data-slot="artifact-table"] td[data-index] {
  color: var(--v2-text-text-faint);
  text-align: end;
  user-select: none;
}

[data-slot="artifact-properties"] {
  margin-block-end: 24px;
  padding-block-end: 18px;
  border-block-end: 1px solid var(--v2-border-border-muted);
  font-size: 13px;
  line-height: 18px;
}

[data-slot="artifact-properties"] dl {
  display: grid;
  grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
  gap: 5px 20px;
  margin: 0;
}

[data-slot="artifact-properties"] dt {
  max-width: 18ch;
  overflow-wrap: anywhere;
  color: var(--v2-text-text-muted);
}

[data-slot="artifact-properties"] dd {
  min-width: 0;
  margin: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
  color: var(--v2-text-text-base);
}

[data-slot="artifact-properties"] dd[data-code] {
  font-family: var(--font-family-mono);
  font-size: 12px;
}

[data-slot="artifact-properties-more"] {
  margin-block-start: 9px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--v2-text-text-muted);
  font: inherit;
  cursor: pointer;
}

[data-slot="artifact-properties-more"]:hover {
  color: var(--v2-text-text-base);
}

[data-slot="artifact-properties-more"]:focus-visible {
  border-radius: 4px;
  outline: 2px solid var(--v2-border-border-focus);
  outline-offset: 2px;
}

@media (max-width: 520px) {
  [data-slot="artifact-markdown-page"] {
    padding-inline: 20px;
  }

  [data-slot="artifact-properties"] dl {
    grid-template-columns: minmax(0, 1fr);
    gap: 1px;
  }

  [data-slot="artifact-properties"] dd + dt {
    margin-block-start: 6px;
  }
}"#;

/// Inline stylesheet imported from `./mobile.css`.
pub const MOBILE_STYLES: &str = r#"[data-slot="session-mobile-files"] [data-component="line-comment-v2"] {
  max-width: none;
}

[data-slot="session-mobile-files"][data-browsing="true"] {
  [data-component="session-review-v2-sidebar-root"] {
    width: 100%;
  }

  [data-slot="session-review-v2-sidebar"] {
    width: 100% !important;
    border-inline-end: 0;
  }

  [data-slot="session-review-v2-preview"] {
    display: none;
  }
}"#;

/// Ordered list of inline stylesheets bundled by the file extension.
pub const STYLE_PARTS: [&str; 3] = [FILE_TREE_STYLES, ARTIFACT_VIEW_STYLES, MOBILE_STYLES];

/// Combined file extension stylesheet (`[tree, artifact, mobile].join("\n")`).
pub fn styles() -> String {
    STYLE_PARTS.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_file_tree_artifact_and_mobile_styles_in_order() {
        let combined = styles();
        let tree_idx = combined
            .find(r#"[data-component="file-tree-v2"]"#)
            .expect("missing file-tree styles");
        let artifact_idx = combined
            .find(r#"[data-slot="artifact-stage"]"#)
            .expect("missing artifact-view styles");
        let mobile_idx = combined
            .find(r#"[data-slot="session-mobile-files"]"#)
            .expect("missing mobile styles");

        assert!(tree_idx < artifact_idx);
        assert!(artifact_idx < mobile_idx);
        assert_eq!(
            combined,
            format!("{FILE_TREE_STYLES}\n{ARTIFACT_VIEW_STYLES}\n{MOBILE_STYLES}")
        );
    }
}
