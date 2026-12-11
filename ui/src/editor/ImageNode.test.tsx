// @vitest-environment jsdom
// UI-12: images can be resized — drag the corner handle, or the Picture tab's Size controls.

import type { Editor } from "@tiptap/core";
import { NodeSelection } from "@tiptap/pm/state";
import StarterKit from "@tiptap/starter-kit";
import { EditorContent, useEditor } from "@tiptap/react";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { ImageSizeGroup } from "../components/Ribbon";
import { IMAGE_WIDTH_EVENT } from "../lib/imageSize";
import { NoteImage } from "./ImageNode";

const HASH = "a".repeat(64);

beforeAll(() => {
  document.elementFromPoint ??= () => null;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
  Range.prototype.getClientRects ??= () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
});
afterEach(cleanup);

let editor: Editor | null = null;
function Host({ editable = true }: { editable?: boolean }) {
  const ed = useEditor({
    extensions: [StarterKit, NoteImage.configure({ notebookId: "nb1" })],
    content: { type: "doc", content: [{ type: "image", attrs: { hash: HASH, width: 200 } }, { type: "paragraph" }] },
    editable,
    immediatelyRender: true,
  });
  editor = ed;
  return <EditorContent editor={ed} />;
}

const width = () => editor?.state.doc.firstChild?.attrs["width"] as number | null;

async function setup(editable = true) {
  const r = render(<Host editable={editable} />);
  await waitFor(() => expect(r.container.querySelector(".note-image img")).toBeTruthy());
  return r.container;
}

describe("image resize (UI-12)", () => {
  it("dragging the corner handle sets the width, and tells the block (to grow) while dragging", async () => {
    const root = await setup();
    const handle = root.querySelector(".note-image-handle") as HTMLElement;
    expect(handle).toBeTruthy();
    const seen: number[] = [];
    root.addEventListener(IMAGE_WIDTH_EVENT, (e) => seen.push((e as CustomEvent<{ width: number }>).detail.width));

    fireEvent.pointerDown(handle, { button: 0, clientX: 100 });
    act(() => void window.dispatchEvent(new MouseEvent("pointermove", { clientX: 250 })));
    act(() => void window.dispatchEvent(new MouseEvent("pointerup")));
    expect(width()).toBe(350);
    expect(seen).toContain(350);
  });

  it("the handle's events are kept from ProseMirror (else it drags the image instead)", async () => {
    const root = await setup();
    const handle = root.querySelector(".note-image-handle") as HTMLElement;
    const ev = new MouseEvent("mousedown", { bubbles: true });
    Object.defineProperty(ev, "target", { value: handle });
    const view = editor!.view as unknown as { docView: { children: { stopEvent: (e: Event) => boolean }[] } };
    expect(view.docView.children[0]?.stopEvent(ev)).toBe(true);
  });

  it("no handle when the page is read-only", async () => {
    const root = await setup(false);
    expect(root.querySelector(".note-image-handle")).toBeNull();
  });

  it("the Picture tab's Size controls: width box, Smaller, Larger", async () => {
    await setup();
    act(() => void editor!.view.dispatch(editor!.state.tr.setSelection(NodeSelection.create(editor!.state.doc, 0))));
    render(<ImageSizeGroup editor={editor!} />);
    const box = screen.getByLabelText("Image width (px)") as HTMLInputElement;
    expect(box.value).toBe("200");
    fireEvent.change(box, { target: { value: "480" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(width()).toBe(480);
    fireEvent.click(screen.getByTitle("Larger"));
    expect(width()).toBe(528);
    fireEvent.click(screen.getByTitle("Smaller"));
    expect(width()).toBe(475);
    fireEvent.change(box, { target: { value: "nonsense" } });
    fireEvent.blur(box);
    expect(width()).toBe(475);
  });
});
