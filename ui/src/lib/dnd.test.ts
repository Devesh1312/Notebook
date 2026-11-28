import { describe, expect, it } from "vitest";
import { dndReducer, isValidDrop, type DndEvent, type DndState, type DragItem, type DropTarget } from "./dnd";

const page = (id: string, level = 0, depth = 0, subtree: string[] = []): DragItem => ({ kind: "page", id, level, depth, subtree });
const onPage = (id: string, level: number, position: "before" | "after" | "child"): DropTarget => ({ kind: "page", id, level, position });

describe("SM-DND (machine #10)", () => {
  it("valid drop flows idle → dragging → over → dropping → idle", () => {
    let s: DndState = { kind: "idle" };
    s = dndReducer(s, { type: "start", item: page("a") });
    s = dndReducer(s, { type: "over", target: onPage("b", 0, "after") });
    expect(s).toMatchObject({ kind: "over", valid: true });
    s = dndReducer(s, { type: "drop" });
    expect(s.kind).toBe("dropping");
    expect(dndReducer(s, { type: "done" })).toEqual({ kind: "idle" });
  });

  it("invalid drop is refused and returns to idle; Esc cancels", () => {
    let s: DndState = dndReducer({ kind: "idle" }, { type: "start", item: page("a", 0, 0, ["a1"]) });
    s = dndReducer(s, { type: "over", target: onPage("a1", 1, "child") });
    expect(s).toMatchObject({ valid: false });
    expect(dndReducer(s, { type: "drop" })).toEqual({ kind: "idle" });
    expect(dndReducer(s, { type: "cancel" })).toEqual({ kind: "idle" });
  });

  it("page nesting limit is enforced", () => {
    expect(isValidDrop(page("x", 0, 0), onPage("p", 1, "child"))).toBe(true); // → level 2
    expect(isValidDrop(page("x", 0, 0), onPage("p", 2, "child"))).toBe(false); // → level 3
    expect(isValidDrop(page("x", 0, 1), onPage("p", 1, "child"))).toBe(false); // subtree → 3
    expect(isValidDrop(page("x", 0, 2), onPage("p", 0, "before"))).toBe(true);
  });

  it("groups cannot be dropped into themselves or their descendants", () => {
    const g: DragItem = { kind: "group", id: "g", ancestors: [] };
    expect(isValidDrop(g, { kind: "group", id: "g", ancestors: [], position: "inside" })).toBe(false);
    expect(isValidDrop(g, { kind: "group", id: "child", ancestors: ["g"], position: "inside" })).toBe(false);
    expect(isValidDrop(g, { kind: "group", id: "other", ancestors: [], position: "inside" })).toBe(true);
  });

  it("every (state × event) pair is handled without throwing", () => {
    const states: DndState[] = [
      { kind: "idle" },
      { kind: "dragging", item: page("a") },
      { kind: "over", item: page("a"), target: onPage("b", 0, "before"), valid: true },
      { kind: "dropping", item: page("a"), target: onPage("b", 0, "before") },
    ];
    const events: DndEvent[] = [
      { type: "start", item: page("z") },
      { type: "over", target: onPage("b", 0, "after") },
      { type: "leave" },
      { type: "drop" },
      { type: "done" },
      { type: "cancel" },
    ];
    for (const s of states) for (const e of events) expect(() => dndReducer(s, e)).not.toThrow();
  });
});
