// Paste pipeline helpers (machine #5 lives in editor/pastePipeline.ts).
//
// Layer 1 of 3 against hostile clipboard HTML: DOMPurify here, then the
// editor schema (only known nodes/marks survive), then the Rust sanitiser on save.

import DOMPurify from "dompurify";

const ALLOWED_TAGS = [
  "p", "br", "b", "strong", "i", "em", "u", "s", "strike", "del", "sub", "sup", "code", "pre", "blockquote",
  "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "table", "thead", "tbody", "tr", "td", "th",
  "a", "span", "div", "hr", "mark", "font", "label", "input",
];
const ALLOWED_ATTR = ["href", "colspan", "rowspan", "style", "data-type", "data-checked", "type", "checked", "start", "color", "face"];

/** Remove scripts, event handlers, remote resources and unsafe URLs from clipboard HTML. */
export function sanitizeClipboardHtml(html: string): string {
  const clean = DOMPurify.sanitize(html, {
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    ALLOWED_URI_REGEXP: /^(?:https?:|mailto:|note:\/\/page\/)/i,
    // Offline app: remote <img> are never fetched (dropped by ALLOWED_TAGS);
    // inline data: images are handled separately as files.
    FORBID_TAGS: ["style", "script", "iframe", "object", "embed", "svg", "math", "img", "video", "audio", "link", "meta", "base", "form"],
    KEEP_CONTENT: true,
  });
  return typeof clean === "string" ? clean : String(clean);
}

export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp"];

/** Image files on a DataTransfer (clipboard or drag & drop). SVG is deliberately excluded. */
export function imageFiles(dt: DataTransfer | null): File[] {
  if (!dt) return [];
  const files: File[] = [];
  for (const f of Array.from(dt.files)) if (IMAGE_TYPES.includes(f.type)) files.push(f);
  if (files.length === 0) {
    for (const item of Array.from(dt.items ?? [])) {
      if (item.kind === "file" && IMAGE_TYPES.includes(item.type)) {
        const f = item.getAsFile();
        if (f) files.push(f);
      }
    }
  }
  return files;
}

/** `data:image/...;base64,` URIs inside clipboard HTML (e.g. from Word / screenshots in web apps). */
export function dataImagesIn(html: string, max = 20): Uint8Array[] {
  const out: Uint8Array[] = [];
  const re = /src\s*=\s*["']data:image\/(png|jpeg|gif|webp|bmp);base64,([A-Za-z0-9+/=\s]+)["']/gi;
  for (let m = re.exec(html); m && out.length < max; m = re.exec(html)) {
    try {
      const bin = atob((m[2] ?? "").replace(/\s+/g, ""));
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      out.push(bytes);
    } catch {
      // malformed base64: skip
    }
  }
  return out;
}

/** True if the plain text is a single URL (paste becomes a link). */
export function singleUrl(text: string): string | null {
  const t = text.trim();
  return /^(https?:\/\/|mailto:)\S+$/i.test(t) && t.length <= 4096 ? t : null;
}
