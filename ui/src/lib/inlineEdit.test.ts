import { describe, expect, it } from "vitest";
import { editReducer, validateName, type EditEvent, type EditState } from "./inlineEdit";

const run = (events: EditEvent[], s: EditState = { kind: "viewing" }) => events.reduce((acc, e) => editReducer(acc, e), s);

describe("SM-RENAME (machine #11)", () => {
  it("happy path: start → change → commit → done", () => {
    let s = run([{ type: "start", value: "Old" }, { type: "change", draft: "  New " }, { type: "commit" }]);
    expect(s).toEqual({ kind: "committing", original: "Old", value: "New" });
    s = editReducer(s, { type: "done" });
    expect(s).toEqual({ kind: "viewing" });
  });

  it("Esc discards the draft", () => {
    expect(run([{ type: "start", value: "A" }, { type: "change", draft: "B" }, { type: "cancel" }])).toEqual({
      kind: "viewing",
    });
  });

  it("unchanged commit does not hit the backend", () => {
    expect(run([{ type: "start", value: "A" }, { type: "commit" }])).toEqual({ kind: "viewing" });
  });

  it("invalid names are rejected and editing can continue", () => {
    const s = run([{ type: "start", value: "A" }, { type: "change", draft: "   " }, { type: "commit" }]);
    expect(s.kind).toBe("invalid");
    expect(editReducer(s, { type: "change", draft: "ok" }).kind).toBe("editing");
  });

  it("backend failure returns to editing with the draft kept", () => {
    const s = run([
      { type: "start", value: "A" },
      { type: "change", draft: "B" },
      { type: "commit" },
      { type: "failed", error: "conflict" },
    ]);
    expect(s).toEqual({ kind: "editing", original: "A", draft: "B", error: "conflict" });
  });

  it("every (state × event) pair is handled without throwing", () => {
    const states: EditState[] = [
      { kind: "viewing" },
      { kind: "editing", original: "a", draft: "b" },
      { kind: "invalid", original: "a", draft: "", error: "x" },
      { kind: "committing", original: "a", value: "b" },
    ];
    const events: EditEvent[] = [
      { type: "start", value: "v" },
      { type: "change", draft: "d" },
      { type: "commit" },
      { type: "cancel" },
      { type: "done" },
      { type: "failed", error: "e" },
    ];
    for (const s of states) for (const e of events) expect(() => editReducer(s, e)).not.toThrow();
    // Events that don't apply leave the state unchanged.
    expect(editReducer(states[3]!, { type: "change", draft: "z" })).toBe(states[3]);
    expect(editReducer(states[0]!, { type: "commit" })).toBe(states[0]);
  });
});

describe("validateName (mirrors domain Name rules)", () => {
  it("rejects empty, too long, control and bidi characters", () => {
    expect(validateName("")).not.toBeNull();
    expect(validateName("a".repeat(256))).not.toBeNull();
    expect(validateName("a\u0000b")).not.toBeNull();
    expect(validateName("evil‮txt")).not.toBeNull();
    expect(validateName("é".repeat(255))).toBeNull();
    expect(validateName("Work")).toBeNull();
  });
});
