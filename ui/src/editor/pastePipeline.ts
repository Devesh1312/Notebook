// State machine #5 — paste pipeline.
//
//   idle ─read─▶ classifying ─images─▶ importing(k/n) ─imported─▶ inserting ─inserted─▶ done
//                            ─html/text/url─▶ inserting ───────────────────▶ done
//   importing ─rejected(reason)─▶ rejected      importing ─failed─▶ failed
//   any active ─cancel─▶ cancelled
//
// `runImagePaste` drives the machine for image payloads (text/HTML go through
// the editor's own schema-based paste after DOMPurify).

export type PasteKind = "images" | "html" | "text" | "url" | "empty";

export type PasteState =
  | { kind: "idle" }
  | { kind: "classifying" }
  | { kind: "importing"; done: number; total: number }
  | { kind: "inserting"; payload: PasteKind }
  | { kind: "done" }
  | { kind: "rejected"; reason: string }
  | { kind: "failed"; message: string }
  | { kind: "cancelled" };

export type PasteEvent =
  | { type: "read" }
  | { type: "classified"; payload: PasteKind; count?: number }
  | { type: "imported" }
  | { type: "rejected"; reason: string }
  | { type: "failed"; message: string }
  | { type: "inserted" }
  | { type: "cancel" }
  | { type: "reset" };

export function pasteReducer(s: PasteState, e: PasteEvent): PasteState {
  if (e.type === "reset") return { kind: "idle" };
  if (e.type === "cancel") return s.kind === "classifying" || s.kind === "importing" ? { kind: "cancelled" } : s;
  switch (s.kind) {
    case "idle":
    case "done":
    case "rejected":
    case "failed":
    case "cancelled":
      return e.type === "read" ? { kind: "classifying" } : s;
    case "classifying":
      if (e.type !== "classified") return s;
      if (e.payload === "empty") return { kind: "done" };
      return e.payload === "images" ? { kind: "importing", done: 0, total: e.count ?? 1 } : { kind: "inserting", payload: e.payload };
    case "importing":
      if (e.type === "imported")
        return s.done + 1 >= s.total ? { kind: "inserting", payload: "images" } : { kind: "importing", done: s.done + 1, total: s.total };
      if (e.type === "rejected") return { kind: "rejected", reason: e.reason };
      if (e.type === "failed") return { kind: "failed", message: e.message };
      return s;
    case "inserting":
      return e.type === "inserted" ? { kind: "done" } : e.type === "failed" ? { kind: "failed", message: e.message } : s;
  }
}

export interface ImportedImage {
  hash: string;
  width: number;
  height: number;
}

export interface ImagePasteDeps {
  read: (f: Blob) => Promise<Uint8Array>;
  importImage: (bytes: Uint8Array) => Promise<ImportedImage>;
  insert: (images: ImportedImage[]) => void;
  onState: (s: PasteState) => void;
  isCancelled?: () => boolean;
}

/** Import image blobs one by one (progress reported), then insert them together. */
export async function runImagePaste(blobs: Blob[], deps: ImagePasteDeps): Promise<PasteState> {
  let s = { kind: "idle" } as PasteState;
  const step = (e: PasteEvent) => {
    s = pasteReducer(s, e);
    deps.onState(s);
  };
  step({ type: "read" });
  step({ type: "classified", payload: blobs.length ? "images" : "empty", count: blobs.length });
  const imported: ImportedImage[] = [];
  for (const b of blobs) {
    if (deps.isCancelled?.()) {
      step({ type: "cancel" });
      return s;
    }
    try {
      imported.push(await deps.importImage(await deps.read(b)));
      step({ type: "imported" });
    } catch (e) {
      const msg = (e as { message?: string }).message ?? String(e);
      const code = (e as { code?: string }).code;
      step(code === "invalid" ? { type: "rejected", reason: msg } : { type: "failed", message: msg });
      return s;
    }
  }
  if ((s as PasteState).kind === "inserting") {
    try {
      deps.insert(imported);
      step({ type: "inserted" });
    } catch (e) {
      step({ type: "failed", message: String(e) });
    }
  }
  return s;
}
