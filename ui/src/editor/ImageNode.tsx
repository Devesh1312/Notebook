// Image node: references a blob inside the .note file by SHA-256 hash.
// The document never stores a URL — the src is derived at render time, so a
// tampered document cannot point the webview at a remote or local resource.

import { mergeAttributes, Node } from "@tiptap/core";
import { NodeViewWrapper, ReactNodeViewRenderer, type ReactNodeViewProps } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import { clampImageWidth, IMAGE_WIDTH_EVENT } from "../lib/imageSize";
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
    return ReactNodeViewRenderer(ImageView, {
      // The resize handle owns its pointer events: without this, pressing it starts
      // ProseMirror's drag of the whole (draggable) image instead of a resize.
      stopEvent: ({ event }) => event.target instanceof Element && event.target.closest(".note-image-handle") !== null,
    });
  },
});

function ImageView({ node, updateAttributes, selected, extension, editor }: ReactNodeViewProps) {
  const notebookId = (extension.options as ImageOptions).notebookId;
  const { hash, width, alt, rotate } = node.attrs as { hash: string; width: number | null; alt: string | null; rotate: number | null };
  const [failed, setFailed] = useState(false);
  const [dragWidth, setDragWidth] = useState<number | null>(null);
  const img = useRef<HTMLImageElement>(null);
  const shown = dragWidth ?? width;

  /** Tells the block this image's new width, so it can grow instead of clipping it. */
  const announce = (w: number) => img.current?.dispatchEvent(new CustomEvent(IMAGE_WIDTH_EVENT, { bubbles: true, detail: { width: w } }));

  // A width set elsewhere (ribbon Size box, Smaller/Larger) also widens the block.
  // Not on first render: opening a page must not resize (and re-save) its blocks.
  const firstWidth = useRef(true);
  useEffect(() => {
    if (firstWidth.current) {
      firstWidth.current = false;
      return;
    }
    if (width) announce(width);
  }, [width]);

  const startResize = (e: React.PointerEvent) => {
    if (!editor.isEditable || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    // offsetWidth is in page px (unaffected by the canvas zoom), like the stored width.
    const startW = img.current?.offsetWidth || width || 300;
    const zoom = (img.current?.getBoundingClientRect().width ?? startW) / startW || 1;
    let latest = startW;
    const move = (ev: PointerEvent) => {
      latest = clampImageWidth(startW + (ev.clientX - startX) / zoom);
      setDragWidth(latest);
      announce(latest);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDragWidth(null);
      if (latest !== startW) updateAttributes({ width: latest });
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
      {editor.isEditable && !failed && (
        <span
          className="note-image-handle"
          title="Drag to resize"
          draggable={false}
          onPointerDown={startResize}
          onMouseDown={(e) => e.preventDefault()}
          onDragStart={(e) => e.preventDefault()}
          aria-hidden="true"
        />
      )}
    </NodeViewWrapper>
  );
}
