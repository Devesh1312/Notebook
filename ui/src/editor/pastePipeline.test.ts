import { describe, expect, it } from "vitest";
import { pasteReducer, runImagePaste, type PasteEvent, type PasteState } from "./pastePipeline";

const blob = () => new Blob([new Uint8Array([1, 2, 3])]);
const read = async () => new Uint8Array([1]);

describe("SM-PASTE (machine #5)", () => {
  it("imports images with progress, then inserts all at once", async () => {
    const states: string[] = [];
    let inserted = 0;
    const end = await runImagePaste([blob(), blob()], {
      read,
      importImage: async () => ({ hash: "h", width: 10, height: 10 }),
      insert: (imgs) => void (inserted = imgs.length),
      onState: (s) => states.push(s.kind === "importing" ? `importing ${s.done}/${s.total}` : s.kind),
    });
    expect(end.kind).toBe("done");
    expect(inserted).toBe(2);
    expect(states).toEqual(["classifying", "importing 0/2", "importing 1/2", "inserting", "done"]);
  });

  it("unsupported images are rejected with the backend's reason; nothing inserted", async () => {
    let inserted = false;
    const end = await runImagePaste([blob()], {
      read,
      importImage: () => Promise.reject({ code: "invalid", message: "Unsupported image type." }),
      insert: () => void (inserted = true),
      onState: () => undefined,
    });
    expect(end).toEqual({ kind: "rejected", reason: "Unsupported image type." });
    expect(inserted).toBe(false);
  });

  it("I/O failures are reported as failed; cancellation stops the import", async () => {
    const failed = await runImagePaste([blob()], {
      read,
      importImage: () => Promise.reject({ code: "io", message: "disk full" }),
      insert: () => undefined,
      onState: () => undefined,
    });
    expect(failed).toEqual({ kind: "failed", message: "disk full" });
    const cancelled = await runImagePaste([blob(), blob()], {
      read,
      importImage: async () => ({ hash: "h", width: 1, height: 1 }),
      insert: () => undefined,
      onState: () => undefined,
      isCancelled: () => true,
    });
    expect(cancelled.kind).toBe("cancelled");
  });

  it("every (state × event) pair is handled without throwing", () => {
    const states: PasteState[] = [
      { kind: "idle" }, { kind: "classifying" }, { kind: "importing", done: 0, total: 2 }, { kind: "inserting", payload: "html" },
      { kind: "done" }, { kind: "rejected", reason: "r" }, { kind: "failed", message: "m" }, { kind: "cancelled" },
    ];
    const events: PasteEvent[] = [
      { type: "read" }, { type: "classified", payload: "text" }, { type: "classified", payload: "empty" }, { type: "imported" },
      { type: "rejected", reason: "x" }, { type: "failed", message: "x" }, { type: "inserted" }, { type: "cancel" }, { type: "reset" },
    ];
    for (const s of states) for (const e of events) expect(() => pasteReducer(s, e)).not.toThrow();
    expect(pasteReducer({ kind: "inserting", payload: "html" }, { type: "cancel" }).kind).toBe("inserting");
  });
});
