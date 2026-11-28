// The ONLY module that talks to the backend. Components depend on the
// `NotebookApi` interface, never on `invoke` directly (loose coupling; tests
// pass an in-memory fake).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ApiError,
  AppStateDto,
  ImageInfo,
  NotebookInfo,
  Page,
  PageContent,
  RecycleBin,
  SaveContainerIn,
  SaveResult,
  SearchHit,
  Section,
  Group,
  TagDef,
  TagHit,
  ThemeDto,
  ThemeMode,
  Tree,
} from "./types";

export function isApiError(e: unknown): e is ApiError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

/** Normalise anything thrown by `invoke` into an ApiError. */
export function toApiError(e: unknown): ApiError {
  if (isApiError(e)) return e;
  return { code: "internal", message: e instanceof Error ? e.message : String(e) };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw toApiError(e);
  }
}

export type LogLevel = "debug" | "info" | "warn" | "error";
export type Folder = "notebooks" | "backups" | "logs";

export interface NotebookApi {
  // app
  getAppState(): Promise<AppStateDto>;
  uiReady(): Promise<void>;
  setThemeMode(mode: ThemeMode): Promise<ThemeDto>;
  onThemeChanged(cb: (t: ThemeDto) => void): Promise<UnlistenFn>;
  onNotebooksChanged(cb: () => void): Promise<UnlistenFn>;
  onFlushRequested(cb: () => void): Promise<UnlistenFn>;
  uiFlushed(): Promise<void>;
  openUrl(url: string): Promise<void>;
  openFolder(which: Folder): Promise<void>;
  log(level: LogLevel, message: string): void;
  // notebooks
  createNotebook(name: string): Promise<NotebookInfo>;
  openNotebookDialog(): Promise<NotebookInfo | null>;
  openNotebookPath(path: string): Promise<NotebookInfo>;
  closeNotebook(notebook: string): Promise<void>;
  renameNotebook(notebook: string, name: string): Promise<void>;
  // sections
  getTree(notebook: string): Promise<Tree>;
  createSection(notebook: string, name: string, groupId: string | null): Promise<Section>;
  renameSection(notebook: string, id: string, name: string): Promise<void>;
  setSectionColor(notebook: string, id: string, color: string): Promise<void>;
  moveSection(notebook: string, id: string, groupId: string | null, beforeId: string | null, afterId: string | null): Promise<void>;
  deleteSection(notebook: string, id: string): Promise<void>;
  createGroup(notebook: string, name: string, parentId: string | null): Promise<Group>;
  renameGroup(notebook: string, id: string, name: string): Promise<void>;
  moveGroup(notebook: string, id: string, parentId: string | null, beforeId: string | null, afterId: string | null): Promise<void>;
  deleteGroup(notebook: string, id: string): Promise<void>;
  // pages
  listPages(notebook: string, sectionId: string): Promise<Page[]>;
  locatePage(id: string): Promise<[string, Page]>;
  createPage(notebook: string, sectionId: string, title: string): Promise<Page>;
  createSubpage(notebook: string, parentId: string, title: string): Promise<Page>;
  renamePage(notebook: string, id: string, title: string, rev: number): Promise<number>;
  deletePage(notebook: string, id: string): Promise<void>;
  movePage(notebook: string, id: string, sectionId: string, parentId: string | null, beforeId: string | null, afterId: string | null): Promise<void>;
  copyPage(notebook: string, id: string, sectionId: string): Promise<Page>;
  // content
  loadPage(notebook: string, id: string): Promise<PageContent>;
  saveContainer(notebook: string, input: SaveContainerIn): Promise<SaveResult>;
  deleteContainer(notebook: string, id: string): Promise<void>;
  journalWrite(input: SaveContainerIn): Promise<void>;
  journalClear(id: string): Promise<void>;
  // recycle bin
  recycleBin(notebook: string): Promise<RecycleBin>;
  restorePage(notebook: string, id: string): Promise<void>;
  purgePage(notebook: string, id: string): Promise<void>;
  restoreSection(notebook: string, id: string): Promise<void>;
  purgeSection(notebook: string, id: string): Promise<void>;
  emptyRecycleBin(notebook: string): Promise<void>;
  // tags & search
  tagDefs(notebook: string): Promise<TagDef[]>;
  createTag(notebook: string, name: string, icon: string, color: string): Promise<TagDef>;
  deleteTag(notebook: string, id: string): Promise<void>;
  tagSummary(): Promise<TagHit[]>;
  search(query: string): Promise<SearchHit[]>;
  // images
  importImage(notebook: string, bytes: Uint8Array): Promise<ImageInfo>;
  saveImageAs(notebook: string, hash: string): Promise<boolean>;
}

