// Word boundaries for double-click selection.
//
// Windows' native double-click selects the word *plus the following space*, so
// formatting a double-clicked word (e.g. highlight) also covered the space after
// it. Word/OneNote select just the word; this computes that range.

const segmenter = typeof Intl !== "undefined" && "Segmenter" in Intl ? new Intl.Segmenter(undefined, { granularity: "word" }) : null;

/** Fallback word characters (letters, marks, digits, connector punctuation, apostrophes). */
const WORD_CHAR = /[\p{L}\p{M}\p{N}\p{Pc}'’]/u;

/**
 * The word in `text` at character `offset` (a caret position between characters),
 * as a half-open [from, to) range, or null when the offset is not on or next to a
 * word (whitespace / punctuation: leave the browser's default behaviour).
 * A word directly after the caret wins over one directly before it.
 */
export function wordRangeAt(text: string, offset: number): { from: number; to: number } | null {
  if (offset < 0 || offset > text.length) return null;
  if (segmenter) {
    let before: { from: number; to: number } | null = null;
    for (const s of segmenter.segment(text)) {
      const from = s.index;
      const to = from + s.segment.length;
      if (!s.isWordLike) continue;
      if (from <= offset && offset < to) return { from, to };
      if (to === offset) before = { from, to };
      if (from > offset) break;
    }
    return before;
  }
  const isWord = (i: number) => i >= 0 && i < text.length && WORD_CHAR.test(text.charAt(i));
  const at = isWord(offset) ? offset : isWord(offset - 1) ? offset - 1 : -1;
  if (at < 0) return null;
  let from = at;
  let to = at + 1;
  while (isWord(from - 1)) from--;
  while (isWord(to)) to++;
  return { from, to };
}
