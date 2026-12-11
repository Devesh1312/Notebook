// @vitest-environment jsdom
import { Editor } from "@tiptap/core";
import Highlight from "@tiptap/extension-highlight";
import StarterKit from "@tiptap/starter-kit";
import { afterEach, describe, expect, it } from "vitest";
import { WordSelect } from "./wordSelect";

let editor: Editor | null = null;
afterEach(() => {
  editor?.destroy();
  editor = null;
});

/** Runs the editor's double-click handlers at `pos`, as ProseMirror does; returns whether one handled it. */
function doubleClick(ed: Editor, pos: number): boolean {
  const ev = new MouseEvent("mousedown", { detail: 2 });
  return ed.view.someProp("handleDoubleClick", (f) => f(ed.view, pos, ev)) ?? false;
}

function setup(html: string) {
  editor = new Editor({ element: document.createElement("div"), extensions: [StarterKit, Highlight.configure({ multicolor: true }), WordSelect], content: html });
  return editor;
}

describe("WordSelect", () => {
  it("double-click selects only the word, so highlighting it does not cover the next space", () => {
    const ed = setup("<p>Oh well you</p>");
    // positions: paragraph content starts at 1; "well" is text offsets 3..7 → doc 4..8
    expect(doubleClick(ed, 5)).toBe(true);
    const { from, to } = ed.state.selection;
    expect(ed.state.doc.textBetween(from, to)).toBe("well");
    ed.commands.setHighlight({ color: "#ffff00" });
    expect(ed.getHTML()).toMatch(/<mark [^>]*>well<\/mark> you/);
  });

  it("works inside marked text and code blocks", () => {
    const ed = setup("<p>a <strong>bold</strong> b</p><pre><code>let x = 1</code></pre>");
    expect(doubleClick(ed, 5)).toBe(true);
    expect(ed.state.doc.textBetween(ed.state.selection.from, ed.state.selection.to)).toBe("bold");
    const codeStart = ed.state.doc.child(0).nodeSize + 1;
    expect(doubleClick(ed, codeStart + 1)).toBe(true);
    expect(ed.state.doc.textBetween(ed.state.selection.from, ed.state.selection.to)).toBe("let");
  });

  it("leaves whitespace/punctuation double-clicks to the browser", () => {
    const ed = setup("<p>a , b</p>"); // text offset 2 is the space before ","
    expect(doubleClick(ed, 3)).toBe(false);
  });
});
