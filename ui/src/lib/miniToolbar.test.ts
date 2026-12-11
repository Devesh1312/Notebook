import { describe, expect, it } from "vitest";
import { GAP, MARGIN, placeToolbar, stepFontSize } from "./miniToolbar";

const vp = { w: 1000, h: 800 };
const size = { w: 300, h: 70 };

describe("placeToolbar", () => {
  it("sits above the selection, left-aligned with it", () => {
    expect(placeToolbar({ top: 300, bottom: 320, left: 200, right: 260 }, size, vp)).toEqual({ top: 300 - GAP - 70, left: 200 });
  });

  it("flips below when there is no room above", () => {
    expect(placeToolbar({ top: 40, bottom: 60, left: 200, right: 260 }, size, vp)).toEqual({ top: 60 + GAP, left: 200 });
  });

  it("stays inside the viewport horizontally", () => {
    expect(placeToolbar({ top: 300, bottom: 320, left: 950, right: 990 }, size, vp).left).toBe(1000 - 300 - MARGIN);
    expect(placeToolbar({ top: 300, bottom: 320, left: -20, right: 10 }, size, vp).left).toBe(MARGIN);
  });
});

describe("stepFontSize", () => {
  const sizes = ["8", "9", "10", "11", "12", "14", "16", "72"];
  it("steps through the list from the current size (default 16)", () => {
    expect(stepFontSize(sizes, "", 1)).toBe("72");
    expect(stepFontSize(sizes, "", -1)).toBe("14");
    expect(stepFontSize(sizes, "13", 1)).toBe("14");
    expect(stepFontSize(sizes, "13", -1)).toBe("12");
  });
  it("returns null at either end", () => {
    expect(stepFontSize(sizes, "72", 1)).toBeNull();
    expect(stepFontSize(sizes, "8", -1)).toBeNull();
  });
});
