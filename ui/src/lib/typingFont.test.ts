import { describe, expect, it } from "vitest";
import { loadTypingFont, NO_TYPING_FONT, saveTypingFont, typingAttrs } from "./typingFont";

const lists = { families: ["Arial", "Georgia"], sizes: ["11", "16", "20"] };

function mem(init?: string) {
  const m = new Map<string, string>(init === undefined ? [] : [["notebook.typingFont", init]]);
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
}

describe("typing font storage", () => {
  it("defaults to the default font and size", () => {
    expect(loadTypingFont(lists, mem())).toEqual(NO_TYPING_FONT);
  });

  it("remembers family and size independently", () => {
    const s = mem();
    saveTypingFont({ size: "20" }, lists, s);
    saveTypingFont({ family: "Georgia" }, lists, s);
    expect(loadTypingFont(lists, s)).toEqual({ family: "Georgia", size: "20" });
    saveTypingFont({ size: "" }, lists, s);
    expect(loadTypingFont(lists, s)).toEqual({ family: "Georgia", size: "" });
  });

  it("keeps only values from the lists (SEC: nothing else reaches a style)", () => {
    const s = mem();
    expect(saveTypingFont({ family: "x;color:red", size: "9999" }, lists, s)).toEqual(NO_TYPING_FONT);
    expect(loadTypingFont(lists, mem('{"family":"url(x)","size":20}'))).toEqual(NO_TYPING_FONT);
    expect(loadTypingFont(lists, mem("not json"))).toEqual(NO_TYPING_FONT);
    expect(loadTypingFont(lists, mem("null"))).toEqual(NO_TYPING_FONT);
  });
});

describe("typingAttrs", () => {
  it("fills missing family/size from the typing font", () => {
    expect(typingAttrs(null, { family: "Arial", size: "20" })).toEqual({ fontFamily: "Arial", fontSize: "20pt" });
    expect(typingAttrs({ fontSize: "11pt" }, { family: "Arial", size: "20" })).toEqual({ fontFamily: "Arial", fontSize: "11pt" });
  });

  it("returns null when nothing would change", () => {
    expect(typingAttrs(null, NO_TYPING_FONT)).toBeNull();
    expect(typingAttrs({ fontFamily: "Georgia", fontSize: "11pt" }, { family: "Arial", size: "20" })).toBeNull();
  });
});
