import { describe, expect, it } from "vitest";
import { MAX_TABLE_COLS, MAX_TABLE_ROWS, parseTableSize, tableSizeError, tableSizeLabel } from "./tableSize";

describe("table size", () => {
  it("parses columns × rows in the usual spellings", () => {
    for (const s of ["4x6", "4 x 6", "4 × 6", "4X6", " 4 , 6 ", "4 6", "4*6"]) expect(parseTableSize(s)).toEqual({ cols: 4, rows: 6 });
  });

  it("accepts the limits and rejects anything outside them", () => {
    expect(parseTableSize(`${MAX_TABLE_COLS} x ${MAX_TABLE_ROWS}`)).toEqual({ cols: MAX_TABLE_COLS, rows: MAX_TABLE_ROWS });
    expect(parseTableSize("1 x 1")).toEqual({ cols: 1, rows: 1 });
    for (const bad of ["0 x 3", "3 x 0", `${MAX_TABLE_COLS + 1} x 2`, `2 x ${MAX_TABLE_ROWS + 1}`, "3", "a x b", "3 x 3 x 3", "-1 x 2", "2.5 x 3", ""])
      expect(parseTableSize(bad)).toBeNull();
  });

  it("validation message only for bad input; label is columns × rows", () => {
    expect(tableSizeError("3 x 3")).toBeNull();
    expect(tableSizeError("lots")).toMatch(/columns × rows/);
    expect(tableSizeLabel({ rows: 6, cols: 4 })).toBe("4 × 6 Table");
  });
});
