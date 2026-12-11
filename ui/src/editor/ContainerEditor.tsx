// A free-positioned block on the page canvas (OneNote "outline").

import type { JSONContent } from "@tiptap/core";
import { CellSelection } from "@tiptap/pm/tables";
import { EditorContent, useEditor } from "@tiptap/react";
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import type { ContainerDto } from "../api/types";
import { blockWidthFor, IMAGE_WIDTH_EVENT } from "../lib/imageSize";
import { classifyHref } from "../lib/links";
import { dataImagesIn, imageFiles, sanitizeClipboardHtml, singleUrl } from "../lib/paste";
import { Icon } from "../components/Icon";
import { useOverlays, type MenuItem } from "../ui/overlays";
import { useStableTagLookup, useWs } from "../state/workspace";
import { buildExtensions } from "./extensions";
import { runImagePaste, type ImportedImage, type PasteState } from "./pastePipeline";
import { tableMenuItems } from "./tableCommands";
import { useAutosave, type SaveOutcome } from "./useAutosave";

export interface ContainerHandle {
  flush: () => Promise<void>;
  focusEnd: () => void;
  insertImages: (imgs: ImportedImage[]) => void;
}

interface Props {
  container: ContainerDto;
  autoFocus: boolean;
  /** HTML to insert right after mount (paste onto an empty canvas area). */
  initialHtml?: string | undefined;
  initialImages?: ImportedImage[] | undefined;
  onRemoved: (id: string, wasSaved: boolean) => void;
  /// Keeps the page's copy fresh so a remount never starts from stale content/revision.
  onSaved: (id: string, rev: number, content: string) => void;
  onBringToFront: (id: string) => number;
}

const EMPTY: JSONContent = { type: "doc", content: [{ type: "paragraph" }] };

function parseContent(raw: string): JSONContent {
  if (!raw) return EMPTY;
  try {
    const v = JSON.parse(raw) as JSONContent;
    return v && v.type === "doc" ? v : EMPTY;
  } catch {
    return EMPTY;
  }
}

const STATUS_LABEL = { saved: "", saving: "Saving…", retrying: "Retrying save…", notSaved: "Not saved", conflict: "Changed elsewhere" } as const;

