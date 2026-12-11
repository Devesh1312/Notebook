// The "typing font": the font family and size last picked in the ribbon or mini
// toolbar. New text typed on an empty line (a new container, a new page, a new
// paragraph) uses it, so a chosen font does not revert to the default. Stored in
// localStorage; only values from the font/size lists are ever kept ("" = default).

const KEY = "notebook.typingFont";

/** Default body text size in points; must match `.note-text { font-size }` in styles.css. */
export const DEFAULT_FONT_SIZE_PT = 16;

export interface TypingFont {
  /** Font family from the font list, or "" for the default font. */
  family: string;
  /** Size in points from the size list (e.g. "20"), or "" for the default size. */
  size: string;
}

export const NO_TYPING_FONT: TypingFont = { family: "", size: "" };

type Lists = { families: readonly string[]; sizes: readonly string[] };

function clean(v: unknown, allowed: readonly string[]): string {
  return typeof v === "string" && allowed.includes(v) ? v : "";
}

export function loadTypingFont(lists: Lists, storage: Pick<Storage, "getItem"> = localStorage): TypingFont {
  try {
    const raw: unknown = JSON.parse(storage.getItem(KEY) ?? "{}");
    if (typeof raw !== "object" || raw === null) return NO_TYPING_FONT;
    const r = raw as Record<string, unknown>;
    return { family: clean(r["family"], lists.families), size: clean(r["size"], lists.sizes) };
  } catch {
    return NO_TYPING_FONT;
  }
}

/** Merges `change` into the stored typing font (unknown values become ""); returns the new value. */
export function saveTypingFont(
  change: Partial<TypingFont>,
  lists: Lists,
  storage: Pick<Storage, "getItem" | "setItem"> = localStorage,
): TypingFont {
  const prev = loadTypingFont(lists, storage);
  const next: TypingFont = {
    family: change.family === undefined ? prev.family : clean(change.family, lists.families),
    size: change.size === undefined ? prev.size : clean(change.size, lists.sizes),
  };
  try {
    storage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* storage full/unavailable: remembered for this session only (the caller keeps `next`) */
  }
  return next;
}

/** textStyle attributes as the editor stores them (`fontSize` carries the unit, e.g. "16pt"). */
export interface FontAttrs {
  fontFamily?: string | null;
  fontSize?: string | null;
}

/**
 * The textStyle attributes new text should get: `existing` (the marks already at the
 * cursor) with any missing family/size filled in from `pref`. Returns null when
 * nothing would change, so the caller leaves the editor alone.
 */
export function typingAttrs(existing: FontAttrs | null, pref: TypingFont): { fontFamily: string | null; fontSize: string | null } | null {
  const family = existing?.fontFamily || (pref.family || null);
  const size = existing?.fontSize || (pref.size ? `${pref.size}pt` : null);
  if (family === (existing?.fontFamily || null) && size === (existing?.fontSize || null)) return null;
  return { fontFamily: family, fontSize: size };
}
