// State machine #10 — drag & drop of sections, groups and pages.
//
//   idle ─start(item)─▶ dragging ─over(target)─▶ over(valid|invalid) ─drop─▶ dropping ─done─▶ idle
//                          └──────────── cancel (Esc / leave window) ───────────▶ idle
//
// Validity is decided purely here (and re-checked by the backend).

export type DragItem =
  | { kind: "section"; id: string; groupId: string | null }
  | { kind: "group"; id: string; ancestors: string[] }
  | { kind: "page"; id: string; level: number; depth: number; subtree: string[] };

export type DropTarget =
  | { kind: "section"; id: string; groupId: string | null; position: "before" | "after" }
  | { kind: "group"; id: string; ancestors: string[]; position: "before" | "after" | "inside" }
  | { kind: "page"; id: string; level: number; position: "before" | "after" | "child" }
  | { kind: "sectionForPage"; sectionId: string };

export type DndState =
  | { kind: "idle" }
  | { kind: "dragging"; item: DragItem }
  | { kind: "over"; item: DragItem; target: DropTarget; valid: boolean }
  | { kind: "dropping"; item: DragItem; target: DropTarget };

export type DndEvent =
  | { type: "start"; item: DragItem }
  | { type: "over"; target: DropTarget }
  | { type: "leave" }
  | { type: "drop" }
  | { type: "done" }
  | { type: "cancel" };

export function isValidDrop(item: DragItem, t: DropTarget): boolean {
  switch (item.kind) {
    case "section":
      if (t.kind === "section") return t.id !== item.id;
      return t.kind === "group";
    case "group":
      if (t.kind !== "group") return false;
      // Never into itself or its own subtree.
      return t.id !== item.id && !t.ancestors.includes(item.id);
    case "page":
      if (t.kind === "sectionForPage") return true;
      if (t.kind !== "page" || item.subtree.includes(t.id) || t.id === item.id) return false;
      // OneNote nesting limit: levels 0..2 (dragged subtree keeps its relative depth).
      {
        const newLevel = t.position === "child" ? t.level + 1 : t.level;
        return newLevel + item.depth <= 2;
      }
  }
}

export function dndReducer(s: DndState, e: DndEvent): DndState {
  switch (e.type) {
    case "start":
      return s.kind === "idle" ? { kind: "dragging", item: e.item } : s;
    case "over":
      if (s.kind === "dragging" || s.kind === "over") return { kind: "over", item: s.item, target: e.target, valid: isValidDrop(s.item, e.target) };
      return s;
    case "leave":
      return s.kind === "over" ? { kind: "dragging", item: s.item } : s;
    case "drop":
      if (s.kind === "over") return s.valid ? { kind: "dropping", item: s.item, target: s.target } : { kind: "idle" };
      return s.kind === "dragging" ? { kind: "idle" } : s;
    case "done":
      return s.kind === "dropping" ? { kind: "idle" } : s;
    case "cancel":
      return { kind: "idle" };
  }
}
