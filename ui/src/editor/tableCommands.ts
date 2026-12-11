// Table editing actions, shared by the ribbon's contextual Table tab and the
// right-click menu inside a table. Add an action by adding a row here.

import type { ChainedCommands, Editor } from "@tiptap/core";
import type { IconName } from "../components/Icon";
import type { MenuItem } from "../ui/overlays";

export type TableGroup = "Insert" | "Delete" | "Format";

export interface TableAction {
  id: string;
  group: TableGroup;
  /** Ribbon button label (the group name gives context). */
  label: string;
  /** Right-click menu label (stands alone). */
  menuLabel: string;
  icon: IconName;
  danger?: boolean;
  run: (c: ChainedCommands) => ChainedCommands;
}

export const TABLE_ACTIONS: readonly TableAction[] = [
  { id: "rowAbove", group: "Insert", label: "Row above", menuLabel: "Insert row above", icon: "rowAdd", run: (c) => c.addRowBefore() },
  { id: "rowBelow", group: "Insert", label: "Row below", menuLabel: "Insert row below", icon: "rowAdd", run: (c) => c.addRowAfter() },
  { id: "colLeft", group: "Insert", label: "Column left", menuLabel: "Insert column left", icon: "colAdd", run: (c) => c.addColumnBefore() },
  { id: "colRight", group: "Insert", label: "Column right", menuLabel: "Insert column right", icon: "colAdd", run: (c) => c.addColumnAfter() },
  { id: "delRow", group: "Delete", label: "Row", menuLabel: "Delete row", icon: "rowDel", run: (c) => c.deleteRow() },
  { id: "delCol", group: "Delete", label: "Column", menuLabel: "Delete column", icon: "colDel", run: (c) => c.deleteColumn() },
  { id: "delTable", group: "Delete", label: "Table", menuLabel: "Delete table", icon: "trash", danger: true, run: (c) => c.deleteTable() },
  { id: "header", group: "Format", label: "Header row", menuLabel: "Header row on/off", icon: "table", run: (c) => c.toggleHeaderRow() },
  { id: "merge", group: "Format", label: "Merge / split", menuLabel: "Merge or split cells", icon: "table", run: (c) => c.mergeOrSplit() },
];

export function runTableAction(editor: Editor, a: TableAction): boolean {
  return a.run(editor.chain().focus()).run();
}

/** Whether `a` can apply at the current selection (e.g. merge needs several cells). */
export function canTableAction(editor: Editor, a: TableAction): boolean {
  return editor.isEditable && a.run(editor.can().chain().focus()).run();
}

/** Right-click menu for a table: one section per group, separated. */
export function tableMenuItems(editor: Editor): MenuItem[] {
  const items: MenuItem[] = [];
  let last: TableGroup | null = null;
  for (const a of TABLE_ACTIONS) {
    if (last && a.group !== last) items.push({ separator: true, label: "" });
    last = a.group;
    items.push({ label: a.menuLabel, danger: a.danger ?? false, disabled: !canTableAction(editor, a), run: () => runTableAction(editor, a) });
  }
  return items;
}
