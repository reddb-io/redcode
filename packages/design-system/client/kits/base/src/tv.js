import { tv as baseTv } from "tailwind-variants";
const MAX_RECIPE_ENTRIES = 256;
const MAX_SLOT_ENTRIES = 64;
const UNCACHEABLE = "\0";
function propsKey(props) {
  if (props === void 0) return "";
  let key = "";
  for (const k in props) {
    const v = props[k];
    if (v === void 0) continue;
    const t = typeof v;
    if (t === "string" || t === "number" || t === "boolean") {
      key += `${k}=${v}`;
    } else if (v === null) {
      key += `${k}=null`;
    } else {
      return UNCACHEABLE;
    }
  }
  return key;
}
function wrapSlotFn(slotFn) {
  let noArg;
  let argCache;
  return (slotProps) => {
    if (slotProps === void 0) {
      if (noArg === void 0) noArg = slotFn();
      return noArg;
    }
    const key = propsKey(slotProps);
    if (key === UNCACHEABLE) return slotFn(slotProps);
    if (key === "") {
      if (noArg === void 0) noArg = slotFn(slotProps);
      return noArg;
    }
    if (argCache === void 0) argCache = /* @__PURE__ */ new Map();
    let hit = argCache.get(key);
    if (hit === void 0) {
      hit = slotFn(slotProps);
      if (argCache.size >= MAX_SLOT_ENTRIES) {
        const oldest = argCache.keys().next().value;
        if (oldest !== void 0) argCache.delete(oldest);
      }
      argCache.set(key, hit);
    }
    return hit;
  };
}
function wrapSlots(rawSlots) {
  const wrapped = {};
  for (const name in rawSlots) {
    const fn = rawSlots[name];
    if (typeof fn === "function") wrapped[name] = wrapSlotFn(fn);
  }
  return wrapped;
}
const tv = ((options, config) => {
  const raw = baseTv(
    options,
    config
  );
  const isSlotted = Boolean(raw.slots);
  let noArgHit;
  let hasNoArg = false;
  const cache = /* @__PURE__ */ new Map();
  const resolve = (props) => {
    const value = raw(props);
    return isSlotted && typeof value === "object" && value !== null ? wrapSlots(value) : value;
  };
  const cached = (props) => {
    if (props === void 0) {
      if (!hasNoArg) {
        noArgHit = resolve(void 0);
        hasNoArg = true;
      }
      return noArgHit;
    }
    const key = propsKey(props);
    if (key === UNCACHEABLE) return resolve(props);
    if (key === "") {
      if (!hasNoArg) {
        noArgHit = resolve(props);
        hasNoArg = true;
      }
      return noArgHit;
    }
    let hit = cache.get(key);
    if (hit === void 0) {
      hit = resolve(props);
      if (cache.size >= MAX_RECIPE_ENTRIES) {
        const oldest = cache.keys().next().value;
        if (oldest !== void 0) cache.delete(oldest);
      }
      cache.set(key, hit);
    }
    return hit;
  };
  return Object.assign(cached, raw);
});
export {
  tv
};
