// Image node: references a blob inside the .note file by SHA-256 hash.
// The document never stores a URL — the src is derived at render time, so a
// tampered document cannot point the webview at a remote or local resource.

import { mergeAttributes, Node } from "@tiptap/core";
import { NodeViewWrapper, ReactNodeViewRenderer, type ReactNodeViewProps } from "@tiptap/react";
import { useRef, useState } from "react";
import { assetUrl } from "../lib/links";

export interface ImageOptions {
  notebookId: string;
}

const HASH = /^[0-9a-f]{64}$/;

export const NoteImage = Node.create<ImageOptions>({
  name: "image",
  group: "block",
  atom: true,
  draggable: true,
  selectable: true,

  addOptions() {
    return { notebookId: "" };
  },

  addAttributes() {
    return {
      hash: {
        default: null,
        parseHTML: (el) => {
          const h = el.getAttribute("data-hash");
          return h && HASH.test(h) ? h : null;
        },
        renderHTML: (a) => (a.hash ? { "data-hash": a.hash } : {}),
      },
      width: {
        default: null,
        parseHTML: (el) => Number(el.getAttribute("data-width")) || null,
        renderHTML: (a) => (a.width ? { "data-width": a.width } : {}),
      },
      alt: {
        default: null,
        parseHTML: (el) => el.getAttribute("alt"),
        renderHTML: (a) => (a.alt ? { alt: a.alt } : {}),
      },
      rotate: {
        default: null,
        parseHTML: (el) => Number(el.getAttribute("data-rotate")) || null,
        renderHTML: (a) => (a.rotate ? { "data-rotate": a.rotate } : {}),
      },
    };
  },

  parseHTML() {
    // Only our own images (copied between pages) — never external <img src>.
    return [{ tag: "img[data-hash]" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["img", mergeAttributes(HTMLAttributes)];
  },

  addNodeView() {
    return ReactNodeViewRenderer(ImageView);
  },
});

function ImageView({ node, updateAttributes, selected, extension, editor }: ReactNodeViewProps) {
  const notebookId = (extension.options as ImageOptions).notebookId;
  const { hash, width, alt, rotate } = node.attrs as { hash: string; width: number | null; alt: string | null; rotate: number | null };
  const [failed, setFailed] = useState(false);
  const [dragWidth, setDragWidth] = useState<number | null>(null);
  const img = useRef<HTMLImageElement>(null);
  const shown = dragWidth ?? width;

  const startResize = (e: React.PointerEvent) => {
    if (!editor.isEditable) return;
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const startW = img.current?.getBoundingClientRect().width ?? width ?? 300;
    let latest = startW;
    const move = (ev: PointerEvent) => {
      latest = Math.max(32, Math.min(4000, Math.round(startW + ev.clientX - startX)));
      setDragWidth(latest);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDragWidth(null);
      updateAttributes({ width: latest });
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  return (
    <NodeViewWrapper className={`note-image${selected ? " is-selected" : ""}`} data-drag-handle="">
      {failed ? (
        <div className="note-image-missing" role="img" aria-label={alt ?? "Missing image"}>
          Image unavailable
        </div>
      ) : (
        <img
          ref={img}
          src={assetUrl(notebookId, hash, (shown ?? 2048) > 256 ? 2048 : 256)}
          alt={alt ?? ""}
          title={alt ?? undefined}
          draggable={false}
          style={{ width: shown ? `${shown}px` : undefined, transform: rotate ? `rotate(${rotate}deg)` : undefined }}
          onError={() => setFailed(true)}
        />
      )}
      {selected && editor.isEditable && <span className="note-image-handle" onPointerDown={startResize} aria-hidden="true" />}
    </NodeViewWrapper>
  );
}
