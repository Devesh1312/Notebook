// Pure helpers for the floating mini toolbar shown over a mouse text selection.

import { DEFAULT_FONT_SIZE_PT } from "./typingFont";

export interface Rect {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export const GAP = 8;
export const MARGIN = 8;

/**
 * Where to put a `w × h` toolbar for a selection spanning `sel` (viewport coords):
 * above the selection's first line, left-aligned with it; below the selection when
 * there is no room above; always kept inside the viewport.
 */
export function placeToolbar(sel: Rect, size: { w: number; h: number }, viewport: { w: number; h: number }): { top: number; left: number } {
  const above = sel.top - GAP - size.h;
  const top = above >= MARGIN ? above : Math.min(sel.bottom + GAP, viewport.h - size.h - MARGIN);
  const maxLeft = viewport.w - size.w - MARGIN;
  const left = Math.max(MARGIN, Math.min(sel.left, maxLeft));
  return { top: Math.max(MARGIN, top), left };
}

/**
 * Next font size up/down the ribbon's size list (Grow/Shrink Font). `current` is a
 * size in points as a string ("" = the default size). Returns null at either end.
 */
export function stepFontSize(sizes: readonly string[], current: string, dir: 1 | -1, fallback = DEFAULT_FONT_SIZE_PT): string | null {
  const cur = Number.parseFloat(current) || fallback;
  const nums = sizes.map(Number).filter((n) => Number.isFinite(n)).sort((a, b) => a - b);
  const next = dir > 0 ? nums.find((n) => n > cur) : [...nums].reverse().find((n) => n < cur);
  return next === undefined ? null : String(next);
}
