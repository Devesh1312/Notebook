// The page: title, date line and free-positioned containers (OneNote canvas).
// Machine #4 (page editor): unloaded → loading → editing | readOnly | loadError.

import { useCallback, useEffect, useRef, useState } from "react";
import type { ContainerDto, Page } from "../api/types";
import { ContainerEditor, type ContainerHandle } from "../editor/ContainerEditor";
import type { ImportedImage } from "../editor/pastePipeline";
import { formatPageDate } from "../lib/format";
import { imageFiles, sanitizeClipboardHtml } from "../lib/paste";
import { useWs } from "../state/workspace";
import { useOverlays } from "../ui/overlays";

type EditorState =
  | { kind: "loading" }
  | { kind: "ready"; containers: ContainerDto[] }
  | { kind: "error"; message: string };

interface Pending {
  html?: string;
  images?: ImportedImage[];
}

const DEFAULT_WIDTH = 640;

export function PageCanvas() {
  const ws = useWs();
  if (!ws.page || !ws.notebookId) {
    return (
      <main className="canvas canvas-empty">
        <p>{ws.section ? "Add a page to get started." : "Add a section to get started."}</p>
      </main>
    );
  }
  return <PageView key={`${ws.notebookId}:${ws.page.id}`} page={ws.page} notebookId={ws.notebookId} />;
}

