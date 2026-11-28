// In-memory NotebookApi for UI tests (same contract as the Tauri backend).

import type { NotebookApi } from "../api/client";
import type { AppStateDto, ContainerDto, Page, SaveContainerIn, Section, TagDef, ThemeDto } from "../api/types";

export function fakeApi(): NotebookApi & { calls: string[]; theme: ThemeDto; containers: Map<string, ContainerDto> } {
  const nb = { id: "nb1", name: "My Notebook", path: "C:\\Docs\\Notebook\\My Notebook.note", readOnly: false };
  const sections: Section[] = [{ id: "s1", name: "Quick Notes", color: "#7B68EE", groupId: null, deletedAt: null }];
  let pages: Page[] = [{ id: "p1", sectionId: "s1", parentPageId: null, level: 0, title: "Welcome", displayTitle: "Welcome", createdAt: 0, modifiedAt: 0, deletedAt: null, rev: 0 }];
  const containers = new Map<string, ContainerDto>();
  const tags: TagDef[] = [{ id: "todo", name: "To Do", icon: "☐", color: "#3B3FB6" }];
  const calls: string[] = [];
  let n = 0;
  const id = () => `00000000-0000-4000-8000-${String(++n).padStart(12, "0")}`;
  const listeners: ((t: ThemeDto) => void)[] = [];
  const api = {
    calls,
    containers,
    theme: { mode: "system", effective: "light" } as ThemeDto,
    getAppState: async (): Promise<AppStateDto> => ({
      notebooks: [nb], active: nb.id, theme: api.theme, notices: [], recent: [nb.path],
      notebooksDir: "C:\\Docs\\Notebook", backupsDir: "C:\\Docs\\Notebook\\Backups", logsDir: "C:\\logs", version: "test",
    }),
    uiReady: async () => void calls.push("uiReady"),
    setThemeMode: async (mode: ThemeDto["mode"]) => {
      api.theme = { mode, effective: mode === "dark" ? "dark" : "light" };
      listeners.forEach((l) => l(api.theme));
      return api.theme;
    },
    onThemeChanged: async (cb: (t: ThemeDto) => void) => (listeners.push(cb), () => undefined),
    onNotebooksChanged: async () => () => undefined,
    onFlushRequested: async () => () => undefined,
    uiFlushed: async () => undefined,
    openUrl: async (url: string) => void calls.push(`openUrl:${url}`),
    openFolder: async () => undefined,
    log: () => undefined,
    createNotebook: async () => nb,
    openNotebookDialog: async () => null,
    openNotebookPath: async () => nb,
    closeNotebook: async () => undefined,
    renameNotebook: async () => undefined,
    getTree: async () => ({ groups: [], sections }),
    createSection: async (_nb: string, name: string) => {
      const s: Section = { id: id(), name, color: "#2E8B57", groupId: null, deletedAt: null };
      sections.push(s);
      return s;
    },
    renameSection: async (_nb: string, sid: string, name: string) => {
      const s = sections.find((x) => x.id === sid);
      if (s) s.name = name;
    },
    setSectionColor: async () => undefined,
    moveSection: async () => undefined,
    deleteSection: async () => undefined,
    createGroup: async (_nb: string, name: string) => ({ id: id(), name, parentId: null }),
    renameGroup: async () => undefined,
    moveGroup: async () => undefined,
    deleteGroup: async () => undefined,
    listPages: async (_nb: string, sid: string) => pages.filter((p) => p.sectionId === sid && !p.deletedAt),
    locatePage: async (pid: string) => ["nb1", pages.find((p) => p.id === pid)!] as [string, Page],
    createPage: async (_nb: string, sectionId: string, title: string) => {
      const p: Page = { id: id(), sectionId, parentPageId: null, level: 0, title, displayTitle: title || "Untitled page", createdAt: 1, modifiedAt: 1, deletedAt: null, rev: 0 };
      pages.push(p);
      calls.push("createPage");
      return p;
    },
    createSubpage: async (_nb: string, parentId: string, title: string) => {
      const parent = pages.find((p) => p.id === parentId)!;
      const p: Page = { ...parent, id: id(), parentPageId: parentId, level: parent.level + 1, title, displayTitle: title || "Untitled page" };
      pages.push(p);
      return p;
    },
    renamePage: async (_nb: string, pid: string, title: string, rev: number) => {
      pages = pages.map((p) => (p.id === pid ? { ...p, title, displayTitle: title || "Untitled page", rev: rev + 1 } : p));
      calls.push(`renamePage:${title}`);
      return rev + 1;
    },
    deletePage: async (_nb: string, pid: string) => {
      pages = pages.map((p) => (p.id === pid ? { ...p, deletedAt: 1 } : p));
      calls.push("deletePage");
    },
    movePage: async () => undefined,
    copyPage: async (_nb: string, pid: string) => pages.find((p) => p.id === pid)!,
    loadPage: async (_nb: string, pid: string) => ({ page: pages.find((p) => p.id === pid)!, containers: [...containers.values()].filter((c) => c.pageId === pid) }),
    saveContainer: async (_nb: string, input: SaveContainerIn) => {
      const rev = (containers.get(input.id)?.rev ?? 0) + 1;
      containers.set(input.id, { ...input, rev, recovered: null });
      calls.push("saveContainer");
      return { rev, content: input.content };
    },
    deleteContainer: async (_nb: string, cid: string) => void containers.delete(cid),
    journalWrite: async () => undefined,
    journalClear: async () => undefined,
    recycleBin: async () => ({ pages: pages.filter((p) => p.deletedAt), sections: [] }),
    restorePage: async (_nb: string, pid: string) => {
      pages = pages.map((p) => (p.id === pid ? { ...p, deletedAt: null } : p));
      calls.push("restorePage");
    },
    purgePage: async () => undefined,
    restoreSection: async () => undefined,
    purgeSection: async () => undefined,
    emptyRecycleBin: async () => undefined,
    tagDefs: async () => tags,
    createTag: async (_nb: string, name: string, icon: string, color: string) => ({ id: "c-x", name, icon, color }),
    deleteTag: async () => undefined,
    tagSummary: async () => [],
    search: async (q: string) =>
      pages.filter((p) => p.title.toLowerCase().includes(q.toLowerCase())).map((p) => ({ notebookId: "nb1", notebookName: nb.name, pageId: p.id, sectionId: p.sectionId, title: p.displayTitle, snippet: `[${q}]` })),
    importImage: async () => ({ hash: "a".repeat(64), mime: "image/png", width: 10, height: 10, byteLen: 3 }),
    saveImageAs: async () => true,
  };
  return api as unknown as NotebookApi & { calls: string[]; theme: ThemeDto; containers: Map<string, ContainerDto> };
}
