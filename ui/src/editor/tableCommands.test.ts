// @vitest-environment jsdom
import { Editor } from "@tiptap/core";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import StarterKit from "@tiptap/starter-kit";
import { afterEach, describe, expect, it } from "vitest";
import { canTableAction, runTableAction, TABLE_ACTIONS, tableMenuItems } from "./tableCommands";

let editor: Editor | null = null;
afterEach(() => {
  editor?.destroy();
  editor = null;
});

function setup() {
  editor = new Editor({ element: document.createElement("div"), extensions: [StarterKit, Table, TableRow, TableHeader, TableCell], content: "<p></p>" });
  return editor;
}

function size(ed: Editor): { rows: number; cols: number } {
  const table = ed.state.doc.firstChild;
  if (table?.type.name !== "table") return { rows: 0, cols: 0 };
  return { rows: table.childCount, cols: table.firstChild?.childCount ?? 0 };
}

const action = (id: string) => {
  const a = TABLE_ACTIONS.find((x) => x.id === id);
  if (!a) throw new Error(id);
  return a;
};

describe("table actions", () => {
  it("inserts any size, then adds and removes rows and columns", () => {
    const ed = setup();
    ed.chain().focus().insertTable({ rows: 7, cols: 5, withHeaderRow: true }).run();
    expect(size(ed)).toEqual({ rows: 7, cols: 5 });
    for (const id of ["rowAbove", "rowBelow"]) expect(runTableAction(ed, action(id))).toBe(true);
    expect(size(ed)).toEqual({ rows: 9, cols: 5 });
    for (const id of ["colLeft", "colRight"]) runTableAction(ed, action(id));
    expect(size(ed)).toEqual({ rows: 9, cols: 7 });
    runTableAction(ed, action("delRow"));
    runTableAction(ed, action("delCol"));
    expect(size(ed)).toEqual({ rows: 8, cols: 6 });
    runTableAction(ed, action("delTable"));
    expect(ed.state.doc.firstChild?.type.name).not.toBe("table");
  });

  it("the right-click menu lists every action, grouped, disabling what cannot apply", () => {
    const ed = setup();
    ed.chain().focus().insertTable({ rows: 2, cols: 2 }).run();
    const items = tableMenuItems(ed);
    const labels = items.filter((i) => !i.separator).map((i) => i.label);
    expect(labels).toEqual(TABLE_ACTIONS.map((a) => a.menuLabel));
    expect(items.filter((i) => i.separator)).toHaveLength(2);
    // a single cell cannot be split or merged; inserting always works
    expect(items.find((i) => i.label === "Merge or split cells")?.disabled).toBe(true);
    expect(items.find((i) => i.label === "Insert row below")?.disabled).toBe(false);
    items.find((i) => i.label === "Insert column right")?.run?.();
    expect(size(ed)).toEqual({ rows: 2, cols: 3 });
  });

  it("nothing applies outside a table or when read-only", () => {
    const ed = setup();
    expect(TABLE_ACTIONS.some((a) => canTableAction(ed, a))).toBe(false);
    ed.chain().focus().insertTable({ rows: 2, cols: 2 }).run();
    ed.setEditable(false);
    expect(TABLE_ACTIONS.some((a) => canTableAction(ed, a))).toBe(false);
  });
});
