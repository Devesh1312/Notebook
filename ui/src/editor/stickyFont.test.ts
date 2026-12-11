// @vitest-environment jsdom
import { Editor } from "@tiptap/core";
import { FontFamily, FontSize, TextStyle } from "@tiptap/extension-text-style";
import StarterKit from "@tiptap/starter-kit";
import { afterEach, describe, expect, it } from "vitest";
import { NO_TYPING_FONT, type TypingFont } from "../lib/typingFont";
import { StickyFont } from "./stickyFont";

let editor: Editor | null = null;
afterEach(() => {
  editor?.destroy();
  editor = null;
});

function setup(html: string, font: () => TypingFont) {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: [StarterKit, TextStyle, FontFamily, FontSize, StickyFont.configure({ typingFont: font })],
    content: html,
  });
  return editor;
}

/** Types like a keystroke would: insertText at the selection, which honours stored marks. */
function type(ed: Editor, text: string) {
  ed.view.dispatch(ed.state.tr.insertText(text));
}
function at(ed: Editor, pos: number) {
  ed.chain().focus().setTextSelection(pos).run();
}

describe("StickyFont", () => {
  it("new text in an empty paragraph uses the picked font and size", () => {
    const ed = setup("<p></p>", () => ({ family: "Georgia", size: "20" }));
    at(ed, 1);
    type(ed, "hi");
    expect(ed.getHTML()).toBe('<p><span style="font-family: Georgia; font-size: 20pt;">hi</span></p>');
  });

  it("keeps the font on the next paragraph after Enter", () => {
    const ed = setup("<p></p>", () => ({ family: "", size: "20" }));
    at(ed, 1);
    type(ed, "a");
    ed.commands.enter();
    type(ed, "b");
    expect(ed.getHTML()).toBe('<p><span style="font-size: 20pt;">a</span></p><p><span style="font-size: 20pt;">b</span></p>');
  });

  it("a new pick applies to the next empty line without reloading", () => {
    let font: TypingFont = NO_TYPING_FONT;
    const ed = setup("<p>x</p><p></p>", () => font);
    font = { family: "", size: "24" };
    at(ed, 4);
    type(ed, "y");
    expect(ed.getHTML()).toBe('<p>x</p><p><span style="font-size: 24pt;">y</span></p>');
  });

  it("leaves existing text, headings and the default font alone", () => {
    const ed = setup("<p>abc</p><h1></h1>", () => ({ family: "Georgia", size: "20" }));
    at(ed, 2);
    type(ed, "Z");
    expect(ed.getHTML()).toContain("<p>aZbc</p>");
    at(ed, 7);
    type(ed, "T");
    expect(ed.getHTML()).toContain("<h1>T</h1>");

    ed.destroy();
    const plain = setup("<p></p>", () => NO_TYPING_FONT);
    at(plain, 1);
    type(plain, "q");
    expect(plain.getHTML()).toBe("<p>q</p>");
  });
});
