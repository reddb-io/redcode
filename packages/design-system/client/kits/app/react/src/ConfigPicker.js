"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { Badge, Input, RadialProgress, quietControl } from "@reddb-io/design-system/base";
import {
  filterConfigPickerItems,
  resolveConfigPickerDetail
} from "../../src/core/contracts/configpicker.js";
import { configPicker } from "../../src/composites/config-picker.variants.js";
function ConfigPicker({
  label,
  heading,
  items,
  value,
  subValue,
  placeholder = "Select\u2026",
  searchable = true,
  searchPlaceholder = "Search\u2026",
  emptyMessage = "No matching options",
  side = "bottom",
  open,
  defaultOpen = false,
  disabled = false,
  footerPanel,
  onSelect,
  onOpenChange,
  className
}) {
  const [localOpen, setLocalOpen] = useState(defaultOpen);
  const isOpen = open ?? localOpen;
  const [query, setQuery] = useState("");
  const [hoveredKey, setHoveredKey] = useState(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [activeSubIndex, setActiveSubIndex] = useState(0);
  const [focusZone, setFocusZone] = useState("main");
  const [flyoutSide, setFlyoutSide] = useState("end");
  const [effectiveSide, setEffectiveSide] = useState(side);
  const triggerEl = useRef(null);
  const rootEl = useRef(null);
  const panelEl = useRef(null);
  const searchEl = useRef(null);
  const filtered = useMemo(() => filterConfigPickerItems(items, query), [items, query]);
  const selectedItem = items.find((item) => item.id === value);
  const triggerDetail = selectedItem ? resolveConfigPickerDetail(selectedItem, value, subValue) : void 0;
  const styles = configPicker({ side: effectiveSide, flyoutSide });
  const activeFlyoutEntry = useMemo(() => {
    if (!isOpen || !hoveredKey) return null;
    if (footerPanel && hoveredKey === `__footer__:${footerPanel.id}`) {
      return { kind: "footer", panel: footerPanel };
    }
    const found = filtered.find((entry) => entry.item.id === hoveredKey);
    if (!found) return null;
    const subOptions = found.matchedSubOptions ?? found.item.subOptions;
    if (!subOptions?.length) return null;
    return { kind: "sub", item: found.item, subOptions };
  }, [isOpen, hoveredKey, footerPanel, filtered]);
  function accentClass(accent) {
    return configPicker({ accent: accent ?? "series-1" }).iconSlot();
  }
  function setOpenState(next) {
    if (next && disabled) return;
    if (open === void 0) setLocalOpen(next);
    onOpenChange?.(next);
    if (next) {
      setQuery("");
      setFocusZone("main");
      const idx = Math.max(0, items.findIndex((i) => i.id === value));
      setActiveIndex(idx);
      const initialItem = items[idx];
      setHoveredKey(initialItem?.subOptions?.length ? initialItem.id : null);
    } else {
      setHoveredKey(null);
      setFocusZone("main");
    }
  }
  useEffect(() => {
    if (!isOpen) return;
    if (rootEl.current && typeof window !== "undefined") {
      const triggerRect = rootEl.current.getBoundingClientRect();
      if (side === "bottom" && triggerRect.bottom + 320 > window.innerHeight && triggerRect.top > 320) {
        setEffectiveSide("top");
      } else if (side === "top" && triggerRect.top < 320 && window.innerHeight - triggerRect.bottom > 320) {
        setEffectiveSide("bottom");
      } else {
        setEffectiveSide(side);
      }
    }
    if (panelEl.current && typeof window !== "undefined") {
      const rect = panelEl.current.getBoundingClientRect();
      setFlyoutSide(rect.right + 300 > window.innerWidth ? "start" : "end");
    }
    (searchable ? searchEl.current : panelEl.current)?.focus();
  }, [isOpen, searchable, side]);
  useEffect(() => {
    if (!isOpen || typeof window === "undefined") return;
    const onPointerDown = (event) => {
      const target = event.target;
      if (rootEl.current && target && rootEl.current.contains(target)) return;
      setOpenState(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
    };
  }, [isOpen]);
  function commitSelection(item, subOption) {
    if (item.disabled || subOption?.disabled) return;
    const nextSub = subOption?.id ?? (item.id === value ? subValue : item.subValue) ?? item.subOptions?.[0]?.id;
    onSelect?.(item.id, nextSub);
    setOpenState(false);
    triggerEl.current?.focus();
  }
  function handlePanelKeydown(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setOpenState(false);
      triggerEl.current?.focus();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      if (focusZone === "sub" && activeFlyoutEntry?.kind === "sub") {
        setActiveSubIndex((activeSubIndex + 1) % activeFlyoutEntry.subOptions.length);
      } else if (filtered.length > 0) {
        const nextIdx = (activeIndex + 1) % filtered.length;
        setActiveIndex(nextIdx);
        const entry = filtered[nextIdx];
        setHoveredKey(entry?.item.subOptions?.length ? entry.item.id : null);
      }
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (focusZone === "sub" && activeFlyoutEntry?.kind === "sub") {
        setActiveSubIndex(
          (activeSubIndex - 1 + activeFlyoutEntry.subOptions.length) % activeFlyoutEntry.subOptions.length
        );
      } else if (filtered.length > 0) {
        const nextIdx = (activeIndex - 1 + filtered.length) % filtered.length;
        setActiveIndex(nextIdx);
        const entry = filtered[nextIdx];
        setHoveredKey(entry?.item.subOptions?.length ? entry.item.id : null);
      }
    } else if (event.key === "ArrowRight") {
      const entry = filtered[activeIndex];
      if (entry?.item.subOptions?.length) {
        event.preventDefault();
        setHoveredKey(entry.item.id);
        setFocusZone("sub");
        const subs = entry.matchedSubOptions ?? entry.item.subOptions;
        const currentSubId = entry.item.id === value ? subValue ?? entry.item.subValue : entry.item.subValue;
        setActiveSubIndex(Math.max(0, subs.findIndex((s) => s.id === currentSubId)));
      }
    } else if (event.key === "ArrowLeft" && focusZone === "sub") {
      event.preventDefault();
      setFocusZone("main");
    } else if (event.key === "Enter") {
      if (focusZone === "sub" && activeFlyoutEntry?.kind === "sub") {
        const sub = activeFlyoutEntry.subOptions[activeSubIndex];
        if (sub) {
          event.preventDefault();
          commitSelection(activeFlyoutEntry.item, sub);
        }
      } else {
        const entry = filtered[activeIndex];
        if (entry) {
          event.preventDefault();
          commitSelection(entry.item, entry.matchedSubOptions?.[0]);
        }
      }
    }
  }
  return /* @__PURE__ */ jsxs(
    "div",
    {
      ref: rootEl,
      "data-config-picker": "",
      "data-open": isOpen ? "true" : "false",
      className: styles.root({ class: className }),
      children: [
        /* @__PURE__ */ jsxs(
          "button",
          {
            type: "button",
            ref: triggerEl,
            "data-config-picker-trigger": "",
            "aria-label": [label, selectedItem?.iconText, selectedItem?.label ?? placeholder, triggerDetail].filter(Boolean).join(" "),
            "aria-haspopup": "dialog",
            "aria-expanded": isOpen,
            disabled,
            onClick: () => setOpenState(!isOpen),
            className: quietControl({
              ink: "foreground",
              selected: isOpen,
              class: styles.trigger()
            }),
            children: [
              selectedItem?.iconText ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: accentClass(selectedItem.accent), children: selectedItem.iconText }) : null,
              /* @__PURE__ */ jsx("span", { className: styles.triggerLabel(), children: selectedItem ? selectedItem.label : placeholder }),
              triggerDetail ? /* @__PURE__ */ jsx("span", { className: styles.triggerDetail(), children: triggerDetail }) : null,
              /* @__PURE__ */ jsx(
                "svg",
                {
                  "aria-hidden": "true",
                  viewBox: "0 0 12 12",
                  fill: "none",
                  stroke: "currentColor",
                  strokeWidth: 1.6,
                  strokeLinecap: "round",
                  strokeLinejoin: "round",
                  className: `${styles.triggerChevron()} ${isOpen ? "rotate-180" : ""}`,
                  children: /* @__PURE__ */ jsx("path", { d: "M3 4.5L6 7.5L9 4.5" })
                }
              )
            ]
          }
        ),
        isOpen ? /* @__PURE__ */ jsxs(
          "div",
          {
            ref: panelEl,
            role: "dialog",
            tabIndex: -1,
            "aria-label": label,
            "data-config-picker-popover": "",
            onKeyDown: handlePanelKeydown,
            className: styles.panel(),
            children: [
              heading ? /* @__PURE__ */ jsx("div", { className: styles.headingRow(), children: /* @__PURE__ */ jsx("span", { className: styles.heading(), children: heading }) }) : null,
              searchable ? /* @__PURE__ */ jsx("div", { className: styles.searchWrap(), children: /* @__PURE__ */ jsx(
                Input,
                {
                  ref: searchEl,
                  type: "search",
                  size: "sm",
                  "data-config-picker-search": "",
                  "aria-label": `Search ${label}`,
                  placeholder: searchPlaceholder,
                  value: query,
                  onValueChange: (next) => {
                    const val = String(next ?? "");
                    setQuery(val);
                    setActiveIndex(0);
                    setFocusZone("main");
                    const first = filterConfigPickerItems(items, val)[0];
                    setHoveredKey(
                      first?.matchedSubOptions?.length || first?.item.subOptions?.length ? first.item.id : null
                    );
                  }
                }
              ) }) : null,
              /* @__PURE__ */ jsx("div", { role: "menu", "aria-label": label, className: styles.list(), children: filtered.length > 0 ? filtered.map((entry, idx) => {
                const { item } = entry;
                const prevGroup = idx > 0 ? filtered[idx - 1]?.item.group : void 0;
                const selected = item.id === value;
                const highlighted = idx === activeIndex && focusZone === "main";
                const detail = resolveConfigPickerDetail(item, value, subValue);
                const hasSub = Boolean((entry.matchedSubOptions ?? item.subOptions)?.length);
                return /* @__PURE__ */ jsxs(Fragment, { children: [
                  item.group && item.group !== prevGroup ? /* @__PURE__ */ jsx("div", { className: styles.groupHeading(), children: item.group }) : null,
                  /* @__PURE__ */ jsxs(
                    "button",
                    {
                      type: "button",
                      role: "menuitem",
                      "data-config-picker-item": item.id,
                      "aria-current": selected ? "true" : void 0,
                      disabled: item.disabled,
                      onMouseEnter: () => {
                        setActiveIndex(idx);
                        setFocusZone("main");
                        setHoveredKey(hasSub ? item.id : null);
                      },
                      onFocus: () => {
                        setActiveIndex(idx);
                        setHoveredKey(hasSub ? item.id : null);
                      },
                      onClick: () => commitSelection(item, entry.matchedSubOptions?.[0]),
                      className: quietControl({
                        ink: "foreground",
                        selected: highlighted || hoveredKey === item.id,
                        class: styles.itemRow()
                      }),
                      children: [
                        /* @__PURE__ */ jsxs("span", { className: styles.itemLeading(), children: [
                          item.iconText ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: accentClass(item.accent), children: item.iconText }) : null,
                          /* @__PURE__ */ jsx("span", { className: `${styles.itemLabel()} ${selected ? "font-medium" : "font-normal"}`, children: item.label }),
                          detail ? /* @__PURE__ */ jsx("span", { className: styles.itemDetail(), children: detail }) : null,
                          item.badge ? /* @__PURE__ */ jsx(Badge, { variant: "tinted", tone: "neutral", children: item.badge }) : null,
                          item.info ? /* @__PURE__ */ jsx("span", { title: item.info, "aria-label": item.info, className: styles.itemInfo(), children: "i" }) : null
                        ] }),
                        /* @__PURE__ */ jsx("span", { className: styles.itemTrailing(), children: selected ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: "text-foreground", children: "\u2713" }) : hasSub ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", children: "\u203A" }) : null })
                      ]
                    }
                  )
                ] }, item.id);
              }) : /* @__PURE__ */ jsx("div", { "data-config-picker-empty": "", className: styles.empty(), children: emptyMessage }) }),
              footerPanel ? /* @__PURE__ */ jsx("div", { className: styles.footer(), children: /* @__PURE__ */ jsxs(
                "button",
                {
                  type: "button",
                  role: "menuitem",
                  "data-config-picker-footer": footerPanel.id,
                  onMouseEnter: () => setHoveredKey(`__footer__:${footerPanel.id}`),
                  onFocus: () => setHoveredKey(`__footer__:${footerPanel.id}`),
                  onClick: () => setHoveredKey(
                    hoveredKey === `__footer__:${footerPanel.id}` ? null : `__footer__:${footerPanel.id}`
                  ),
                  className: quietControl({
                    ink: "foreground",
                    selected: hoveredKey === `__footer__:${footerPanel.id}`,
                    class: styles.itemRow()
                  }),
                  children: [
                    /* @__PURE__ */ jsxs("span", { className: styles.itemLeading(), children: [
                      /* @__PURE__ */ jsxs(
                        "svg",
                        {
                          "aria-hidden": "true",
                          viewBox: "0 0 16 16",
                          fill: "none",
                          stroke: "currentColor",
                          strokeWidth: 1.5,
                          strokeLinecap: "round",
                          strokeLinejoin: "round",
                          className: "size-4 shrink-0 text-ink-muted",
                          children: [
                            /* @__PURE__ */ jsx("path", { d: "M2.5 11.5a6.5 6.5 0 1 1 11 0" }),
                            /* @__PURE__ */ jsx("path", { d: "M8 9l2.5-3" })
                          ]
                        }
                      ),
                      /* @__PURE__ */ jsx("span", { className: styles.itemLabel(), children: footerPanel.label })
                    ] }),
                    /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.itemTrailing(), children: "\u203A" })
                  ]
                }
              ) }) : null,
              activeFlyoutEntry?.kind === "sub" ? /* @__PURE__ */ jsxs(
                "div",
                {
                  role: "menu",
                  "aria-label": activeFlyoutEntry.item.subHeading ?? `${activeFlyoutEntry.item.label} options`,
                  "data-config-picker-flyout": activeFlyoutEntry.item.id,
                  className: styles.flyout(),
                  children: [
                    activeFlyoutEntry.item.subHeading ? /* @__PURE__ */ jsxs("div", { className: styles.headingRow(), children: [
                      /* @__PURE__ */ jsx("span", { className: styles.heading(), children: activeFlyoutEntry.item.subHeading }),
                      activeFlyoutEntry.item.subInfo ? /* @__PURE__ */ jsx(
                        "span",
                        {
                          title: activeFlyoutEntry.item.subInfo,
                          "aria-label": activeFlyoutEntry.item.subInfo,
                          className: styles.itemInfo(),
                          children: "i"
                        }
                      ) : null
                    ] }) : null,
                    activeFlyoutEntry.subOptions.map((sub, sIdx) => {
                      const parentItem = activeFlyoutEntry.item;
                      const activeSubId = parentItem.id === value ? subValue ?? parentItem.subValue : parentItem.subValue;
                      const subSelected = parentItem.id === value && activeSubId === sub.id;
                      const subHighlighted = focusZone === "sub" && sIdx === activeSubIndex;
                      return /* @__PURE__ */ jsxs(
                        "button",
                        {
                          type: "button",
                          role: "menuitem",
                          "data-config-picker-suboption": `${parentItem.id}:${sub.id}`,
                          "aria-current": subSelected ? "true" : void 0,
                          disabled: sub.disabled,
                          onMouseEnter: () => {
                            setFocusZone("sub");
                            setActiveSubIndex(sIdx);
                          },
                          onClick: () => commitSelection(parentItem, sub),
                          className: quietControl({
                            ink: "foreground",
                            selected: subSelected || subHighlighted,
                            class: styles.subItemRow()
                          }),
                          children: [
                            /* @__PURE__ */ jsxs("span", { className: styles.subItemMeta(), children: [
                              /* @__PURE__ */ jsxs("span", { className: "flex items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
                                /* @__PURE__ */ jsx("span", { className: subSelected ? "font-medium text-foreground" : "text-foreground", children: sub.label }),
                                sub.badge ? /* @__PURE__ */ jsx(Badge, { variant: "tinted", tone: "neutral", children: sub.badge }) : null
                              ] }),
                              sub.description ? /* @__PURE__ */ jsx("span", { className: styles.subItemDesc(), children: sub.description }) : null
                            ] }),
                            subSelected ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: "shrink-0 text-foreground", children: "\u2713" }) : null
                          ]
                        },
                        sub.id
                      );
                    })
                  ]
                }
              ) : activeFlyoutEntry?.kind === "footer" ? /* @__PURE__ */ jsxs(
                "div",
                {
                  role: "region",
                  "aria-label": activeFlyoutEntry.panel.heading ?? activeFlyoutEntry.panel.label,
                  "data-config-picker-metrics": activeFlyoutEntry.panel.id,
                  className: styles.metricsFlyout(),
                  children: [
                    activeFlyoutEntry.panel.heading ? /* @__PURE__ */ jsx("span", { className: styles.heading(), children: activeFlyoutEntry.panel.heading }) : null,
                    activeFlyoutEntry.panel.groups.map((group) => /* @__PURE__ */ jsxs("div", { className: styles.metricGroup(), children: [
                      /* @__PURE__ */ jsx("span", { className: styles.metricGroupTitle(), children: group.heading }),
                      group.metrics.map((metric) => /* @__PURE__ */ jsxs("div", { className: styles.metricRow(), children: [
                        /* @__PURE__ */ jsxs("div", { className: styles.metricMeta(), children: [
                          /* @__PURE__ */ jsx("span", { className: styles.metricLabel(), children: metric.label }),
                          metric.subtitle ? /* @__PURE__ */ jsx("span", { className: styles.metricSub(), children: metric.subtitle }) : null
                        ] }),
                        /* @__PURE__ */ jsxs("div", { className: styles.metricValueWrap(), children: [
                          /* @__PURE__ */ jsx("span", { className: styles.metricValue(), children: metric.valueText }),
                          /* @__PURE__ */ jsx(
                            RadialProgress,
                            {
                              value: metric.percent,
                              label: `${metric.label}: ${metric.valueText}`,
                              tone: metric.tone ?? "success",
                              diameter: 18,
                              center: () => /* @__PURE__ */ jsx("span", {})
                            }
                          )
                        ] })
                      ] }, metric.id))
                    ] }, group.heading))
                  ]
                }
              ) : null
            ]
          }
        ) : null
      ]
    }
  );
}
export {
  ConfigPicker
};