function PageView({ page, notebookId }: { page: Page; notebookId: string }) {
  const ws = useWs();
  const { toasts } = useOverlays();
  const [state, setState] = useState<EditorState>({ kind: "loading" });
  const [title, setTitle] = useState(page.title);
  const [autoFocusId, setAutoFocusId] = useState<string | null>(null);
  const [pending, setPending] = useState<Record<string, Pending>>({});
  const titleRef = useRef<HTMLInputElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const handles = useRef(new Map<string, ContainerHandle>());
  const topZ = useRef(0);
  const { date, time } = formatPageDate(page.createdAt);
  const readOnly = ws.readOnly;

  const load = useCallback(async () => {
    setState({ kind: "loading" });
    try {
      const content = await ws.api.loadPage(notebookId, page.id);
      topZ.current = Math.max(0, ...content.containers.map((c) => c.z));
      setState({ kind: "ready", containers: content.containers });
    } catch (e) {
      setState({ kind: "error", message: (e as { message?: string }).message ?? "The page could not be loaded." });
    }
  }, [ws.api, notebookId, page.id]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => setTitle(page.title), [page.title]);
  useEffect(() => {
    if (ws.focusTitle === page.id) {
      titleRef.current?.focus();
      ws.clearFocusTitle();
    }
  }, [ws.focusTitle, page.id]);

  // Enter + the blur that follows must not save twice with a stale revision.
  const saved = useRef({ title: page.title, rev: page.rev });
  useEffect(() => {
    saved.current = { title: page.title, rev: page.rev };
  }, [page.title, page.rev]);
  const titleNow = useRef(title);
  titleNow.current = title;
  const commitTitle = useCallback((): Promise<void> => {
    const value = titleNow.current;
    if (readOnly || value === saved.current.title) return Promise.resolve();
    const prev = saved.current;
    saved.current = { title: value, rev: prev.rev + 1 };
    return ws.actions.renamePage({ ...page, rev: prev.rev }, value).catch((e: unknown) => {
      saved.current = prev;
      setTitle(prev.title);
      ws.fail(e);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readOnly, page.id]);
  // A title typed but not yet committed is saved on page switch (Ctrl+N, search, …) and on shutdown.
  const { registerFlusher } = ws;
  useEffect(() => registerFlusher(commitTitle), [registerFlusher, commitTitle]);
  useEffect(() => () => void commitTitle(), [commitTitle]);

  const addContainer = (x: number, y: number, extra?: Pending): string | null => {
    if (readOnly || state.kind !== "ready") return null;
    const c: ContainerDto = {
      id: crypto.randomUUID(),
      pageId: page.id,
      x: Math.max(0, Math.round(x)),
      y: Math.max(0, Math.round(y)),
      width: DEFAULT_WIDTH,
      z: ++topZ.current,
      content: "",
      rev: 0,
      recovered: null,
    };
    if (extra) setPending((p) => ({ ...p, [c.id]: extra }));
    setAutoFocusId(c.id);
    setState((s) => (s.kind === "ready" ? { ...s, containers: [...s.containers, c] } : s));
    return c.id;
  };

  const pointInBody = (clientX: number, clientY: number) => {
    const r = bodyRef.current?.getBoundingClientRect();
    const z = ws.zoom || 1;
    return r ? { x: (clientX - r.left) / z, y: (clientY - r.top) / z } : { x: 0, y: 0 };
  };

  const nextFreeY = () =>
    state.kind === "ready" && state.containers.length
      ? Math.max(...state.containers.map((c) => {
          const el = bodyRef.current?.querySelector<HTMLElement>(`[data-container="${c.id}"]`);
          return c.y + (el?.offsetHeight ?? 40);
        })) + 24
      : 0;

  /** Paste with no editor focused: drop the content into a new container. */
  const onCanvasPaste = async (e: React.ClipboardEvent) => {
    if (readOnly || (e.target as HTMLElement).closest(".note-container, input")) return;
    e.preventDefault();
    const files = imageFiles(e.clipboardData);
    const html = e.clipboardData.getData("text/html");
    const text = e.clipboardData.getData("text/plain");
    if (files.length) {
      const id = toasts.show("Adding image…", { kind: "progress" });
      try {
        const imgs: ImportedImage[] = [];
        for (const f of files) imgs.push(await ws.api.importImage(notebookId, new Uint8Array(await f.arrayBuffer())));
        toasts.dismiss(id);
        addContainer(0, nextFreeY(), { images: imgs });
      } catch (err) {
        toasts.update(id, (err as { message?: string }).message ?? "Image could not be added.", "error");
      }
      return;
    }
    if (html || text) {
      const safe = html ? sanitizeClipboardHtml(html) : text.split(/\r?\n/).map((l) => `<p>${escapeHtml(l)}</p>`).join("");
      addContainer(0, nextFreeY(), { html: safe });
    }
  };

  const onContainerRemoved = (id: string, wasSaved: boolean) => {
    handles.current.delete(id);
    setState((s) => (s.kind === "ready" ? { ...s, containers: s.containers.filter((c) => c.id !== id) } : s));
    if (wasSaved) void ws.api.deleteContainer(notebookId, id).then(ws.actions.contentChanged, ws.fail);
    else void ws.api.journalClear(id).catch(() => undefined);
  };

  const bodyHeight = state.kind === "ready" ? Math.max(600, ...state.containers.map((c) => c.y + 800)) : 600;

  return (
    <main className="canvas" aria-label="Page" onPaste={(e) => void onCanvasPaste(e)} tabIndex={-1}>
      <div className="page-sheet" style={{ zoom: ws.zoom }}>
        <div className="page-title-block">
          <input
            ref={titleRef}
            className="page-title"
            aria-label="Page title"
            placeholder="Untitled page"
            value={title}
            readOnly={readOnly}
            maxLength={1000}
            onChange={(e) => setTitle(e.target.value)}
            onBlur={() => void commitTitle()}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                setTitle(page.title);
                e.currentTarget.blur();
              }
              if (e.key === "Enter" || e.key === "ArrowDown") {
                e.preventDefault();
                commitTitle();
                const first = state.kind === "ready" ? state.containers[0] : undefined;
                if (first) handles.current.get(first.id)?.focusEnd();
                else addContainer(0, 0);
              }
            }}
          />
          <div className="page-title-rule" />
          <div className="page-date">
            <span>{date}</span>
            <span>{time}</span>
          </div>
        </div>

        <div
          ref={bodyRef}
          className="page-body"
          style={{ minHeight: bodyHeight }}
          onMouseDown={(e) => {
            if (e.button !== 0 || e.target !== e.currentTarget) return;
            e.preventDefault();
            const p = pointInBody(e.clientX, e.clientY);
            addContainer(p.x, p.y);
          }}
          onDragOver={(e) => {
            if (!readOnly && imageFiles(e.dataTransfer).length === 0 && e.dataTransfer.types.includes("Files")) e.preventDefault();
          }}
          onDrop={(e) => {
            if (readOnly || e.target !== e.currentTarget) return;
            const files = imageFiles(e.dataTransfer);
            if (!files.length) return;
            e.preventDefault();
            const p = pointInBody(e.clientX, e.clientY);
            void (async () => {
              try {
                const imgs: ImportedImage[] = [];
                for (const f of files) imgs.push(await ws.api.importImage(notebookId, new Uint8Array(await f.arrayBuffer())));
                addContainer(p.x, p.y, { images: imgs });
              } catch (err) {
                ws.fail(err);
              }
            })();
          }}
        >
          {state.kind === "loading" && <p className="page-hint">Loading…</p>}
          {state.kind === "error" && (
            <div className="page-error" role="alert">
              <p>{state.message}</p>
              <button onClick={() => void load()}>Try again</button>
            </div>
          )}
          {state.kind === "ready" && state.containers.length === 0 && !readOnly && (
            <p className="page-hint">Click anywhere to start typing, or paste text and pictures.</p>
          )}
          {state.kind === "ready" &&
            state.containers.map((c) => (
              <ContainerEditor
                key={c.id}
                ref={(h) => {
                  if (h) handles.current.set(c.id, h);
                }}
                container={c}
                autoFocus={c.id === autoFocusId}
                initialHtml={pending[c.id]?.html}
                initialImages={pending[c.id]?.images}
                onRemoved={onContainerRemoved}
                onSaved={(id, rev, content) =>
                  setState((s) =>
                    s.kind === "ready" ? { ...s, containers: s.containers.map((x) => (x.id === id ? { ...x, rev, content, recovered: null } : x)) } : s,
                  )
                }
                onBringToFront={(id) => {
                  const cur = state.containers.find((x) => x.id === id)?.z ?? 0;
                  return cur >= topZ.current ? cur : ++topZ.current;
                }}
              />
            ))}
        </div>
      </div>
    </main>
  );
}

function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] ?? c);
}
