import { describe, expect, it } from "vitest";
import { wordRangeAt } from "./wordAt";

const word = (text: string, offset: number) => {
  const r = wordRangeAt(text, offset);
  return r && text.slice(r.from, r.to);
};

describe("wordRangeAt (double-click word, no trailing space)", () => {
  const t = "Oh well you know.";
  it("selects the word without the following space", () => {
    expect(word(t, 4)).toBe("well");
    expect(word(t, 3)).toBe("well"); // caret at word start
    expect(word(t, 7)).toBe("well"); // caret at word end (click on right half of the last letter)
    expect(wordRangeAt(t, 5)).toEqual({ from: 3, to: 7 });
  });
  it("word after the caret wins at a boundary between two words", () => {
    expect(word("ab cd", 3)).toBe("cd");
  });
  it("returns null on whitespace / punctuation runs and out of range", () => {
    expect(wordRangeAt("a  ,  b", 3)).toBeNull();
    expect(wordRangeAt(t, -1)).toBeNull();
    expect(wordRangeAt(t, 99)).toBeNull();
  });
  it("keeps apostrophes, digits and non-Latin words whole", () => {
    expect(word("it's fine", 1)).toBe("it's");
    expect(word("v 2026 x", 3)).toBe("2026");
    expect(word("नमस्ते दुनिया", 2)).toBe("नमस्ते");
  });
  it("leaf placeholders (images, breaks) end a word", () => {
    expect(word("ab￼cd", 1)).toBe("ab");
  });
});
