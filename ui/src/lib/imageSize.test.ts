import { describe, expect, it } from "vitest";
import { blockWidthFor, clampImageWidth, MAX_BLOCK_WIDTH, MAX_IMAGE_WIDTH, MIN_IMAGE_WIDTH, parseImageWidth, stepImageWidth } from "./imageSize";

describe("image size", () => {
  it("clamps to the limits (inside the sanitiser's 16–20000)", () => {
    expect(clampImageWidth(5)).toBe(MIN_IMAGE_WIDTH);
    expect(clampImageWidth(99999)).toBe(MAX_IMAGE_WIDTH);
    expect(clampImageWidth(250.6)).toBe(251);
    expect(clampImageWidth(Number.NaN)).toBe(MIN_IMAGE_WIDTH);
    expect(MIN_IMAGE_WIDTH).toBeGreaterThanOrEqual(16);
  });

  it("Smaller/Larger step by 10%, at least 10px, within limits", () => {
    expect(stepImageWidth(400, 1)).toBe(440);
    expect(stepImageWidth(400, -1)).toBe(360);
    expect(stepImageWidth(50, 1)).toBe(60);
    expect(stepImageWidth(MIN_IMAGE_WIDTH, -1)).toBe(MIN_IMAGE_WIDTH);
    expect(stepImageWidth(MAX_IMAGE_WIDTH, 1)).toBe(MAX_IMAGE_WIDTH);
  });

  it("parses the width box", () => {
    expect(parseImageWidth(" 320 ")).toBe(320);
    expect(parseImageWidth("12")).toBe(MIN_IMAGE_WIDTH);
    for (const bad of ["", "abc", "-5", "0"]) expect(parseImageWidth(bad)).toBeNull();
  });

  it("a block only grows to fit a wider image (keeping its padding), up to the block limit", () => {
    expect(blockWidthFor(500, 600, 584)).toBeNull(); // fits
    expect(blockWidthFor(800, 600, 584)).toBe(816);
    expect(blockWidthFor(9000, 600, 584)).toBe(MAX_BLOCK_WIDTH);
  });
});
