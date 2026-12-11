// Image width rules (CSS px; height follows the aspect ratio). The Rust sanitiser
// accepts 16–20000, so these limits are always stored as given.

export const MIN_IMAGE_WIDTH = 32;
export const MAX_IMAGE_WIDTH = 4000;
/** Widest a block may be (matches the block resize limit in ContainerEditor). */
export const MAX_BLOCK_WIDTH = 4000;
/** Smaller/Larger step: 10% of the current width, at least this many px. */
const MIN_STEP = 10;

/** Event an image dispatches (bubbling) when the user gives it a new width, so its block can grow to fit. */
export const IMAGE_WIDTH_EVENT = "note-image-width";

export function clampImageWidth(w: number): number {
  if (!Number.isFinite(w)) return MIN_IMAGE_WIDTH;
  return Math.max(MIN_IMAGE_WIDTH, Math.min(MAX_IMAGE_WIDTH, Math.round(w)));
}

/** Width after one Smaller (-1) / Larger (+1) step from `current`. */
export function stepImageWidth(current: number, dir: 1 | -1): number {
  const step = Math.max(MIN_STEP, Math.round(current * 0.1));
  return clampImageWidth(current + dir * step);
}

/** Parses the ribbon's width box; null if it is not a number (limits are applied by clamping). */
export function parseImageWidth(input: string): number | null {
  const v = Number.parseFloat(input.trim());
  return Number.isFinite(v) && v > 0 ? clampImageWidth(v) : null;
}

/**
 * The block width needed to show an image `imageWidth` wide, given the block's
 * current width and the width its text area actually has (the difference is
 * padding/border). Null when it already fits — blocks only grow, never shrink.
 */
export function blockWidthFor(imageWidth: number, blockWidth: number, textWidth: number): number | null {
  const needed = Math.min(MAX_BLOCK_WIDTH, Math.ceil(imageWidth + Math.max(0, blockWidth - textWidth)));
  return needed > blockWidth ? needed : null;
}
