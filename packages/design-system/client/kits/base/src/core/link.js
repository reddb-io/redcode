function safeRel(target, rel) {
  const existing = (rel ?? "").trim().split(/\s+/).filter(Boolean);
  if (target !== "_blank") return existing.length > 0 ? existing.join(" ") : void 0;
  const seen = new Set(existing.map((token) => token.toLowerCase()));
  const next = [...existing];
  for (const required of ["noopener", "noreferrer"]) {
    if (!seen.has(required)) {
      seen.add(required);
      next.push(required);
    }
  }
  return next.join(" ");
}
export {
  safeRel
};
