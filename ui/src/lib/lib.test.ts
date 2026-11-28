// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import type { Group, Page, Section } from "../api/types";
import { CommandStack } from "./commandStack";
import { assetUrl, classifyHref, normaliseUrlInput } from "./links";
import { dataImagesIn, sanitizeClipboardHtml, singleUrl } from "./paste";
import { flattenTree, neighbours, pageSubtree, sortPages, subtreeDepth } from "./tree";

const sec = (id: string, groupId: string | null = null): Section => ({ id, name: id, color: "#123456", groupId, deletedAt: null });
const grp = (id: string, parentId: string | null = null): Group => ({ id, name: id, parentId });
const pg = (id: string, level: number, parentPageId: string | null, title = id, createdAt = 0): Page => ({
  id, sectionId: "s", parentPageId, level, title, displayTitle: title, createdAt, modifiedAt: createdAt, deletedAt: null, rev: 0,
});

describe("tree", () => {
  it("flattens sections then groups depth-first, honouring collapse", () => {
    const t = flattenTree([grp("g1"), grp("g2", "g1")], [sec("a"), sec("b", "g1"), sec("c", "g2")]);
    expect(t.map((n) => `${n.kind}:${n.id}@${n.depth}`)).toEqual(["section:a@0", "group:g1@0", "section:b@1", "group:g2@1", "section:c@2"]);
    expect(t.find((n) => n.id === "c")?.ancestors).toEqual(["g1", "g2"]);
    expect(flattenTree([grp("g1")], [sec("b", "g1")], new Set(["g1"])).map((n) => n.id)).toEqual(["g1"]);
  });

  it("orphaned sections (unknown group) are shown at top level", () => {
    expect(flattenTree([], [sec("x", "missing")]).map((n) => n.depth)).toEqual([0]);
  });

  it("page subtree, depth, sorting and neighbours", () => {
    const pages = [pg("a", 0, null, "b-title", 1), pg("a1", 1, "a"), pg("a1x", 2, "a1"), pg("b", 0, null, "a-title", 2)];
    expect(pageSubtree(pages, "a")).toEqual(["a", "a1", "a1x"]);
    expect(subtreeDepth(pages, "a")).toBe(2);
    expect(sortPages(pages, "created")[0]?.id).toBe("b");
    expect(sortPages(pages, "title")[0]?.id).toBe("b");
    expect(neighbours(["a", "b", "c"], "c", "a", "before")).toEqual({ before: null, after: "a" });
    expect(neighbours(["a", "b", "c"], "a", "b", "after")).toEqual({ before: "b", after: "c" });
  });
});

describe("links (SEC)", () => {
  it("allows web, mail and page links only", () => {
    expect(classifyHref("https://example.com").kind).toBe("web");
    expect(classifyHref("mailto:a@b.c").kind).toBe("web");
    expect(classifyHref("note://page/01a220de-3b45-7564-bbe5-1d2206cbfe0d")).toEqual({ kind: "page", pageId: "01a220de-3b45-7564-bbe5-1d2206cbfe0d" });
    for (const bad of ["javascript:alert(1)", "JAVASCRIPT:x", "file:///c:/x", "data:text/html,x", "note://page/../x", "\\\\srv\\share", "http://", "https://a\nb"]) {
      expect(classifyHref(bad).kind, bad).toBe("blocked");
    }
  });

  it("normalises typed URLs", () => {
    expect(normaliseUrlInput("example.com/x")).toBe("https://example.com/x");
    expect(normaliseUrlInput("me@site.org")).toBe("mailto:me@site.org");
    expect(normaliseUrlInput("javascript:alert(1)")).toBeNull();
  });

  it("asset URLs encode their parts", () => {
    expect(assetUrl("nb/../x", "h", 2048)).toMatch(/nb%2F\.\.%2Fx\/h\?w=2048$/);
  });
});

describe("paste sanitising (SEC / PASTE)", () => {
  it("strips scripts, handlers, remote images and unsafe links", () => {
    const dirty =
      '<p onclick="alert(1)">Hi<script>alert(2)</script><img src="https://tracker/x.png" onerror="alert(3)">' +
      '<a href="javascript:alert(4)">x</a><a href="https://ok.example">ok</a><iframe src="https://evil"></iframe></p>';
    const clean = sanitizeClipboardHtml(dirty);
    expect(clean).not.toMatch(/script|onclick|onerror|iframe|tracker|javascript/i);
    expect(clean).toContain('href="https://ok.example"');
    expect(clean).toContain("Hi");
  });

  it("extracts inline data: images and detects single URLs", () => {
    const png = btoa("\x89PNG\r\n\x1a\nxyz");
    expect(dataImagesIn(`<img src="data:image/png;base64,${png}">`)[0]?.[0]).toBe(0x89);
    expect(dataImagesIn('<img src="data:image/svg+xml;base64,PHN2Zz4=">')).toEqual([]);
    expect(singleUrl("  https://example.com/a?b=c ")).toBe("https://example.com/a?b=c");
    expect(singleUrl("see https://example.com")).toBeNull();
  });
});

describe("SM-UNDO (machine #9, structural)", () => {
  it("undoes in LIFO order, bounded, and ignores re-entry", async () => {
    const log: string[] = [];
    const s = new CommandStack(2);
    s.push({ label: "a", undo: async () => void log.push("a") });
    s.push({ label: "b", undo: async () => void log.push("b") });
    s.push({ label: "c", undo: async () => void log.push("c") });
    expect(s.size).toBe(2);
    const [r1, r2] = await Promise.all([s.undo(), s.undo()]);
    expect([r1, r2]).toEqual(["c", null]);
    expect(await s.undo()).toBe("b");
    expect(await s.undo()).toBeNull();
    expect(log).toEqual(["c", "b"]);
  });

  it("a failing undo is dropped, not retried forever", async () => {
    const s = new CommandStack();
    s.push({ label: "x", undo: () => Promise.reject(new Error("gone")) });
    await expect(s.undo()).rejects.toThrow("gone");
    expect(s.size).toBe(0);
  });
});
