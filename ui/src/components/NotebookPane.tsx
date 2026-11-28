// Left pane: notebook switcher + section tree (groups, colours, drag & drop).

import { useEffect, useRef, useState } from "react";
import { safeColor } from "../lib/format";
import { dndReducer, type DndState, type DropTarget } from "../lib/dnd";
import { flattenTree, neighbours, type TreeNode } from "../lib/tree";
import { useWs } from "../state/workspace";
import { useOverlays, type MenuItem } from "../ui/overlays";
import { Icon } from "./Icon";
import { InlineEdit } from "./InlineEdit";
import { SECTION_COLORS } from "./colors";

export function NotebookPane({ dnd, send }: { dnd: DndState; send: (e: Parameters<typeof dndReducer>[1]) => void }) {
  const ws = useWs();
  const { menus } = useOverlays();
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [switcher, setSwitcher] = useState(false);
  const switcherRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!switcher) return;
    const close = (e: MouseEvent) => !switcherRef.current?.contains(e.target as Node) && setSwitcher(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setSwitcher(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [switcher]);
  const [renaming, setRenaming] = useState<string | null>(null);
  const nodes = flattenTree(ws.tree.groups, ws.tree.sections, collapsed);
  const ro = ws.readOnly;

  if (!ws.notebook) return null;

  const notebookMenu = (id: string): MenuItem[] => [
    { label: "Rename notebook…", run: () => void ws.actions.renameNotebook(id), disabled: ro },
    { label: "Close notebook", run: () => void ws.actions.closeNotebook(id) },
  ];

  const sectionMenu = (n: TreeNode): MenuItem[] => [
    { label: "Rename", run: () => setRenaming(n.id), disabled: ro },
    {
      label: "Section color",
      disabled: ro,
      children: SECTION_COLORS.map((c) => ({ label: c.name, run: () => void ws.actions.setSectionColor(n.id, c.hex) })),
    },
    {
      label: "Move to",
      disabled: ro,
      children: [
        { label: "Top level", run: () => void ws.actions.moveSection(n.id, null, lastSectionIn(null), null) },
        ...ws.tree.groups.map((g) => ({ label: g.name, run: () => void ws.actions.moveSection(n.id, g.id, lastSectionIn(g.id), null) })),
      ],
    },
    { separator: true, label: "" },
    { label: "New section", run: () => void ws.actions.addSection(n.parentGroup), disabled: ro },
    { label: "New section group", run: () => void ws.actions.addGroup(n.parentGroup), disabled: ro },
    { separator: true, label: "" },
    { label: "Delete section", danger: true, run: () => void ws.actions.deleteSection(n.id), disabled: ro },
  ];

  const groupMenu = (n: TreeNode): MenuItem[] => [
    { label: "Rename", run: () => setRenaming(n.id), disabled: ro },
    { label: "New section in group", run: () => void ws.actions.addSection(n.id), disabled: ro },
    { label: "New group inside", run: () => void ws.actions.addGroup(n.id), disabled: ro },
    { separator: true, label: "" },
    { label: "Delete group", danger: true, run: () => void ws.actions.deleteGroup(n.id), disabled: ro },
  ];

  const lastSectionIn = (g: string | null) => ws.tree.sections.filter((s) => s.groupId === g).at(-1)?.id ?? null;

  const targetFor = (n: TreeNode, e: React.DragEvent): DropTarget => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const rel = (e.clientY - r.top) / r.height;
    if (n.kind === "group") {
      return { kind: "group", id: n.id, ancestors: n.ancestors, position: rel < 0.25 ? "before" : rel > 0.75 ? "after" : "inside" };
    }
    return { kind: "section", id: n.id, groupId: n.parentGroup, position: rel < 0.5 ? "before" : "after" };
  };

  const drop = async () => {
    if (dnd.kind !== "over" || !dnd.valid) return send({ type: "drop" });
    const { item, target } = dnd;
    send({ type: "drop" });
    try {
      if (item.kind === "section" && target.kind === "section") {
        const siblings = ws.tree.sections.filter((s) => s.groupId === target.groupId).map((s) => s.id);
        const n = neighbours(siblings, item.id, target.id, target.position);
        await ws.actions.moveSection(item.id, target.groupId, n.before, n.after);
      } else if (item.kind === "section" && target.kind === "group") {
        if (target.position === "inside") await ws.actions.moveSection(item.id, target.id, lastSectionIn(target.id), null);
      } else if (item.kind === "group" && target.kind === "group") {
        const parent = target.position === "inside" ? target.id : (ws.tree.groups.find((g) => g.id === target.id)?.parentId ?? null);
        if (target.position === "inside") await ws.actions.moveGroup(item.id, parent, ws.tree.groups.filter((g) => g.parentId === parent).at(-1)?.id ?? null, null);
        else {
          const sib = ws.tree.groups.filter((g) => g.parentId === parent).map((g) => g.id);
          const n = neighbours(sib, item.id, target.id, target.position);
          await ws.actions.moveGroup(item.id, parent, n.before, n.after);
        }
      } else if (item.kind === "page" && target.kind === "sectionForPage") {
        await ws.actions.movePage(item.id, target.sectionId, null, null, null);
      }
    } finally {
      send({ type: "done" });
    }
  };

  return (
    <nav className="pane sections-pane" aria-label="Notebooks and sections">
      <div className="notebook-switcher" ref={switcherRef}>
        <button
          className="notebook-header"
          aria-haspopup="listbox"
          aria-expanded={switcher}
          title={ws.notebook.path}
          onClick={() => setSwitcher((s) => !s)}
          onContextMenu={(e) => menus.open(e, notebookMenu(ws.notebook!.id))}
        >
          <Icon name="notebook" />
          <span className="notebook-name">{ws.notebook.name}</span>
          {ws.notebook.readOnly && <span className="badge">Read-only</span>}
          <Icon name="chevronDown" size={14} />
        </button>
        {switcher && (
          <div className="notebook-list" role="listbox" aria-label="Open notebooks">
            {ws.app?.notebooks.map((n) => (
              <button
                key={n.id}
                role="option"
                aria-selected={n.id === ws.notebookId}
                onClick={() => (setSwitcher(false), void ws.actions.selectNotebook(n.id))}
                onContextMenu={(e) => menus.open(e, notebookMenu(n.id))}
                title={n.path}
              >
                <Icon name="notebook" size={16} /> {n.name}
              </button>
            ))}
            <hr />
            <button onClick={() => (setSwitcher(false), void ws.actions.newNotebook())}>
              <Icon name="plus" size={16} /> New notebook…
            </button>
            <button onClick={() => (setSwitcher(false), void ws.actions.openNotebook())}>
              <Icon name="open" size={16} /> Open notebook…
            </button>
          </div>
        )}
      </div>

      <ul className="pane-list" role="tree" aria-label="Sections">
        {nodes.map((n) => {
          const isOver = dnd.kind === "over" && "id" in dnd.target && dnd.target.id === n.id;
          const overSection = dnd.kind === "over" && dnd.target.kind === "sectionForPage" && dnd.target.sectionId === n.id;
          const pos = isOver && dnd.kind === "over" && "position" in dnd.target ? dnd.target.position : null;
          return (
            <li
              key={n.id}
              role="treeitem"
              aria-selected={n.kind === "section" && n.id === ws.sectionId}
              aria-expanded={n.kind === "group" ? !collapsed.has(n.id) : undefined}
              tabIndex={0}
              draggable={!ro}
              className={`pane-item ${n.kind}-item${isOver || overSection ? ` drop-${pos ?? "inside"}${dnd.kind === "over" && !dnd.valid ? " drop-invalid" : ""}` : ""}`}
              style={{ paddingLeft: 12 + n.depth * 16 }}
              onClick={() => {
                if (n.kind === "section") ws.actions.selectSection(n.id);
                else setCollapsed((c) => toggle(c, n.id));
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") n.kind === "section" ? ws.actions.selectSection(n.id) : setCollapsed((c) => toggle(c, n.id));
                if (e.key === "F2" && !ro) setRenaming(n.id);
                if (e.key === "Delete" && !ro) void (n.kind === "section" ? ws.actions.deleteSection(n.id) : ws.actions.deleteGroup(n.id));
              }}
              onContextMenu={(e) => menus.open(e, n.kind === "section" ? sectionMenu(n) : groupMenu(n))}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", n.name);
                send({ type: "start", item: n.kind === "section" ? { kind: "section", id: n.id, groupId: n.parentGroup } : { kind: "group", id: n.id, ancestors: n.ancestors } });
              }}
              onDragOver={(e) => {
                if (dnd.kind === "idle") return;
                e.preventDefault();
                const item = dnd.kind === "dragging" || dnd.kind === "over" ? dnd.item : null;
                if (item?.kind === "page") {
                  if (n.kind === "section") send({ type: "over", target: { kind: "sectionForPage", sectionId: n.id } });
                } else send({ type: "over", target: targetFor(n, e) });
              }}
              onDragLeave={() => send({ type: "leave" })}
              onDrop={(e) => {
                e.preventDefault();
                void drop();
              }}
              onDragEnd={() => send({ type: "cancel" })}
            >
              {n.kind === "group" ? (
                <Icon name={collapsed.has(n.id) ? "chevron" : "chevronDown"} size={14} />
              ) : (
                <span className="section-swatch" style={{ background: safeColor(n.color ?? "") }} />
              )}
              {n.kind === "group" && <Icon name="folder" size={16} />}
              <InlineEdit
                className="pane-item-label"
                ariaLabel={n.kind === "section" ? "Section name" : "Group name"}
                value={n.name}
                editing={renaming === n.id}
                onDone={() => setRenaming(null)}
                onCommit={(name) => (n.kind === "section" ? ws.actions.renameSection(n.id, name) : ws.actions.renameGroup(n.id, name))}
              />
            </li>
          );
        })}
      </ul>
      {!ro && (
        <div className="pane-footer">
          <button
            className="pane-add"
            onClick={async () => {
              const id = await ws.actions.addSection(null);
              if (id) setRenaming(id);
            }}
          >
            <Icon name="plus" size={16} />
            Add section
          </button>
          <button className="icon-btn" title="New section group" aria-label="New section group" onClick={() => void ws.actions.addGroup(null)}>
            <Icon name="folder" size={16} />
          </button>
        </div>
      )}
    </nav>
  );
}

function toggle(s: Set<string>, id: string): Set<string> {
  const n = new Set(s);
  if (n.has(id)) n.delete(id);
  else n.add(id);
  return n;
}
