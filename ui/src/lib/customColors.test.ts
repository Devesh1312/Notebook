import { describe, expect, it } from "vitest";
import { loadCustomColors, MAX_CUSTOM_COLORS, normaliseHex, rememberCustomColor } from "./customColors";

function mem(init?: string) {
  const m = new Map<string, string>(init === undefined ? [] : [["notebook.customColors", init]]);
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
}

describe("custom colours", () => {
  it("normaliseHex accepts only #rrggbb (SEC: nothing else reaches a style)", () => {
    expect(normaliseHex(" #ABCdef ")).toBe("#abcdef");
    for (const bad of ["red", "#abc", "#abcdeg", "#abcdef0", "url(x)", "#abcdef;color:red", ""]) expect(normaliseHex(bad)).toBeNull();
  });

  it("remembers most-recent first, de-duplicated, capped", () => {
    const s = mem();
    for (let i = 0; i < MAX_CUSTOM_COLORS + 3; i++) rememberCustomColor(`#0000${i.toString(16).padStart(2, "0")}`, s);
    rememberCustomColor("#000005", s);
    const list = loadCustomColors(s);
    expect(list).toHaveLength(MAX_CUSTOM_COLORS);
    expect(list[0]).toBe("#000005");
    expect(new Set(list).size).toBe(list.length);
  });

  it("ignores invalid input and tolerates corrupt or tampered storage", () => {
    expect(rememberCustomColor("javascript:alert(1)", mem())).toEqual([]);
    expect(loadCustomColors(mem("not json"))).toEqual([]);
    expect(loadCustomColors(mem('{"a":1}'))).toEqual([]);
    expect(loadCustomColors(mem('["#AAAAAA", 5, "expression(x)", "#aaaaaa", "#bbbbbb"]'))).toEqual(["#aaaaaa", "#bbbbbb"]);
  });
});
