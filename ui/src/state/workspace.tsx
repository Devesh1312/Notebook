// Workspace view-model: navigation (notebook → section → page), structure
// actions, tags, view settings and the structural undo stack. Components read
// it through `useWs()`; all backend access goes through the injected `NotebookApi`.

import type { Editor } from "@tiptap/core";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { toApiError, type NotebookApi } from "../api/client";
import type { ApiError, AppStateDto, NotebookInfo, Page, Section, TagDef, ThemeDto, ThemeMode, Tree } from "../api/types";
import { CommandStack } from "../lib/commandStack";
import { validateName } from "../lib/inlineEdit";
import type { PageSort } from "../lib/tree";
import { useOverlays } from "../ui/overlays";

export function applyTheme(t: ThemeDto): void {
  document.documentElement.dataset.theme = t.effective;
  document.documentElement.style.colorScheme = t.effective;
}

interface Location {
  sectionId: string | null;
  pageId: string | null;
}

const locKey = (nb: string) => `notebook.loc.${nb}`;
function loadLoc(nb: string): Location {
  try {
    const v = JSON.parse(localStorage.getItem(locKey(nb)) ?? "{}") as Partial<Location>;
    return { sectionId: typeof v.sectionId === "string" ? v.sectionId : null, pageId: typeof v.pageId === "string" ? v.pageId : null };
  } catch {
    return { sectionId: null, pageId: null };
  }
}

function useStored<T extends string | number | boolean>(key: string, initial: T): [T, (v: T) => void] {
  const [v, setV] = useState<T>(() => {
    const raw = localStorage.getItem(key);
    if (raw === null) return initial;
    try {
      const parsed: unknown = JSON.parse(raw);
      return typeof parsed === typeof initial ? (parsed as T) : initial;
    } catch {
      return initial;
    }
  });
  const set = useCallback(
    (nv: T) => {
      setV(nv);
      localStorage.setItem(key, JSON.stringify(nv));
    },
    [key],
  );
  return [v, set];
}

export type Panel = "none" | "tags" | "recycle";

