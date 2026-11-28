import { describe, expect, it } from "vitest";
import { searchReducer, snippetRuns, type SearchState } from "./search";

type S = SearchState<string>;

describe("SM-SEARCH (machine #7)", () => {
  it("debounce → query → results", () => {
    let s: S = { kind: "idle" };
    s = searchReducer(s, { type: "input", query: " plan " });
    expect(s).toEqual({ kind: "debouncing", query: "plan", gen: 1 });
    s = searchReducer(s, { type: "due" });
    expect(s.kind).toBe("querying");
    s = searchReducer(s, { type: "results", gen: 1, items: ["a"] });
    expect(s).toEqual({ kind: "results", query: "plan", gen: 1, items: ["a"] });
  });

  it("a newer keystroke cancels the in-flight query (stale results ignored)", () => {
    let s: S = { kind: "querying", query: "pl", gen: 1 };
    s = searchReducer(s, { type: "input", query: "pla" });
    s = searchReducer(s, { type: "due" });
    const before = s;
    s = searchReducer(s, { type: "results", gen: 1, items: ["stale"] });
    expect(s).toBe(before);
    s = searchReducer(s, { type: "results", gen: 2, items: [] });
    expect(s.kind).toBe("empty");
  });

  it("errors and clearing", () => {
    const q: S = { kind: "querying", query: "x", gen: 3 };
    expect(searchReducer(q, { type: "failed", gen: 3, message: "boom" }).kind).toBe("error");
    expect(searchReducer(q, { type: "clear" })).toEqual({ kind: "idle" });
    expect(searchReducer(q, { type: "input", query: "   " })).toEqual({ kind: "idle" });
  });

  it("SEC: snippets become text runs, markup is never interpreted", () => {
    expect(snippetRuns("…the [plan] for <b>[Q4]</b>…")).toEqual([
      { text: "…the ", mark: false },
      { text: "plan", mark: true },
      { text: " for <b>", mark: false },
      { text: "Q4", mark: true },
      { text: "</b>…", mark: false },
    ]);
  });
});
