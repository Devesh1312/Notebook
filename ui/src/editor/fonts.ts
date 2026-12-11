// Font lists offered by the ribbon / mini toolbar, and the app-wide "typing font"
// (the last family/size picked), shared by every open editor.

import { loadTypingFont, saveTypingFont, type TypingFont } from "../lib/typingFont";

export const FONT_FAMILIES = ["Calibri", "Segoe UI", "Arial", "Georgia", "Times New Roman", "Verdana", "Consolas", "Courier New", "Cambria", "Comic Sans MS"];
export const FONT_SIZES = ["8", "9", "10", "11", "12", "14", "16", "18", "20", "24", "28", "36", "48", "72"];

const LISTS = { families: FONT_FAMILIES, sizes: FONT_SIZES };
let current: TypingFont | null = null;

export function getTypingFont(): TypingFont {
  current ??= loadTypingFont(LISTS);
  return current;
}

/** Remembers a family and/or size the user picked ("" = back to the default). */
export function chooseTypingFont(change: Partial<TypingFont>): void {
  current = saveTypingFont(change, LISTS);
}