function useWorkspaceState(api: NotebookApi) {
  const { toasts, dialogs } = useOverlays();
  const [app, setApp] = useState<AppStateDto | null>(null);
  const [notebookId, setNotebookId] = useState<string | null>(null);
  const [tree, setTree] = useState<Tree>({ groups: [], sections: [] });
  const [sectionId, setSectionId] = useState<string | null>(null);
  const [pages, setPages] = useState<Page[]>([]);
  const [pageId, setPageId] = useState<string | null>(null);
  const [tagDefs, setTagDefs] = useState<TagDef[]>([]);
  const [activeEditor, setActiveEditor] = useState<Editor | null>(null);
  // Id of a just-created page whose title should take focus (consumed once).
  const [focusTitle, setFocusTitle] = useState<string | null>(null);
  const [pageSort, setPageSort] = useStored<PageSort>("view.pageSort", "custom");
  const [zoom, setZoom] = useStored<number>("view.zoom", 1);
  const [fullPage, setFullPage] = useState(false);
  const [panel, setPanel] = useState<Panel>("none");
  const [findOpen, setFindOpen] = useState(false);
  const [contentVersion, setContentVersion] = useState(0);
  const undo = useRef(new CommandStack());
  const flushers = useRef(new Set<() => Promise<void>>());
  const tagMap = useRef(new Map<string, TagDef>());

  const notebook: NotebookInfo | null = app?.notebooks.find((n) => n.id === notebookId) ?? null;
  const readOnly = notebook?.readOnly ?? true;

  const fail = useCallback(
    (e: unknown) => {
      const err = toApiError(e);
      api.log("warn", `ui action failed: ${err.code}`);
      toasts.show(err.message, { kind: "error" });
    },
    [api, toasts],
  );

  const showNotices = useCallback((notices: ApiError[]) => notices.forEach((n) => toasts.show(n.message, { kind: "error", ms: 12000 })), [toasts]);

  const refreshApp = useCallback(async () => {
    const s = await api.getAppState();
    setApp(s);
    showNotices(s.notices);
    setNotebookId((cur) => {
      if (s.active && s.active !== cur && s.notebooks.some((n) => n.id === s.active)) return s.active;
      if (cur && s.notebooks.some((n) => n.id === cur)) return cur;
      return s.notebooks[0]?.id ?? null;
    });
    return s;
  }, [api, showNotices]);

  const flushAll = useCallback(async () => {
    await Promise.allSettled([...flushers.current].map((f) => f()));
  }, []);

  // ── bootstrap ──
  useEffect(() => {
    const unlisten: (() => void)[] = [];
    (async () => {
      const s = await refreshApp();
      applyTheme(s.theme);
      unlisten.push(
        await api.onThemeChanged((t) => {
          applyTheme(t);
          setApp((a) => (a ? { ...a, theme: t } : a));
        }),
      );
      unlisten.push(await api.onNotebooksChanged(() => void refreshApp().catch(fail)));
      // Shutdown handshake: save everything still in a debounce window, then ack.
      unlisten.push(await api.onFlushRequested(() => void flushAll().finally(() => void api.uiFlushed())));
      // Show the window only after the first themed paint (no white flash in dark mode).
      requestAnimationFrame(() => void api.uiReady());
    })().catch(fail);
    return () => unlisten.forEach((u) => u());
  }, [api, refreshApp, fail, flushAll]);

  // ── tree & tags for the active notebook ──
  const reloadTree = useCallback(async () => {
    if (!notebookId) return;
    const [t, defs] = await Promise.all([api.getTree(notebookId), api.tagDefs(notebookId)]);
    setTree(t);
    setTagDefs(defs);
    tagMap.current = new Map(defs.map((d) => [d.id, d]));
    setSectionId((cur) => {
      if (cur && t.sections.some((s) => s.id === cur)) return cur;
      const remembered = loadLoc(notebookId).sectionId;
      return remembered && t.sections.some((s) => s.id === remembered) ? remembered : (t.sections[0]?.id ?? null);
    });
  }, [api, notebookId]);

  useEffect(() => {
    setSectionId(null);
    setPageId(null);
    setPages([]);
    setActiveEditor(null);
    undo.current.clear();
    reloadTree().catch(fail);
  }, [notebookId, reloadTree, fail]);

  // ── pages of the active section ──
  const reloadPages = useCallback(
    async (select?: string) => {
      if (!notebookId || !sectionId) return setPages([]);
      const list = await api.listPages(notebookId, sectionId);
      setPages(list);
      setPageId((cur) => {
        const want = select ?? cur ?? loadLoc(notebookId).pageId;
        return want && list.some((p) => p.id === want) ? want : (list[0]?.id ?? null);
      });
    },
    [api, notebookId, sectionId],
  );

  useEffect(() => {
    reloadPages().catch(fail);
  }, [reloadPages, fail]);

  // The previous page's editors are gone: never let the ribbon target them.
  useEffect(() => setActiveEditor(null), [pageId]);

  useEffect(() => {
    if (notebookId) localStorage.setItem(locKey(notebookId), JSON.stringify({ sectionId, pageId }));
  }, [notebookId, sectionId, pageId]);

  const page = pages.find((p) => p.id === pageId) ?? null;
  const section: Section | null = tree.sections.find((s) => s.id === sectionId) ?? null;

  // Pending navigation target (e.g. from search / links) applied once pages load.
  const navigate = useCallback(
    async (nb: string, sec: string, pg: string | null) => {
      await flushAll();
      if (nb !== notebookId) {
        localStorage.setItem(locKey(nb), JSON.stringify({ sectionId: sec, pageId: pg }));
        setNotebookId(nb);
        return;
      }
      if (sec !== sectionId) {
        localStorage.setItem(locKey(nb), JSON.stringify({ sectionId: sec, pageId: pg }));
        setPageId(pg);
        setSectionId(sec);
        return;
      }
      if (pg) setPageId(pg);
    },
    [flushAll, notebookId, sectionId],
  );

  const run = useCallback(
    async <T,>(f: () => Promise<T>): Promise<T | undefined> => {
      try {
        return await f();
      } catch (e) {
        fail(e);
        return undefined;
      }
    },
    [fail],
  );

  /// For calls without a useful return value: `true` on success, `false` after reporting the error.
  const ok = useCallback(
    async (f: () => Promise<unknown>): Promise<boolean> => {
      try {
        await f();
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    },
    [fail],
  );

  const nameValidator = (v: string) => validateName(v);

  const actions = {
    setThemeMode: (m: ThemeMode) => run(() => api.setThemeMode(m)),
    selectNotebook: async (id: string) => {
      await flushAll();
      setNotebookId(id);
    },
    selectSection: (id: string) => {
      setPageId(null);
      setSectionId(id);
    },
    selectPage: (id: string) => setPageId(id),

    // notebooks
    newNotebook: async () => {
      const name = await dialogs.prompt("New notebook", "Notebook name", "", { okLabel: "Create", validate: nameValidator });
      if (!name) return;
      const nb = await run(() => api.createNotebook(name.trim()));
      if (nb) {
        await refreshApp();
        setNotebookId(nb.id);
      }
    },
    openNotebook: async () => {
      const nb = await run(() => api.openNotebookDialog());
      if (nb) {
        await refreshApp();
        setNotebookId(nb.id);
      }
    },
    openRecent: async (path: string) => {
      const nb = await run(() => api.openNotebookPath(path));
      if (nb) {
        await refreshApp();
        setNotebookId(nb.id);
      }
    },
    closeNotebook: async (id: string) => {
      await flushAll();
      if (await ok(() => api.closeNotebook(id))) {
        const s = await refreshApp();
        if (id === notebookId) setNotebookId(s.notebooks[0]?.id ?? null);
      }
    },
    renameNotebook: async (id: string) => {
      const cur = app?.notebooks.find((n) => n.id === id);
      const name = await dialogs.prompt("Rename notebook", "Notebook name", cur?.name ?? "", { okLabel: "Rename", validate: nameValidator });
      if (name && (await ok(() => api.renameNotebook(id, name.trim())))) await refreshApp();
    },

    // sections & groups
    addSection: async (groupId: string | null = null) => {
      if (!notebookId) return;
      const s = await run(() => api.createSection(notebookId, "New Section", groupId));
      if (s) {
        await reloadTree();
        setSectionId(s.id);
        return s.id;
      }
      return undefined;
    },
    renameSection: async (id: string, name: string) => {
      if (!notebookId) return;
      await api.renameSection(notebookId, id, name);
      await reloadTree();
    },
    setSectionColor: (id: string, color: string) => notebookId && run(async () => (await api.setSectionColor(notebookId, id, color), await reloadTree())),
    moveSection: (id: string, groupId: string | null, beforeId: string | null, afterId: string | null) =>
      notebookId && run(async () => (await api.moveSection(notebookId, id, groupId, beforeId, afterId), await reloadTree())),
    deleteSection: async (id: string) => {
      if (!notebookId) return;
      const s = tree.sections.find((x) => x.id === id);
      const confirmed = await dialogs.confirm("Delete section", `Move "${s?.name ?? "this section"}" and its pages to the Recycle Bin?`, { okLabel: "Delete", danger: true });
      if (!confirmed) return;
      const nb = notebookId;
      if (!(await ok(() => api.deleteSection(nb, id)))) return;
      await reloadTree();
      undo.current.push({ label: "Delete section", undo: async () => (await api.restoreSection(nb, id), await reloadTree()) });
      toasts.show(`Section "${s?.name ?? ""}" moved to the Recycle Bin.`, { action: { label: "Undo", run: () => void actions.undo() } });
    },
    addGroup: async (parentId: string | null = null) => {
      if (!notebookId) return;
      const name = await dialogs.prompt("New section group", "Group name", "New Section Group", { okLabel: "Create", validate: nameValidator });
      if (name && (await run(() => api.createGroup(notebookId, name.trim(), parentId)))) await reloadTree();
    },
    renameGroup: async (id: string, name: string) => {
      if (!notebookId) return;
      await api.renameGroup(notebookId, id, name);
      await reloadTree();
    },
    moveGroup: (id: string, parentId: string | null, beforeId: string | null, afterId: string | null) =>
      notebookId && run(async () => (await api.moveGroup(notebookId, id, parentId, beforeId, afterId), await reloadTree())),
    deleteGroup: async (id: string) => {
      if (!notebookId) return;
      const g = tree.groups.find((x) => x.id === id);
      const confirmed = await dialogs.confirm("Delete section group", `Move "${g?.name ?? ""}" with all its sections to the Recycle Bin?`, { okLabel: "Delete", danger: true });
      if (confirmed && (await ok(() => api.deleteGroup(notebookId, id)))) await reloadTree();
    },

    // pages
    addPage: async () => {
      if (!notebookId || !sectionId || readOnly) return;
      const p = await run(() => api.createPage(notebookId, sectionId, ""));
      if (p) {
        await reloadPages(p.id);
        setFocusTitle(p.id);
      }
    },
    addSubpage: async (parentId: string) => {
      if (!notebookId || readOnly) return;
      const p = await run(() => api.createSubpage(notebookId, parentId, ""));
      if (p) {
        await reloadPages(p.id);
        setFocusTitle(p.id);
      }
    },
    renamePage: async (p: Page, title: string) => {
      if (!notebookId) return;
      try {
        await api.renamePage(notebookId, p.id, title, p.rev);
      } finally {
        await reloadPages().catch(fail);
      }
    },
    deletePage: async (id: string) => {
      if (!notebookId) return;
      const nb = notebookId;
      const p = pages.find((x) => x.id === id);
      await flushAll();
      if (!(await ok(() => api.deletePage(nb, id)))) return;
      await reloadPages();
      undo.current.push({ label: "Delete page", undo: async () => (await api.restorePage(nb, id), await reloadPages(id)) });
      toasts.show(`"${p?.displayTitle ?? "Page"}" moved to the Recycle Bin.`, { action: { label: "Undo", run: () => void actions.undo() } });
    },
    movePage: async (id: string, toSection: string, parentId: string | null, beforeId: string | null, afterId: string | null) => {
      if (!notebookId) return;
      await flushAll();
      if (!(await ok(() => api.movePage(notebookId, id, toSection, parentId, beforeId, afterId)))) return;
      await reloadPages(toSection === sectionId ? id : undefined);
    },
    copyPage: async (id: string, toSection: string) => {
      if (!notebookId) return;
      await flushAll();
      const p = await run(() => api.copyPage(notebookId, id, toSection));
      if (p) {
        toasts.show("Page copied.");
        if (toSection === sectionId) await reloadPages(p.id);
      }
    },
    copyPageLink: async (id: string) => {
      const link = `note://page/${id}`;
      try {
        await navigator.clipboard.writeText(link);
        toasts.show("Link to page copied. Paste it on any page.");
      } catch {
        toasts.show(link);
      }
    },
    openPageLink: async (pageIdToOpen: string) => {
      const found = await run(() => api.locatePage(pageIdToOpen));
      if (found) await navigate(found[0], found[1].sectionId, found[1].id);
    },

    // tags
    createTag: async () => {
      if (!notebookId) return undefined;
      const name = await dialogs.prompt("New tag", "Tag name", "", { okLabel: "Next", validate: nameValidator });
      if (!name) return undefined;
      const icon = await dialogs.prompt("New tag", "Symbol (emoji or 1–2 characters)", "⭐", { okLabel: "Create", validate: (v) => (v.trim() ? null : "Enter a symbol.") });
      if (!icon) return undefined;
      const def = await run(() => api.createTag(notebookId, name.trim(), icon.trim(), "#3B3FB6"));
      if (def) await reloadTree();
      return def;
    },

    // misc
    undo: async () => {
      try {
        const label = await undo.current.undo();
        if (label) toasts.show(`Undone: ${label}`);
      } catch (e) {
        fail(e);
      }
    },
    refreshTree: () => reloadTree().catch(fail),
    refreshPages: (select?: string) => reloadPages(select).catch(fail),
    contentChanged: () => setContentVersion((v) => v + 1),
  };

  const registerFlusher = useCallback((f: () => Promise<void>) => {
    flushers.current.add(f);
    return () => void flushers.current.delete(f);
  }, []);

  return {
    api,
    app,
    notebook,
    notebookId,
    readOnly,
    tree,
    section,
    sectionId,
    pages,
    page,
    pageId,
    tagDefs,
    tagLookup: (id: string) => tagMap.current.get(id),
    activeEditor,
    setActiveEditor,
    focusTitle,
    clearFocusTitle: () => setFocusTitle(null),
    pageSort,
    setPageSort,
    zoom,
    setZoom: (z: number) => setZoom(Math.min(3, Math.max(0.5, Math.round(z * 10) / 10))),
    fullPage,
    setFullPage,
    panel,
    setPanel,
    findOpen,
    setFindOpen,
    contentVersion,
    actions,
    navigate,
    flushAll,
    registerFlusher,
    refreshApp,
    fail,
  };
}

export type Workspace = ReturnType<typeof useWorkspaceState>;

const WsCtx = createContext<Workspace | null>(null);

export function WorkspaceProvider({ api, children }: { api: NotebookApi; children: ReactNode }) {
  const ws = useWorkspaceState(api);
  return <WsCtx.Provider value={ws}>{children}</WsCtx.Provider>;
}

export function useWs(): Workspace {
  const v = useContext(WsCtx);
  if (!v) throw new Error("useWs outside <WorkspaceProvider>");
  return v;
}

/** Memoised tag lookup that stays stable across renders (for editor extensions). */
export function useStableTagLookup() {
  const ws = useWs();
  const ref = useRef(ws.tagLookup);
  ref.current = ws.tagLookup;
  return useMemo(() => (id: string) => ref.current(id), []);
}
