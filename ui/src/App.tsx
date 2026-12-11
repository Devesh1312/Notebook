import { useEffect, useReducer } from "react";
import { api, type NotebookApi } from "./api/client";
import { insertLink } from "./components/Ribbon";
import { Icon } from "./components/Icon";
import { NotebookPane } from "./components/NotebookPane";
import { PageCanvas } from "./components/PageCanvas";
import { PageList } from "./components/PageList";
import { FindBar, RecyclePanel, TagsPanel } from "./components/Panels";
import { Ribbon } from "./components/Ribbon";
import { MiniToolbar } from "./components/MiniToolbar";
import { FOCUS_SEARCH_EVENT } from "./components/SearchBox";
import { toggleTag } from "./editor/tags";
import { dndReducer, type DndState } from "./lib/dnd";
import { useWs, WorkspaceProvider } from "./state/workspace";
import { OverlayProvider, useOverlays } from "./ui/overlays";

export function App({ backend = api }: { backend?: NotebookApi }) {
  return (
    <OverlayProvider>
      <WorkspaceProvider api={backend}>
        <Shell />
      </WorkspaceProvider>
    </OverlayProvider>
  );
}

function Shell() {
  const ws = useWs();
  const { dialogs } = useOverlays();
  const [dnd, send] = useReducer(dndReducer, { kind: "idle" } as DndState);

  // Global keyboard shortcuts (OneNote-compatible where possible).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ctrl = e.ctrlKey || e.metaKey;
      const inText = !!(e.target as HTMLElement | null)?.closest?.(".ProseMirror, input, textarea, select");
      const ed = ws.activeEditor && !ws.activeEditor.isDestroyed ? ws.activeEditor : null;
      const k = e.key.toLowerCase();
      if (e.key === "F11") {
        e.preventDefault();
        ws.setFullPage(!ws.fullPage);
      } else if (ctrl && k === "e" && !e.shiftKey) {
        e.preventDefault();
        window.dispatchEvent(new Event(FOCUS_SEARCH_EVENT));
      } else if (ctrl && k === "f") {
        e.preventDefault();
        ws.setFindOpen(true);
      } else if (ctrl && k === "n" && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        void ws.actions.addPage();
      } else if (ctrl && e.shiftKey && e.altKey && k === "n") {
        e.preventDefault();
        if (ws.pageId) void ws.actions.addSubpage(ws.pageId);
      } else if (ctrl && k === "t") {
        e.preventDefault();
        void ws.actions.addSection();
      } else if (ctrl && k === "k" && ed) {
        e.preventDefault();
        void insertLink(ed, dialogs);
      } else if (ctrl && k === "p") {
        e.preventDefault();
        window.print();
      } else if (ctrl && !e.altKey && !e.shiftKey && /^[1-9]$/.test(e.key) && ed?.isFocused) {
        const def = ws.tagDefs[Number(e.key) - 1];
        if (def) {
          e.preventDefault();
          toggleTag(ed, def.id);
        }
      } else if (e.altKey && e.shiftKey && ed?.isFocused && (k === "d" || k === "t" || k === "f")) {
        e.preventDefault();
        const now = new Date();
        const d = now.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
        const t = now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
        ed.chain().focus().insertContent(k === "d" ? d : k === "t" ? t : `${d} ${t}`).run();
      } else if (ctrl && !inText && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        ws.setZoom(ws.zoom + 0.1);
      } else if (ctrl && !inText && e.key === "-") {
        e.preventDefault();
        ws.setZoom(ws.zoom - 0.1);
      } else if (ctrl && !inText && e.key === "0") {
        e.preventDefault();
        ws.setZoom(1);
      } else if (ctrl && !inText && k === "z") {
        e.preventDefault();
        void ws.actions.undo();
      } else if (e.key === "Escape" && dnd.kind !== "idle") {
        send({ type: "cancel" });
      }
      // App shortcuts win over the editor's (e.g. Ctrl+E would also toggle inline code).
      if (e.defaultPrevented) e.stopPropagation();
    };
    // Capture phase: runs before ProseMirror's own key handling.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [ws, dialogs, dnd.kind]);

  // Never navigate the webview away (dropped files, stray links).
  useEffect(() => {
    const block = (e: DragEvent) => {
      if (!(e.target as HTMLElement | null)?.closest?.(".page-body, .ProseMirror")) e.preventDefault();
    };
    window.addEventListener("dragover", block);
    window.addEventListener("drop", block);
    return () => {
      window.removeEventListener("dragover", block);
      window.removeEventListener("drop", block);
    };
  }, []);

  if (!ws.app) return <div className="app-loading" aria-busy="true" />;

  return (
    <div className={`app${ws.fullPage ? " full-page" : ""}`}>
      {!ws.fullPage && <Ribbon />}
      <MiniToolbar editor={ws.activeEditor && !ws.activeEditor.isDestroyed ? ws.activeEditor : null} />
      {ws.notebook ? (
        <div className="workspace">
          {!ws.fullPage && <NotebookPane dnd={dnd} send={send} />}
          {!ws.fullPage && <PageList dnd={dnd} send={send} />}
          <div className="canvas-wrap">
            {ws.findOpen && <FindBar />}
            {ws.notebook.readOnly && (
              <div className="banner" role="status">
                <Icon name="warning" />
                <span>This notebook was created by a newer version of Notebook. It is open read-only.</span>
              </div>
            )}
            <PageCanvas />
            {ws.fullPage && (
              <button className="exit-full" onClick={() => ws.setFullPage(false)} title="Exit full page view (F11)">
                <Icon name="expand" size={16} />
              </button>
            )}
          </div>
          {ws.panel === "tags" && <TagsPanel />}
          {ws.panel === "recycle" && <RecyclePanel />}
        </div>
      ) : (
        <div className="canvas canvas-empty">
          <div className="welcome">
            <h1>No notebook is open</h1>
            <button className="btn-primary" onClick={() => void ws.actions.newNotebook()}>
              New notebook
            </button>
            <button onClick={() => void ws.actions.openNotebook()}>Open notebook…</button>
          </div>
        </div>
      )}
    </div>
  );
}
