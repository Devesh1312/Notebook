// Tags (To Do, Important, Question, …): a `tag` attribute on paragraphs and
// headings, rendered as an icon via decorations. To Do uses task lists.

import { Extension, type Editor } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { TagDef } from "../api/types";

export interface TagOptions {
  /** Live lookup so newly created custom tags render without rebuilding editors. */
  lookup: (id: string) => TagDef | undefined;
}

const SLUG = /^[a-z0-9-]{1,40}$/;

export const Tags = Extension.create<TagOptions>({
  name: "tags",

  addOptions() {
    return { lookup: () => undefined };
  },

  addGlobalAttributes() {
    return [
      {
        types: ["paragraph", "heading"],
        attributes: {
          tag: {
            default: null,
            parseHTML: (el) => {
              const t = el.getAttribute("data-tag");
              return t && SLUG.test(t) ? t : null;
            },
            renderHTML: (a) => (a.tag ? { "data-tag": a.tag } : {}),
          },
        },
      },
    ];
  },

  addProseMirrorPlugins() {
    const lookup = this.options.lookup;
    return [
      new Plugin({
        key: new PluginKey("tag-icons"),
        props: {
          decorations(state) {
            const decos: Decoration[] = [];
            state.doc.descendants((node, pos) => {
              const tag = node.attrs["tag"] as string | null | undefined;
              if (tag && (node.type.name === "paragraph" || node.type.name === "heading")) {
                const def = lookup(tag);
                decos.push(
                  Decoration.widget(
                    pos + 1,
                    () => {
                      const s = document.createElement("span");
                      s.className = "tag-icon";
                      s.contentEditable = "false";
                      s.textContent = def?.icon ?? "•";
                      s.title = def?.name ?? tag;
                      if (def && /^#[0-9a-fA-F]{6}$/.test(def.color)) s.style.color = def.color;
                      return s;
                    },
                    { side: -1, key: `tag-${tag}-${def?.icon ?? ""}` },
                  ),
                );
              }
            });
            return DecorationSet.create(state.doc, decos);
          },
        },
      }),
    ];
  },
});

/** Toggle `tagId` on the block(s) in the selection. `todo` toggles a checkbox list instead. */
export function toggleTag(editor: Editor, tagId: string): void {
  if (tagId === "todo") {
    editor.chain().focus().toggleTaskList().run();
    return;
  }
  const type = editor.isActive("heading") ? "heading" : "paragraph";
  const current = editor.getAttributes(type)["tag"] as string | null | undefined;
  editor
    .chain()
    .focus()
    .updateAttributes(type, { tag: current === tagId ? null : tagId })
    .run();
}

export function removeTags(editor: Editor): void {
  editor.chain().focus().updateAttributes("paragraph", { tag: null }).updateAttributes("heading", { tag: null }).run();
}
