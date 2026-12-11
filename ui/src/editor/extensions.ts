// The editor schema. Every node/mark/attribute here must also be allowed by
// the Rust sanitiser (crates/notebook-app/src/content.rs) — and nothing more.

import type { Extensions } from "@tiptap/core";
import Highlight from "@tiptap/extension-highlight";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import Subscript from "@tiptap/extension-subscript";
import Superscript from "@tiptap/extension-superscript";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import TextAlign from "@tiptap/extension-text-align";
import { Color, FontFamily, FontSize, TextStyle } from "@tiptap/extension-text-style";
import StarterKit from "@tiptap/starter-kit";
import type { TagDef } from "../api/types";
import { isAllowedHref } from "../lib/links";
import { NoteImage } from "./ImageNode";
import { Tags } from "./tags";
import { WordSelect } from "./wordSelect";

const HEX = /^#[0-9a-fA-F]{6}$/;

/** Cell shading (validated hex only). */
const cellBackground = {
  backgroundColor: {
    default: null,
    parseHTML: (el: HTMLElement) => {
      const v = el.getAttribute("data-bg");
      return v && HEX.test(v) ? v : null;
    },
    renderHTML: (a: Record<string, unknown>) =>
      typeof a["backgroundColor"] === "string" && HEX.test(a["backgroundColor"])
        ? { "data-bg": a["backgroundColor"], style: `background-color: ${a["backgroundColor"]}` }
        : {},
  },
};

const ShadedCell = TableCell.extend({
  addAttributes() {
    return { ...this.parent?.(), ...cellBackground };
  },
});
const ShadedHeader = TableHeader.extend({
  addAttributes() {
    return { ...this.parent?.(), ...cellBackground };
  },
});

export interface ExtensionDeps {
  notebookId: string;
  tagLookup: (id: string) => TagDef | undefined;
}

export function buildExtensions(deps: ExtensionDeps): Extensions {
  return [
    StarterKit.configure({
      link: {
        openOnClick: false,
        autolink: true,
        linkOnPaste: true,
        defaultProtocol: "https",
        protocols: ["mailto", { scheme: "note", optionalSlashes: false }],
        isAllowedUri: (url) => isAllowedHref(url),
        shouldAutoLink: (url) => isAllowedHref(url),
        HTMLAttributes: { rel: "noopener noreferrer nofollow", target: null },
      },
      codeBlock: { HTMLAttributes: { spellcheck: "false" } },
    }),
    TextStyle,
    Color,
    FontFamily,
    FontSize,
    Highlight.configure({ multicolor: true }),
    TextAlign.configure({ types: ["heading", "paragraph"] }),
    Subscript,
    Superscript,
    TaskList,
    TaskItem.configure({ nested: true }),
    Table.configure({ resizable: true, cellMinWidth: 48 }),
    TableRow,
    ShadedHeader,
    ShadedCell,
    NoteImage.configure({ notebookId: deps.notebookId }),
    Tags.configure({ lookup: deps.tagLookup }),
    WordSelect,
  ];
}

export const FONT_FAMILIES = ["Calibri", "Segoe UI", "Arial", "Georgia", "Times New Roman", "Verdana", "Consolas", "Courier New", "Cambria", "Comic Sans MS"];
export const FONT_SIZES = ["8", "9", "10", "11", "12", "14", "16", "18", "20", "24", "28", "36", "48", "72"];
/**
 * Colour palette shared by font colour, highlight and table shading: 10 columns ×
 * 8 rows. Row 1 greys (black → white), row 2 full-strength hues, rows 3–8 the
 * same ten hues from lightest tint to darkest shade.
 */
export const PALETTE_COLUMNS = 10;
export const PALETTE: readonly string[] = [
  "#000000", "#434343", "#666666", "#999999", "#b7b7b7", "#cccccc", "#d9d9d9", "#efefef", "#f3f3f3", "#ffffff",
  "#980000", "#ff0000", "#ff9900", "#ffff00", "#00ff00", "#00ffff", "#4a86e8", "#0000ff", "#9900ff", "#ff00ff",
  "#e6b8af", "#f4cccc", "#fce5cd", "#fff2cc", "#d9ead3", "#d0e0e3", "#c9daf8", "#cfe2f3", "#d9d2e9", "#ead1dc",
  "#dd7e6b", "#ea9999", "#f9cb9c", "#ffe599", "#b6d7a8", "#a2c4c9", "#a4c2f4", "#9fc5e8", "#b4a7d6", "#d5a6bd",
  "#cc4125", "#e06666", "#f6b26b", "#ffd966", "#93c47d", "#76a5af", "#6d9eeb", "#6fa8dc", "#8e7cc3", "#c27ba0",
  "#a61c00", "#cc0000", "#e69138", "#f1c232", "#6aa84f", "#45818e", "#3c78d8", "#3d85c6", "#674ea7", "#a64d79",
  "#85200c", "#990000", "#b45f06", "#bf9000", "#38761d", "#134f5c", "#1155cc", "#0b5394", "#351c75", "#741b47",
  "#5b0f00", "#660000", "#783f04", "#7f6000", "#274e13", "#0c343d", "#1c4587", "#073763", "#20124d", "#4c1130",
];
