import { Extension } from "@tiptap/core";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import { NO_TYPING_FONT, type TypingFont, typingAttrs } from "../lib/typingFont";

export interface StickyFontOptions {
  /** The family/size to type with; read on every check so a new pick applies at once. */
  typingFont: () => TypingFont;
}

/** Blocks whose own styling wins over the typing font. */
const SKIP_PARENTS = new Set(["heading", "codeBlock"]);

/**
 * Keeps the picked font: when the cursor sits in an empty text block (a new
 * container, page or paragraph) and nothing is queued for the next keystroke,
 * queue the typing font as a stored textStyle mark, so the first character typed
 * gets it instead of the default. Text with its own font is left alone, and so
 * is a cursor inside existing text (typing there continues that text's style).
 */
export const StickyFont = Extension.create<StickyFontOptions>({
  name: "stickyFont",
  addOptions() {
    return { typingFont: () => NO_TYPING_FONT };
  },
  addProseMirrorPlugins() {
    const typingFont = () => this.options.typingFont();
    return [
      new Plugin({
        key: new PluginKey("stickyFont"),
        appendTransaction(_trs, _old, state) {
          if (state.storedMarks !== null) return null;
          const sel = state.selection;
          if (!(sel instanceof TextSelection) || !sel.$cursor) return null;
          const parent = sel.$cursor.parent;
          if (parent.content.size > 0 || SKIP_PARENTS.has(parent.type.name)) return null;
          const textStyle = state.schema.marks["textStyle"];
          if (!textStyle || !parent.type.allowsMarkType(textStyle)) return null;
          const marks = sel.$cursor.marks();
          const existing = marks.find((m) => m.type === textStyle);
          const attrs = typingAttrs(existing ? (existing.attrs as Record<string, string | null>) : null, typingFont());
          if (!attrs) return null;
          const mark = textStyle.create({ ...(existing?.attrs ?? {}), ...attrs });
          return state.tr.setStoredMarks(mark.addToSet(marks.filter((m) => m.type !== textStyle)));
        },
      }),
    ];
  },
});