export const ContainerEditor = forwardRef<ContainerHandle, Props>(function ContainerEditor(
  { container, autoFocus, initialHtml, initialImages, onRemoved, onSaved, onBringToFront },
  ref,
) {
  const ws = useWs();
  const { toasts, menus, dialogs } = useOverlays();
  const notebookId = ws.notebookId ?? "";
  const tagLookup = useStableTagLookup();
  const [geom, setGeom] = useState({ x: container.x, y: container.y, width: container.width, z: container.z });
  const geomRef = useRef(geom);
  geomRef.current = geom;
  const rev = useRef(container.rev);
  const json = useRef<JSONContent>(parseContent(container.recovered ?? container.content));
  const removed = useRef(false);
  // Content that failed the schema check: shown read-only and never saved over (no data loss).
  const damaged = useRef(false);
  const [isDamaged, setDamaged] = useState(false);
  const readOnly = ws.readOnly;

  const input = () => ({
    id: container.id,
    pageId: container.pageId,
    ...geomRef.current,
    content: JSON.stringify(json.current),
    expectedRev: rev.current > 0 ? rev.current : null,
  });

  const autosave = useAutosave({
    save: async (): Promise<SaveOutcome> => {
      if (removed.current || readOnly || damaged.current) return "ok";
      try {
        const r = await ws.api.saveContainer(notebookId, input());
        rev.current = r.rev;
        onSaved(container.id, r.rev, r.content);
        ws.actions.contentChanged();
        return "ok";
      } catch (e) {
        const code = (e as { code?: string }).code;
        ws.api.log("warn", `container save failed: ${code ?? "unknown"}`);
        return code === "conflict" ? "conflict" : "failed";
      }
    },
    journal: () => {
      if (!removed.current && !readOnly && !damaged.current) void ws.api.journalWrite(input()).catch(() => undefined);
    },
    log: (m) => ws.api.log("debug", m),
  });

  const extensions = useMemo(() => buildExtensions({ notebookId, tagLookup }), [notebookId, tagLookup]);

  const importBlobs = async (blobs: Blob[], insert: (imgs: ImportedImage[]) => void) => {
    let toastId: number | null = null;
    const onState = (s: PasteState) => {
      if (s.kind === "importing" && (s.total > 1 || blobs.some((b) => b.size > 4_000_000))) {
        const msg = `Adding image ${s.done + 1} of ${s.total}…`;
        if (toastId === null) toastId = toasts.show(msg, { kind: "progress" });
        else toasts.update(toastId, msg);
      }
      if (s.kind === "rejected" || s.kind === "failed") {
        const msg = s.kind === "rejected" ? s.reason : `Image could not be added: ${s.message}`;
        if (toastId !== null) toasts.update(toastId, msg, "error");
        else toasts.show(msg, { kind: "error" });
      }
      if (s.kind === "done" && toastId !== null) toasts.dismiss(toastId);
    };
    await runImagePaste(blobs, {
      read: async (b) => new Uint8Array(await b.arrayBuffer()),
      importImage: (bytes) => ws.api.importImage(notebookId, bytes),
      insert,
      onState,
    });
  };

  const editor = useEditor(
    {
      extensions,
      content: json.current,
      editable: !readOnly,
      enableContentCheck: true,
      onContentError: ({ disableCollaboration }) => {
        disableCollaboration();
        damaged.current = true;
        setDamaged(true);
        ws.api.log("warn", "container content failed schema check; block locked read-only");
      },
      onUpdate: ({ editor: e }) => {
        if (damaged.current) return;
        json.current = e.getJSON();
        autosave.edited();
      },
      onFocus: ({ editor: e }) => {
        ws.setActiveEditor(e);
        const z = onBringToFront(container.id);
        if (z !== geomRef.current.z) setGeom((g) => ({ ...g, z }));
      },
      onBlur: ({ editor: e }) => {
        const hasImages = JSON.stringify(e.getJSON()).includes('"image"');
        if (e.isEmpty && !hasImages && !readOnly && !damaged.current) {
          // OneNote behaviour: an emptied container disappears (never saved as empty).
          removed.current = true;
          onRemoved(container.id, rev.current > 0);
          return;
        }
        void autosave.flush();
      },
      editorProps: {
        attributes: { class: "note-text", spellcheck: "true" },
        transformPastedHTML: sanitizeClipboardHtml,
        handlePaste: (view, event) => {
          if (readOnly) return true;
          const dt = event.clipboardData;
          const files = imageFiles(dt);
          if (files.length) {
            void importBlobs(files, (imgs) => insertImagesAt(view.state.selection.from, imgs));
            return true;
          }
          const html = dt?.getData("text/html") ?? "";
          const inline = dataImagesIn(html);
          if (inline.length) {
            // Paste the text part normally, then add the inline images after it.
            const blobs = inline.map((b) => new Blob([b.slice().buffer]));
            setTimeout(() => void importBlobs(blobs, (imgs) => insertImagesAt(view.state.selection.to, imgs)), 0);
            return false;
          }
          const text = dt?.getData("text/plain") ?? "";
          const url = !html ? singleUrl(text) : null;
          if (url && view.state.selection.empty) {
            editorRef.current?.chain().focus().insertContent({ type: "text", text: url, marks: [{ type: "link", attrs: { href: url } }] }).insertContent(" ").run();
            return true;
          }
          return false;
        },
        handleDrop: (view, event, _slice, moved) => {
          if (moved || readOnly) return false;
          const files = imageFiles(event.dataTransfer);
          if (!files.length) return false;
          event.preventDefault();
          const pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos ?? view.state.selection.from;
          void importBlobs(files, (imgs) => insertImagesAt(pos, imgs));
          return true;
        },
        handleClick: (_view, _pos, event) => {
          const a = (event.target as HTMLElement | null)?.closest("a");
          if (!a) return false;
          if (!(event.ctrlKey || event.metaKey) && !readOnly) return false;
          event.preventDefault();
          const link = classifyHref(a.getAttribute("href"));
          if (link.kind === "web") void ws.api.openUrl(link.url).catch(ws.fail);
          else if (link.kind === "page") void ws.actions.openPageLink(link.pageId);
          else toasts.show("This link type can't be opened.", { kind: "error" });
          return true;
        },
      },
    },
    [extensions],
  );

  const editorRef = useRef(editor);
  editorRef.current = editor;

  // An image made wider than this block (resize handle or ribbon Size) grows the
  // block to fit it, rather than the image being capped at the block's width.
  const blockRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = blockRef.current;
    if (!el || readOnly) return;
    const onImageWidth = (e: Event) => {
      const w = (e as CustomEvent<{ width?: unknown }>).detail.width;
      const text = editorRef.current?.view.dom;
      if (typeof w !== "number" || !text) return;
      const next = blockWidthFor(w, geomRef.current.width, text.clientWidth);
      if (next === null) return;
      setGeom((g) => ({ ...g, width: next }));
      autosave.edited();
    };
    el.addEventListener(IMAGE_WIDTH_EVENT, onImageWidth);
    return () => el.removeEventListener(IMAGE_WIDTH_EVENT, onImageWidth);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readOnly]);

  const insertImagesAt = (pos: number, imgs: ImportedImage[]) => {
    // Read the live editor: editorProps closures are created on the first render.
    const editor = editorRef.current;
    if (!editor) return;
    const max = Math.max(120, geomRef.current.width - 24);
    editor
      .chain()
      .focus()
      .insertContentAt(
        Math.min(pos, editor.state.doc.content.size),
        imgs.flatMap((i) => [{ type: "image", attrs: { hash: i.hash, width: Math.min(i.width, max) } }, { type: "paragraph" }]),
      )
      .run();
  };

  // Initial paste payload / recovered content / autofocus.
  useEffect(() => {
    if (!editor) return;
    if (initialHtml) editor.commands.insertContent(sanitizeClipboardHtml(initialHtml));
    if (initialImages?.length) insertImagesAt(0, initialImages);
    if (container.recovered) {
      autosave.edited();
      toasts.show("Recovered unsaved changes from the last session.");
    }
    if (autoFocus) editor.commands.focus("end");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor]);

  useEffect(() => {
    editor?.setEditable(!readOnly && !isDamaged);
  }, [editor, readOnly, isDamaged]);

  // Flush on unmount (page switch) and when the app asks (shutdown).
  const { registerFlusher, setActiveEditor } = ws;
  useEffect(() => registerFlusher(autosave.flush), [registerFlusher, autosave.flush]);
  useEffect(
    () => () => {
      if (!removed.current) void autosave.flush();
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );
  // Only clear the ribbon target if it is *this* editor (another container may already be active).
  useEffect(
    () => () => {
      const mine = editorRef.current;
      setActiveEditor((cur) => (cur === mine ? null : cur));
    },
    [setActiveEditor],
  );

  useImperativeHandle(ref, () => ({
    flush: autosave.flush,
    focusEnd: () => editor?.commands.focus("end"),
    insertImages: (imgs) => insertImagesAt(editor?.state.selection.from ?? 0, imgs),
  }));

  // ── move & resize ──
  const drag = (mode: "move" | "resize") => (e: React.PointerEvent) => {
    if (readOnly || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const start = { x: e.clientX, y: e.clientY, g: geomRef.current };
    const zoom = ws.zoom || 1;
    const move = (ev: PointerEvent) => {
      const dx = (ev.clientX - start.x) / zoom;
      const dy = (ev.clientY - start.y) / zoom;
      setGeom(
        mode === "move"
          ? { ...start.g, x: Math.max(0, Math.round(start.g.x + dx)), y: Math.max(0, Math.round(start.g.y + dy)) }
          : { ...start.g, width: Math.max(120, Math.min(4000, Math.round(start.g.width + dx))) },
      );
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      autosave.edited();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  // Deletes the whole block (all its text, tables and images). Permanent, so confirm.
  const deleteBlock = async () => {
    if (readOnly || removed.current) return;
    const ok = await dialogs.confirm("Delete block", "Delete this whole block and everything in it? This cannot be undone.", { okLabel: "Delete", danger: true });
    if (!ok || removed.current) return;
    removed.current = true;
    onRemoved(container.id, rev.current > 0);
  };
  const blockMenu = (): MenuItem[] => [{ label: "Delete block", danger: true, run: () => void deleteBlock() }];

  // Right-click: inside a table → table actions + delete block; on the block's bar,
  // border or padding → delete block. On text the browser's own menu (spelling
  // suggestions) is kept.
  const onContextMenu = (e: React.MouseEvent) => {
    if (!editor || readOnly) return;
    const target = e.target as HTMLElement;
    const cell = target.closest("td, th");
    if (cell && editor.view.dom.contains(cell)) {
      if (!editor.isEditable) return;
      // Act on the clicked cell, unless it is part of a multi-cell selection (merge).
      if (!(editor.state.selection instanceof CellSelection)) {
        const hit = editor.view.posAtCoords({ left: e.clientX, top: e.clientY });
        if (hit) editor.chain().focus().setTextSelection(hit.pos).run();
      }
      menus.open(e, [...tableMenuItems(editor), { separator: true, label: "" }, ...blockMenu()]);
      return;
    }
    if (!editor.view.dom.contains(target)) menus.open(e, blockMenu());
  };

  const resolveConflict = async () => {
    try {
      const fresh = await ws.api.loadPage(notebookId, container.pageId);
      rev.current = fresh.containers.find((c) => c.id === container.id)?.rev ?? 0;
      autosave.resolveConflict();
    } catch (e) {
      ws.fail(e);
    }
  };

  return (
    <div
      className="note-container"
      style={{ left: geom.x, top: geom.y, width: geom.width, zIndex: geom.z }}
      ref={blockRef}
      data-container={container.id}
      onMouseDown={(e) => e.stopPropagation()}
      onContextMenu={onContextMenu}
    >
      {!readOnly && <div className="note-container-bar" onPointerDown={drag("move")} title="Drag to move (right-click for more)" />}
      {!readOnly && (
        <button
          className="note-container-delete"
          title="Delete block"
          aria-label="Delete block"
          onPointerDown={(e) => e.stopPropagation()}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => void deleteBlock()}
        >
          <Icon name="trash" size={12} />
        </button>
      )}
      {isDamaged && (
        <div className="save-badge save-notSaved" role="alert">
          This block could not be displayed safely and is locked to protect it.
        </div>
      )}
      <EditorContent editor={editor} />
      {!readOnly && <div className="note-container-resize" onPointerDown={drag("resize")} title="Drag to resize" />}
      {autosave.status !== "saved" && autosave.status !== "saving" && (
        <div className={`save-badge save-${autosave.status}`} role="status">
          {STATUS_LABEL[autosave.status]}
          {autosave.status === "notSaved" && <button onClick={() => void autosave.flush()}>Retry</button>}
          {autosave.status === "conflict" && <button onClick={() => void resolveConflict()}>Keep mine</button>}
        </div>
      )}
    </div>
  );
});
