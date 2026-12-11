// Table dimensions for "Insert table": the hover grid in the ribbon covers small
// tables; "Insert table…" takes any size within these limits as typed text.

export const MAX_TABLE_ROWS = 100;
export const MAX_TABLE_COLS = 20;

/** Hover grid shown under the ribbon's Table button. */
export const GRID_ROWS = 8;
export const GRID_COLS = 10;

export interface TableSize {
  rows: number;
  cols: number;
}

/**
 * Parses "columns × rows" as typed by the user: "4x6", "4 x 6", "4 × 6", "4,6",
 * "4 6" (columns first, like the grid's "4 × 6 Table" label). Returns null if it is
 * not two whole numbers within the limits.
 */
export function parseTableSize(input: string): TableSize | null {
  const m = /^\s*(\d{1,3})\s*(?:[x×*,]|\s)\s*(\d{1,3})\s*$/i.exec(input);
  if (!m) return null;
  const cols = Number(m[1]);
  const rows = Number(m[2]);
  if (cols < 1 || cols > MAX_TABLE_COLS || rows < 1 || rows > MAX_TABLE_ROWS) return null;
  return { rows, cols };
}

export function tableSizeError(input: string): string | null {
  return parseTableSize(input)
    ? null
    : `Type columns × rows, e.g. 4 x 6 (up to ${MAX_TABLE_COLS} columns and ${MAX_TABLE_ROWS} rows).`;
}

/** The grid's caption, e.g. "4 × 6 Table" (columns × rows, as in Word/OneNote). */
export function tableSizeLabel(s: TableSize): string {
  return `${s.cols} × ${s.rows} Table`;
}
