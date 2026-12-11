import { Extension } from "@tiptap/core";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import { wordRangeAt } from "../lib/wordAt";

/** Leaf inline nodes (images, hard breaks) count as one character, so offsets map 1:1 to positions. */
const LEAF = "￼";

/**
 * Double-click selects exactly the word under the pointer — without the trailing
 * space Windows adds — so formatting a double-clicked word (highlight, colour,
 * underline…) does not spill onto the following space. Returning true makes
 * ProseMirror prevent the browser's own word selection. Double-clicks on
 * whitespace/punctuation, or outside a text block, keep the default behaviour.
 */
export const WordSelect = Extension.create({
  name: "wordSelect",
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey("wordSelect"),
        props: {
          handleDoubleClick(view, pos) {
            const $pos = view.state.doc.resolve(pos);
            const block = $pos.parent;
            if (!block.isTextblock) return false;
            const text = block.textBetween(0, block.content.size, undefined, LEAF);
            const word = wordRangeAt(text, $pos.parentOffset);
            if (!word) return false;
            const start = $pos.start();
            const sel = TextSelection.create(view.state.doc, start + word.from, start + word.to);
            view.dispatch(view.state.tr.setSelection(sel));
            return true;
          },
        },
      }),
    ];
  },
});
