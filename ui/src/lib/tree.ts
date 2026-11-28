// Pure helpers for the notebook navigation tree and page list.

import type { Group, Page, Section } from "../api/types";

export interface TreeNode {
  kind: "group" | "section";
  id: string;
  name: string;
  depth: number;
  color?: string;
  parentGroup: string | null;
  /** Group ids from root to the parent (for cycle checks). */
  ancestors: string[];
}

/** Depth-first, display-ordered flattening: top-level sections, then groups with their contents. */
export function flattenTree(groups: Group[], sections: Section[], collapsed: ReadonlySet<string> = new Set()): TreeNode[] {
  const out: TreeNode[] = [];
  const known = new Set(groups.map((g) => g.id));
  const walk = (parent: string | null, depth: number, ancestors: string[]) => {
    for (const s of sections.filter((s) => (s.groupId && known.has(s.groupId) ? s.groupId : null) === parent)) {
      out.push({ kind: "section", id: s.id, name: s.name, depth, color: s.color, parentGroup: parent, ancestors });
    }
    for (const g of groups.filter((g) => (g.parentId && known.has(g.parentId) ? g.parentId : null) === parent)) {
      if (ancestors.includes(g.id)) continue; // defensive: corrupt cycles
      out.push({ kind: "group", id: g.id, name: g.name, depth, parentGroup: parent, ancestors });
      if (!collapsed.has(g.id)) walk(g.id, depth + 1, [...ancestors, g.id]);
    }
  };
  walk(null, 0, []);
  return out;
}

/** `root` plus all its descendants (pages are in display order). */
export function pageSubtree(pages: Page[], rootId: string): string[] {
  const ids = [rootId];
  for (let i = 0; i < ids.length; i++) {
    for (const p of pages) if (p.parentPageId === ids[i]) ids.push(p.id);
  }
  return ids;
}

export function subtreeDepth(pages: Page[], rootId: string): number {
  const root = pages.find((p) => p.id === rootId);
  if (!root) return 0;
  const ids = new Set(pageSubtree(pages, rootId));
  return Math.max(0, ...pages.filter((p) => ids.has(p.id)).map((p) => p.level - root.level));
}

export type PageSort = "custom" | "title" | "created" | "modified";

/** View-only sorting (custom = stored order). Sorting by anything else flattens the hierarchy. */
export function sortPages(pages: Page[], sort: PageSort): Page[] {
  if (sort === "custom") return pages;
  const copy = [...pages];
  const cmp: Record<Exclude<PageSort, "custom">, (a: Page, b: Page) => number> = {
    title: (a, b) => a.displayTitle.localeCompare(b.displayTitle, undefined, { sensitivity: "base", numeric: true }),
    created: (a, b) => b.createdAt - a.createdAt,
    modified: (a, b) => b.modifiedAt - a.modifiedAt,
  };
  return copy.sort(cmp[sort]);
}

/** Neighbours of the item that would sit at `index` in `ids` after removing `moving`. */
export function neighbours(ids: string[], moving: string, targetId: string, position: "before" | "after") {
  const rest = ids.filter((i) => i !== moving);
  const t = rest.indexOf(targetId);
  const at = position === "before" ? t : t + 1;
  return { before: rest[at - 1] ?? null, after: rest[at] ?? null };
}