export const api: NotebookApi = {
  getAppState: () => call("get_app_state"),
  uiReady: () => call("ui_ready"),
  setThemeMode: (mode) => call("set_theme_mode", { mode }),
  onThemeChanged: (cb) => listen<ThemeDto>("theme-changed", (e) => cb(e.payload)),
  onNotebooksChanged: (cb) => listen("notebooks-changed", () => cb()),
  onFlushRequested: (cb) => listen("flush-requested", () => cb()),
  uiFlushed: () => call("ui_flushed"),
  openUrl: (url) => call("open_url", { url }),
  openFolder: (which) => call("open_folder", { which }),
  log: (level, message) => {
    void invoke("log_frontend", { level, message }).catch(() => undefined);
  },

  createNotebook: (name) => call("create_notebook", { name }),
  openNotebookDialog: () => call("open_notebook_dialog"),
  openNotebookPath: (path) => call("open_notebook_path", { path }),
  closeNotebook: (notebook) => call("close_notebook", { notebook }),
  renameNotebook: (notebook, name) => call("rename_notebook", { notebook, name }),

  getTree: (notebook) => call("get_tree", { notebook }),
  createSection: (notebook, name, groupId) => call("create_section", { notebook, name, groupId }),
  renameSection: (notebook, id, name) => call("rename_section", { notebook, id, name }),
  setSectionColor: (notebook, id, color) => call("set_section_color", { notebook, id, color }),
  moveSection: (notebook, id, groupId, beforeId, afterId) =>
    call("move_section", { notebook, id, groupId, beforeId, afterId }),
  deleteSection: (notebook, id) => call("delete_section", { notebook, id }),
  createGroup: (notebook, name, parentId) => call("create_group", { notebook, name, parentId }),
  renameGroup: (notebook, id, name) => call("rename_group", { notebook, id, name }),
  moveGroup: (notebook, id, parentId, beforeId, afterId) => call("move_group", { notebook, id, parentId, beforeId, afterId }),
  deleteGroup: (notebook, id) => call("delete_group", { notebook, id }),

  listPages: (notebook, sectionId) => call("list_pages", { notebook, sectionId }),
  locatePage: (id) => call("locate_page", { id }),
  createPage: (notebook, sectionId, title) => call("create_page", { notebook, sectionId, title }),
  createSubpage: (notebook, parentId, title) => call("create_subpage", { notebook, parentId, title }),
  renamePage: (notebook, id, title, rev) => call("rename_page", { notebook, id, title, rev }),
  deletePage: (notebook, id) => call("delete_page", { notebook, id }),
  movePage: (notebook, id, sectionId, parentId, beforeId, afterId) =>
    call("move_page", { notebook, id, sectionId, parentId, beforeId, afterId }),
  copyPage: (notebook, id, sectionId) => call("copy_page", { notebook, id, sectionId }),

  loadPage: (notebook, id) => call("load_page", { notebook, id }),
  saveContainer: (notebook, input) => call("save_container", { notebook, input }),
  deleteContainer: (notebook, id) => call("delete_container", { notebook, id }),
  journalWrite: (input) => call("journal_write", { input }),
  journalClear: (id) => call("journal_clear", { id }),

  recycleBin: (notebook) => call("recycle_bin", { notebook }),
  restorePage: (notebook, id) => call("restore_page", { notebook, id }),
  purgePage: (notebook, id) => call("purge_page", { notebook, id }),
  restoreSection: (notebook, id) => call("restore_section", { notebook, id }),
  purgeSection: (notebook, id) => call("purge_section", { notebook, id }),
  emptyRecycleBin: (notebook) => call("empty_recycle_bin", { notebook }),

  tagDefs: (notebook) => call("tag_defs", { notebook }),
  createTag: (notebook, name, icon, color) => call("create_tag", { notebook, name, icon, color }),
  deleteTag: (notebook, id) => call("delete_tag", { notebook, id }),
  tagSummary: () => call("tag_summary"),
  search: (query) => call("search", { query }),

  // Raw bytes, no base64: the notebook id travels in a header.
  importImage: async (notebook, bytes) => {
    try {
      return await invoke<ImageInfo>("import_image", bytes, { headers: { "x-notebook": notebook } });
    } catch (e) {
      throw toApiError(e);
    }
  },
  saveImageAs: (notebook, hash) => call("save_image_as", { notebook, hash }),
};
