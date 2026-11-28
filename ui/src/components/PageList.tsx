// Middle pane: pages of the current section (subpages, sorting, drag & drop).

import type { Page } from "../api/types";
import { pageIndent } from "../lib/format";
import { dndReducer, type DndState, type DropTarget } from "../lib/dnd";
import { neighbours, pageSubtree, sortPages, subtreeDepth } from "../lib/tree";
import { useWs } from "../state/workspace";
import { useOverlays, type MenuItem } from "../ui/overlays";
import { Icon } from "./Icon";

export function PageList({ dnd, send }: { dnd: DndState; send: (e: Parameters<typeof dndReducer>[1]) => void }) {
  const ws = useWs();
  const { menus } = useOverlays();
  const ro = ws.readOnly;
  const custom = ws.pageSort === "custom";
  const pages = sortPages(ws.pages, ws.pageSort);

  if (!ws.section) return <nav className="pane pages-pane" aria-label="Pages" />;

  const otherSections = ws.tree.sections.filter((s) => s.id !== ws.sectionId);
  const menu = (p: Page): MenuItem[] => [
    { label: "New page below", run: () => void ws.actions.addPage(), disabled: ro },
    { label: "New subpage", run: () => void ws.actions.addSubpage(p.id), disabled: ro || p.level >= 2 },
    { separator: true, label: "" },
    { label: "Copy link to page", run: () => void ws.actions.copyPageLink(p.id) },
    {
      label: "Move to section",
      disabled: ro || otherSections.length === 0,
      children: otherSections.map((s) => ({ label: s.name, run: () => void ws.actions.movePage(p.id, s.id, null, null, null) })),
    },
    {
      label: "Copy to section",
      disabled: ro,
      children: ws.tree.sections.map((s) => ({ label: s.name, run: () => void ws.actions.copyPage(p.id, s.id) })),
    },
    {
      label: "Make subpage of previous",
      disabled: ro || !custom || p.level >= 2,
      run: () => {
        const i = ws.pages.findIndex((x) => x.id === p.id);
        const prev = [...ws.pages.slice(0, i)].reverse().find((x) => x.level <= p.level);
        if (prev && ws.sectionId) void ws.actions.movePage(p.id, ws.sectionId, prev.id, ws.pages[i - 1]?.id ?? null, ws.pages[i + 1]?.id ?? null);
      },
    },
    {
      label: "Promote (outdent)",
      disabled: ro || !custom || p.level === 0,
      run: () => {
        const parent = ws.pages.find((x) => x.id === p.parentPageId);
        if (ws.sectionId && parent) {
          const sub = pageSubtree(ws.pages, parent.id);
          const lastOfParent = ws.pages.filter((x) => sub.includes(x.id)).at(-1)?.id ?? parent.id;
          const ids = ws.pages.map((x) => x.id);
          const after = ids[ids.indexOf(lastOfParent) + 1] ?? null;
          void ws.actions.movePage(p.id, ws.sectionId, parent.parentPageId, lastOfParent, after);
        }
      },
    },
    { separator: true, label: "" },
    { label: "Delete page", danger: true, run: () => void ws.actions.deletePage(p.id), disabled: ro },
  ];

  const targetFor = (p: Page, e: React.DragEvent): DropTarget => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const indentX = e.clientX - r.left - pageIndent(p.level);
    const rel = (e.clientY - r.top) / r.height;
    if (rel >= 0.5 && indentX > 40) return { kind: "page", id: p.id, level: p.level, position: "child" };
    return { kind: "page", id: p.id, level: p.level, position: rel < 0.5 ? "before" : "after" };
  };

  const drop = async () => {
    if (dnd.kind !== "over" || !dnd.valid || dnd.item.kind !== "page" || dnd.target.kind !== "page" || !ws.sectionId) return send({ type: "drop" });
    const { item, target } = dnd;
    send({ type: "drop" });
    try {
      const ids = ws.pages.map((p) => p.id).filter((id) => !item.subtree.includes(id));
      const t = ws.pages.find((p) => p.id === target.id);
      if (target.position === "child") {
        const sub = pageSubtree(ws.pages, target.id).filter((id) => ids.includes(id));
        const last = sub.at(-1) ?? target.id;
        const after = ids[ids.indexOf(last) + 1] ?? null;
        await ws.actions.movePage(item.id, ws.sectionId, target.id, last, after);
      } else {
        const anchor = target.position === "after" ? (pageSubtree(ws.pages, target.id).filter((id) => ids.includes(id)).at(-1) ?? target.id) : target.id;
        const n = neighbours(ids, item.id, anchor, target.position);
        await ws.actions.movePage(item.id, ws.sectionId, t?.parentPageId ?? null, n.before, n.after);
      }
    } finally {
      send({ type: "done" });
    }
  };

  return (
    <nav className="pane pages-pane" aria-label="Pages">
      {!ro && (
        <button className="pane-add pane-add-top" onClick={() => void ws.actions.addPage()} title="Add page (Ctrl+N)">
          <Icon name="plus" size={16} />
          Add page
        </button>
      )}
      {!custom && <div className="pane-note">Sorted by {ws.pageSort}. Drag to reorder in Custom order.</div>}
      <ul className="pane-list" role="listbox" aria-label="Pages">
        {pages.map((p) => {
          const over = dnd.kind === "over" && dnd.target.kind === "page" && dnd.target.id === p.id ? dnd : null;
          return (
            <li
              key={p.id}
              role="option"
              aria-selected={p.id === ws.pageId}
              tabIndex={0}
              draggable={!ro && custom}
              className={`pane-item page-item${p.title.trim() ? "" : " untitled"}${over ? ` drop-${over.target.kind === "page" ? over.target.position : ""}${over.valid ? "" : " drop-invalid"}` : ""}`}
              style={{ paddingLeft: custom ? pageIndent(p.level) : 12 }}
              onClick={() => ws.actions.selectPage(p.id)}
              onContextMenu={(e) => menus.open(e, menu(p))}
              onKeyDown={(e) => {
                if (e.key === "Enter") ws.actions.selectPage(p.id);
                if (e.key === "Delete" && !ro) void ws.actions.deletePage(p.id);
                if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                  e.preventDefault();
                  const i = pages.findIndex((x) => x.id === p.id) + (e.key === "ArrowDown" ? 1 : -1);
                  const next = pages[i];
                  if (next) {
                    ws.actions.selectPage(next.id);
                    (e.currentTarget.parentElement?.children[i] as HTMLElement | undefined)?.focus();
                  }
                }
              }}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", p.displayTitle);
                send({ type: "start", item: { kind: "page", id: p.id, level: p.level, depth: subtreeDepth(ws.pages, p.id), subtree: pageSubtree(ws.pages, p.id) } });
              }}
              onDragOver={(e) => {
                if (dnd.kind === "idle") return;
                e.preventDefault();
                send({ type: "over", target: targetFor(p, e) });
              }}
              onDragLeave={() => send({ type: "leave" })}
              onDrop={(e) => {
                e.preventDefault();
                void drop();
              }}
              onDragEnd={() => send({ type: "cancel" })}
            >
              <span className="pane-item-label">{p.displayTitle}</span>
              <span className="page-date-mini">{new Date(p.modifiedAt).toLocaleDateString()}</span>
            </li>
          );
        })}
      </ul>
      {pages.length === 0 && <p className="pane-empty">This section is empty.</p>}
    </nav>
  );
}
