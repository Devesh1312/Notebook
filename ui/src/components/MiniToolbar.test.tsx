// @vitest-environment jsdom
// UI-09: mini toolbar appears over a mouse text selection and formats it.

import { Editor } from "@tiptap/core";
import Highlight from "@tiptap/extension-highlight";
import TextAlign from "@tiptap/extension-text-align";
import { Color, FontFamily, FontSize, TextStyle } from "@tiptap/extension-text-style";
import StarterKit from "@tiptap/starter-kit";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { getTypingFont } from "../editor/fonts";
import { MiniToolbar } from "./MiniToolbar";

beforeAll(() => {
  document.elementFromPoint ??= () => null;
  // jsdom lacks Selection.modify (ProseMirror uses it on keydown).
  (Selection.prototype as { modify?: () => void }).modify ??= () => {};
  Range.prototype.getBoundingClientRect ??= () => new DOMRect(200, 300, 60, 20);
  Range.prototype.getClientRects ??= () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
});

let editor: Editor | null = null;
afterEach(() => {
  cleanup();
  editor?.destroy();
  editor = null;
});

function setup() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  editor = new Editor({
    element: host,
    extensions: [StarterKit, TextStyle, FontFamily, FontSize, Color, Highlight.configure({ multicolor: true }), TextAlign.configure({ types: ["heading", "paragraph"] })],
    content: "<p>A studio is a place where unfinished things are welcome.</p>",
  });
  render(<MiniToolbar editor={editor} />);
  return editor;
}

/** Simulates a mouse selection of [from, to): mousedown in the editor, select, mouseup. */
async function mouseSelect(ed: Editor, from: number, to: number) {
  fireEvent.mouseDown(ed.view.dom);
  act(() => void ed.commands.setTextSelection({ from, to }));
  fireEvent.mouseUp(window);
  return waitFor(() => screen.getByRole("toolbar", { name: "Formatting" }));
}

describe("MiniToolbar (UI-09)", () => {
  it("is hidden until text is selected with the mouse", async () => {
    const ed = setup();
    expect(screen.queryByRole("toolbar")).toBeNull();
    // keyboard / programmatic selection alone does not show it
    act(() => void ed.commands.setTextSelection({ from: 3, to: 9 }));
    expect(screen.queryByRole("toolbar")).toBeNull();
    // a click without a selection does not show it
    fireEvent.mouseDown(ed.view.dom);
    act(() => void ed.commands.setTextSelection(5));
    fireEvent.mouseUp(window);
    await new Promise((r) => setTimeout(r, 10));
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("shows font, size, B/I/U/S, colours and alignment, and applies them to the selection", async () => {
    const ed = setup();
    const bar = await mouseSelect(ed, 3, 9);
    for (const name of ["Font", "Font size"]) expect(within(bar).getByRole("combobox", { name })).toBeTruthy();
    for (const t of ["Grow font", "Shrink font", "Bold", "Italic", "Underline", "Strikethrough", "Highlight", "Font color", "Align left", "Center", "Align right", "Justify"])
      expect(within(bar).getByTitle(t)).toBeTruthy();

    fireEvent.click(within(bar).getByTitle("Bold"));
    expect(ed.isActive("bold")).toBe(true);
    fireEvent.click(within(bar).getByTitle("Grow font"));
    expect(ed.getAttributes("textStyle")["fontSize"]).toBe("18pt"); // up from the 16pt default
    fireEvent.click(within(bar).getByTitle("Justify"));
    expect(ed.isActive({ textAlign: "justify" })).toBe(true);

    fireEvent.click(within(bar).getByTitle("Font color"));
    fireEvent.click(screen.getByRole("menuitem", { name: "#cc0000" }));
    expect(ed.getAttributes("textStyle")["color"]).toBe("#cc0000");
    // still visible while the selection remains
    expect(screen.getByRole("toolbar", { name: "Formatting" })).toBeTruthy();
  });

  it("hides when the selection collapses, on typing, or on clicking elsewhere", async () => {
    const ed = setup();
    await mouseSelect(ed, 3, 9);
    act(() => void ed.commands.setTextSelection(4));
    expect(screen.queryByRole("toolbar")).toBeNull();

    await mouseSelect(ed, 3, 9);
    fireEvent.keyDown(ed.view.dom, { key: "x" });
    expect(screen.queryByRole("toolbar")).toBeNull();

    await mouseSelect(ed, 3, 9);
    fireEvent.mouseDown(document.body);
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("Ctrl shortcuts do not hide it", async () => {
    const ed = setup();
    await mouseSelect(ed, 3, 9);
    fireEvent.keyDown(ed.view.dom, { key: "b", ctrlKey: true });
    expect(screen.getByRole("toolbar", { name: "Formatting" })).toBeTruthy();
  });

  it("remembers a picked font and size as the typing font, so it does not revert", async () => {
    localStorage.clear();
    const ed = setup();
    const bar = await mouseSelect(ed, 3, 9);
    fireEvent.change(within(bar).getByRole("combobox", { name: "Font size" }), { target: { value: "20" } });
    fireEvent.change(within(bar).getByRole("combobox", { name: "Font" }), { target: { value: "Georgia" } });
    expect(getTypingFont()).toEqual({ family: "Georgia", size: "20" });
    expect(JSON.parse(localStorage.getItem("notebook.typingFont") ?? "{}")).toEqual({ family: "Georgia", size: "20" });
    fireEvent.change(within(bar).getByRole("combobox", { name: "Font size" }), { target: { value: "" } });
    expect(getTypingFont()).toEqual({ family: "Georgia", size: "" });
  });
});
