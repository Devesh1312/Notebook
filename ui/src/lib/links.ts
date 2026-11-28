// Link and asset URL helpers (security-relevant: keep in sync with
// notebook_app::content::is_safe_href).

export type LinkKind = { kind: "web"; url: string } | { kind: "page"; pageId: string } | { kind: "blocked" };

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function classifyHref(href: string | null | undefined): LinkKind {
  const h = (href ?? "").trim();
  // eslint-disable-next-line no-control-regex
  if (!h || h.length > 4096 || /[\u0000-\u001f\u007f]/.test(h)) return { kind: "blocked" };
  const lower = h.toLowerCase();
  if (lower.startsWith("note://page/")) {
    const id = h.slice("note://page/".length);
    return UUID.test(id) ? { kind: "page", pageId: id } : { kind: "blocked" };
  }
  if ((lower.startsWith("https://") || lower.startsWith("http://")) && h.length > 8) return { kind: "web", url: h };
  if (lower.startsWith("mailto:")) return { kind: "web", url: h };
  return { kind: "blocked" };
}

export function isAllowedHref(href: string): boolean {
  return classifyHref(href).kind !== "blocked";
}

/** Turn typed text into a link target: bare domains get https://. */
export function normaliseUrlInput(raw: string): string | null {
  const v = raw.trim();
  if (!v) return null;
  if (isAllowedHref(v)) return v;
  if (/^[\w-]+(\.[\w-]+)+([/?#].*)?$/.test(v)) return `https://${v}`;
  if (/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(v)) return `mailto:${v}`;
  return null;
}

export const pageLink = (pageId: string) => `note://page/${pageId}`;

const isWindows = typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);

/** URL of an image stored in a notebook (served by the `note-asset` protocol). */
export function assetUrl(notebookId: string, hash: string, maxDim?: number): string {
  const base = isWindows ? "http://note-asset.localhost" : "note-asset://localhost";
  const q = maxDim ? `?w=${Math.round(maxDim)}` : "";
  return `${base}/${encodeURIComponent(notebookId)}/${encodeURIComponent(hash)}${q}`;
}
