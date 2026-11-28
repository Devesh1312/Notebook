// Mirrors src-tauri/src/dto.rs and error.rs — keep in sync.

export type ThemeMode = "system" | "light" | "dark";
export type Appearance = "light" | "dark";

export interface ThemeDto {
  mode: ThemeMode;
  effective: Appearance;
}

export interface NotebookInfo {
  id: string;
  name: string;
  path: string;
  readOnly: boolean;
}

export interface ApiError {
  code: string;
  message: string;
}

export interface AppStateDto {
  notebooks: NotebookInfo[];
  active: string | null;
  theme: ThemeDto;
  notices: ApiError[];
  recent: string[];
  notebooksDir: string;
  backupsDir: string;
  logsDir: string;
  version: string;
}

export interface Section {
  id: string;
  name: string;
  color: string;
  groupId: string | null;
  deletedAt: number | null;
}

export interface Group {
  id: string;
  name: string;
  parentId: string | null;
}

export interface Tree {
  groups: Group[];
  sections: Section[];
}

export interface Page {
  id: string;
  sectionId: string;
  parentPageId: string | null;
  level: number;
  title: string;
  displayTitle: string;
  createdAt: number;
  modifiedAt: number;
  deletedAt: number | null;
  rev: number;
}

export interface ContainerDto {
  id: string;
  pageId: string;
  x: number;
  y: number;
  width: number;
  z: number;
  /** Sanitised ProseMirror JSON (string). Empty for never-saved containers. */
  content: string;
  /** 0 = never saved. */
  rev: number;
  recovered: string | null;
}

export interface PageContent {
  page: Page;
  containers: ContainerDto[];
}

export interface SaveContainerIn {
  id: string;
  pageId: string;
  x: number;
  y: number;
  width: number;
  z: number;
  content: string;
  expectedRev: number | null;
}

export interface SaveResult {
  rev: number;
  content: string;
}

export interface SearchHit {
  notebookId: string;
  notebookName: string;
  pageId: string;
  sectionId: string;
  title: string;
  snippet: string;
}

export interface TagDef {
  id: string;
  name: string;
  icon: string;
  color: string;
}

export interface TagHit {
  notebookId: string;
  notebookName: string;
  pageId: string;
  sectionId: string;
  pageTitle: string;
  tag: string;
  text: string;
  done: boolean;
}

export interface RecycleBin {
  pages: Page[];
  sections: Section[];
}

export interface ImageInfo {
  hash: string;
  mime: string;
  width: number;
  height: number;
  byteLen: number;
}
