// Recently used custom colours (from the colour picker / eyedropper), shown in the
// "Custom" row of the ribbon's colour dropdowns. Stored in localStorage; only
// `#rrggbb` values are ever kept (anything else read back is dropped).

const KEY = "notebook.customColors";
export const MAX_CUSTOM_COLORS = 10;
const HEX = /^#[0-9a-f]{6}$/;

/** Normalises to lowercase `#rrggbb`, or null if `c` is not a 6-digit hex colour. */
export function normaliseHex(c: string): string | null {
  const v = c.trim().toLowerCase();
  return HEX.test(v) ? v : null;
}

export function loadCustomColors(storage: Pick<Storage, "getItem"> = localStorage): string[] {
  try {
    const raw: unknown = JSON.parse(storage.getItem(KEY) ?? "[]");
    if (!Array.isArray(raw)) return [];
    const out: string[] = [];
    for (const c of raw) {
      const n = typeof c === "string" ? normaliseHex(c) : null;
      if (n && !out.includes(n)) out.push(n);
    }
    return out.slice(0, MAX_CUSTOM_COLORS);
  } catch {
    return [];
  }
}

/** Puts `c` first (most recent), de-duplicated and capped; returns the new list. */
export function rememberCustomColor(c: string, storage: Pick<Storage, "getItem" | "setItem"> = localStorage): string[] {
  const n = normaliseHex(c);
  const prev = loadCustomColors(storage);
  if (!n) return prev;
  const next = [n, ...prev.filter((x) => x !== n)].slice(0, MAX_CUSTOM_COLORS);
  try {
    storage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* storage full/unavailable: the colour is still applied, just not remembered */
  }
  return next;
}
