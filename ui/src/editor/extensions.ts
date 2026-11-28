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
  ];
}

export const FONT_FAMILIES = ["Calibri", "Segoe UI", "Arial", "Georgia", "Times New Roman", "Verdana", "Consolas", "Courier New", "Cambria", "Comic Sans MS"];
export const FONT_SIZES = ["8", "9", "10", "11", "12", "14", "16", "18", "20", "24", "28", "36", "48", "72"];
export const TEXT_COLORS = ["#000000", "#595959", "#C00000", "#E36C09", "#FFC000", "#00B050", "#0070C0", "#002060", "#7030A0", "#FFFFFF"];
export const HIGHLIGHTS = ["#FFFF00", "#00FF00", "#00FFFF", "#FF00FF", "#FFC000", "#FF9999", "#C0C0C0"];
export const SHADES = ["#F2F2F2", "#DDEBF7", "#E2EFDA", "#FFF2CC", "#FCE4D6", "#EDE2F6", "#D9D9D9"];
