// Side panels: Tags summary and Recycle Bin. Also the Ctrl+F find bar.

import { useCallback, useEffect, useRef, useState } from "react";
import type { RecycleBin, TagHit } from "../api/types";
import { useWs } from "../state/workspace";
import { useOverlays } from "../ui/overlays";
import { Icon } from "./Icon";

export function TagsPanel() {
  const ws = useWs();
  const [hits, setHits] = useState<TagHit[] | null>(null);
  const [hideDone, setHideDone] = useState(false);

  useEffect(() => {
    ws.api.tagSummary().then(setHits, ws.fail);
  }, [ws.api, ws.fail, ws.contentVersion]);

  const byTag = new Map<string, TagHit[]>();
  for (const h of hits ?? []) {
    if (hideDone && h.done) continue;
    byTag.set(h.tag, [...(byTag.get(h.tag) ?? []), h]);
  }
  const defOf = (id: string) => ws.tagDefs.find((d) => d.id === id);

  return (
    <aside className="side-panel" aria-label="Tags summary">
      <header>
        <h2>Tags</h2>
        <button className="icon-btn" aria-label="Close" onClick={() => ws.setPanel("none")}>
          <Icon name="close" size={16} />
        </button>
      </header>
      <label className="panel-option">
        <input type="checkbox" checked={hideDone} onChange={(e) => setHideDone(e.target.checked)} /> Hide completed To Do items
      </label>
      {hits === null && <p className="muted">Loading…</p>}
      {hits?.length === 0 && <p className="muted">No tagged notes yet. Select text and pick a tag on the Home tab.</p>}
      {[...byTag.entries()].map(([tag, items]) => (
        <section key={tag} className="tag-group">
          <h3>
            <span style={{ color: defOf(tag)?.color }}>{defOf(tag)?.icon ?? "•"}</span> {defOf(tag)?.name ?? tag} <small>({items.length})</small>
          </h3>
          <ul>
            {items.map((h, i) => (
              <li key={i}>
                <button className={h.done ? "done" : ""} onClick={() => void ws.navigate(h.notebookId, h.sectionId, h.pageId)}>
                  <span className="tag-text">{h.text || "(empty)"}</span>
                  <small>
                    {h.pageTitle} · {h.notebookName}
                  </small>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </aside>
  );
}

export function RecyclePanel() {
  const ws = useWs();
  const { dialogs, toasts } = useOverlays();
  const [bin, setBin] = useState<RecycleBin | null>(null);
  const nb = ws.notebookId;

  const load = useCallback(() => {
    if (nb) ws.api.recycleBin(nb).then(setBin, ws.fail);
  }, [nb, ws.api, ws.fail]);
  useEffect(load, [load]);

  if (!nb) return null;
  const daysLeft = (deletedAt: number | null) => Math.max(0, 60 - Math.floor((Date.now() - (deletedAt ?? Date.now())) / 86_400_000));
  const act = async (f: () => Promise<void>, msg: string) => {
    try {
      await f();
      toasts.show(msg);
      load();
      ws.actions.refreshTree();
      ws.actions.refreshPages();
    } catch (e) {
      ws.fail(e);
    }
  };

  return (
    <aside className="side-panel" aria-label="Recycle Bin">
      <header>
        <h2>Recycle Bin</h2>
        <button className="icon-btn" aria-label="Close" onClick={() => ws.setPanel("none")}>
          <Icon name="close" size={16} />
        </button>
      </header>
      <p className="muted">Deleted items are kept for 60 days.</p>
      {bin && !bin.pages.length && !bin.sections.length && <p className="muted">The Recycle Bin is empty.</p>}
      {!!bin?.sections.length && <h3>Sections</h3>}
      <ul className="bin-list">
        {bin?.sections.map((s) => (
          <li key={s.id}>
            <span className="bin-name">{s.name}</span>
            <small>{daysLeft(s.deletedAt)} days left</small>
            <button disabled={ws.readOnly} onClick={() => void act(() => ws.api.restoreSection(nb, s.id), `Restored "${s.name}".`)}>Restore</button>
            <button disabled={ws.readOnly} className="danger" onClick={async () => (await dialogs.confirm("Delete permanently", `Permanently delete "${s.name}" and its pages?`, { okLabel: "Delete", danger: true })) && void act(() => ws.api.purgeSection(nb, s.id), "Deleted permanently.")}>Delete</button>
          </li>
        ))}
      </ul>
      {!!bin?.pages.length && <h3>Pages</h3>}
      <ul className="bin-list">
        {bin?.pages.map((p) => (
          <li key={p.id}>
            <span className="bin-name">{p.displayTitle}</span>
            <small>{daysLeft(p.deletedAt)} days left</small>
            <button disabled={ws.readOnly} onClick={() => void act(() => ws.api.restorePage(nb, p.id), `Restored "${p.displayTitle}".`)}>Restore</button>
            <button disabled={ws.readOnly} className="danger" onClick={async () => (await dialogs.confirm("Delete permanently", `Permanently delete "${p.displayTitle}"?`, { okLabel: "Delete", danger: true })) && void act(() => ws.api.purgePage(nb, p.id), "Deleted permanently.")}>Delete</button>
          </li>
        ))}
      </ul>
      {bin && (bin.pages.length > 0 || bin.sections.length > 0) && (
        <button
          className="btn-danger panel-footer-btn"
          disabled={ws.readOnly}
          onClick={async () => (await dialogs.confirm("Empty Recycle Bin", "Permanently delete everything in the Recycle Bin?", { okLabel: "Empty", danger: true })) && void act(() => ws.api.emptyRecycleBin(nb), "Recycle Bin emptied.")}
        >
          Empty Recycle Bin
        </button>
      )}
    </aside>
  );
}

/** Ctrl+F: find text on the current page (uses the webview's find). */
export function FindBar() {
  const ws = useWs();
  const [q, setQ] = useState("");
  const [miss, setMiss] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  const find = (backwards: boolean) => {
    if (!q) return;
    const w = window as unknown as { find?: (s: string, cs: boolean, back: boolean, wrap: boolean) => boolean };
    const found = w.find?.(q, false, backwards, true) ?? false;
    setMiss(!found);
  };

  return (
    <div className="find-bar" role="search">
      <Icon name="search" size={16} />
      <input
        ref={input}
        aria-label="Find on page"
        placeholder="Find on page"
        value={q}
        aria-invalid={miss}
        onChange={(e) => (setQ(e.target.value), setMiss(false))}
        onKeyDown={(e) => {
          if (e.key === "Enter") find(e.shiftKey);
          if (e.key === "Escape") ws.setFindOpen(false);
        }}
      />
      {miss && <span className="find-miss">No matches</span>}
      <button onClick={() => find(true)} aria-label="Previous match">↑</button>
      <button onClick={() => find(false)} aria-label="Next match">↓</button>
      <button onClick={() => ws.setFindOpen(false)} aria-label="Close find">
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}
