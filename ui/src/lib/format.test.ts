import { describe, expect, it } from "vitest";
import { formatPageDate, pageIndent, safeColor } from "./format";

describe("format", () => {
  it("page indentation is clamped to 3 levels", () => {
    expect(pageIndent(0)).toBe(12);
    expect(pageIndent(2)).toBe(44);
    expect(pageIndent(99)).toBe(44);
    expect(pageIndent(-5)).toBe(12);
    expect(pageIndent(Number.NaN)).toBe(12);
  });

  it("SEC: only #RRGGBB colours reach styles", () => {
    expect(safeColor("#2E8B57")).toBe("#2E8B57");
    expect(safeColor("red;background:url(javascript:alert(1))")).toBe("#7B68EE");
    expect(safeColor("#12345")).toBe("#7B68EE");
  });

  it("formats date and time", () => {
    const { date, time } = formatPageDate(Date.UTC(2026, 10, 28, 12, 0), "en-US");
    expect(date).toMatch(/2026/);
    expect(time).toMatch(/\d/);
  });
});
