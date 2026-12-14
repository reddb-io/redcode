function computeTooltipPlacement(x, y, containerWidth, containerHeight, offset = 12) {
  const safeW = Math.max(1, containerWidth);
  const safeH = Math.max(1, containerHeight);
  const clampedX = Math.max(4, Math.min(safeW - 4, x));
  const clampedY = Math.max(4, Math.min(safeH - 4, y));
  const flipX = clampedX > safeW * 0.52 && clampedX >= 140;
  const flipY = clampedY > safeH * 0.55;
  const left = flipX ? Math.max(clampedX - offset, Math.min(safeW - 4, 240)) : safeW < 200 ? Math.max(4, Math.min(clampedX + offset, Math.max(4, safeW - 96))) : clampedX + offset;
  return {
    left,
    top: flipY ? clampedY - offset : clampedY + offset,
    flipX,
    flipY
  };
}
function parseMarkTooltip(label, titleFallback, color) {
  const trimmed = label.trim();
  if (!trimmed) return { title: titleFallback, items: [] };
  const segments = trimmed.split(/\s*·\s*/).filter(Boolean);
  if (segments.length > 1) {
    const items = segments.map((seg, i) => {
      const idx = seg.indexOf(":");
      if (idx > 0) {
        return {
          id: String(i),
          label: seg.slice(0, idx).trim(),
          value: seg.slice(idx + 1).trim(),
          color: i === 0 ? color : void 0
        };
      }
      return { id: String(i), label: seg, value: "", color: i === 0 ? color : void 0 };
    });
    return { title: titleFallback, items };
  }
  const colonIdx = trimmed.indexOf(":");
  if (colonIdx > 0) {
    const head = trimmed.slice(0, colonIdx).trim();
    const rest = trimmed.slice(colonIdx + 1).trim();
    const parenMatch = /^(.*?)\s*\(([^)]+)\)$/.exec(rest);
    if (parenMatch) {
      return {
        title: titleFallback && titleFallback !== head ? titleFallback : head,
        items: [
          {
            id: "0",
            label: titleFallback && titleFallback !== head ? head : "Value",
            value: parenMatch[1].trim(),
            detail: parenMatch[2].trim(),
            color
          }
        ]
      };
    }
    return {
      title: titleFallback && titleFallback !== head ? titleFallback : head,
      items: [
        {
          id: "0",
          label: titleFallback && titleFallback !== head ? head : "Value",
          value: rest,
          color
        }
      ]
    };
  }
  return {
    title: titleFallback,
    items: [{ id: "0", label: trimmed, value: "", color }]
  };
}
export {
  computeTooltipPlacement,
  parseMarkTooltip
};
