// @vitest-environment jsdom
// UI-*: the whole app rendered against an in-memory backend (no Tauri).

import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { App } from "../App";
import { fakeApi } from "./fakeApi";

beforeAll(() => {
  // jsdom lacks these browser APIs used by the editor/layout.
  globalThis.requestAnimationFrame ??= ((cb: FrameRequestCallback) => setTimeout(() => cb(0), 0)) as typeof requestAnimationFrame;
  if (!("randomUUID" in crypto)) Object.assign(crypto, { randomUUID: () => "00000000-0000-4000-8000-000000000999" });
  document.elementFromPoint ??= () => null;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
  Range.prototype.getClientRects ??= () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
});

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe("App (UI integration)", () => {
  it("UI-01 boots, shows the notebook, section and page, then reports ready", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    expect(await screen.findByText("My Notebook")).toBeTruthy();
    expect(await screen.findByText("Quick Notes")).toBeTruthy();
    expect(await screen.findByDisplayValue("Welcome")).toBeTruthy();
    await waitFor(() => expect(api.calls).toContain("uiReady"));
  });

  it("UI-02 theme switch applies data-theme from the backend's effective theme", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    await screen.findByText("Quick Notes");
    fireEvent.click(screen.getByRole("tab", { name: "View" }));
    fireEvent.click(screen.getByTitle("Dark"));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
    fireEvent.click(screen.getByTitle("Light"));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("light"));
  });

  it("UI-03 add page selects it; renaming the title calls the backend", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    await screen.findByText("Quick Notes");
    fireEvent.click(screen.getByRole("button", { name: /add page/i }));
    await waitFor(() => expect(api.calls).toContain("createPage"));
    const title = (await screen.findByPlaceholderText("Untitled page")) as HTMLInputElement;
    fireEvent.change(title, { target: { value: "Plan" } });
    fireEvent.blur(title);
    await waitFor(() => expect(api.calls).toContain("renamePage:Plan"));
  });

  it("UI-04 deleting a page can be undone from the toast", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    const item = await screen.findByRole("option", { name: /Welcome/ });
    fireEvent.keyDown(item, { key: "Delete" });
    await waitFor(() => expect(api.calls).toContain("deletePage"));
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(api.calls).toContain("restorePage"));
  });

  it("UI-05 search (Ctrl+E) finds pages and shows highlighted snippets as text", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    await screen.findByText("Quick Notes");
    act(() => void fireEvent.keyDown(window, { key: "e", ctrlKey: true }));
    const box = screen.getByLabelText(/search notebooks/i);
    fireEvent.change(box, { target: { value: "welc" } });
    const results = await screen.findByRole("listbox", { name: "Search results" });
    const hit = await within(results).findByRole("option", { name: /Welcome/ }, { timeout: 2000 });
    expect(hit.querySelector("mark")?.textContent).toBe("welc");
  });

  it("UI-06 Ctrl+F opens the find bar; Escape closes it", async () => {
    const api = fakeApi();
    render(<App backend={api} />);
    await screen.findByText("Quick Notes");
    act(() => void fireEvent.keyDown(window, { key: "f", ctrlKey: true }));
    const find = await screen.findByLabelText("Find on page");
    fireEvent.keyDown(find, { key: "Escape" });
    await waitFor(() => expect(screen.queryByLabelText("Find on page")).toBeNull());
  });

  it("UI-11 a whole block can be deleted (button or right-click), after confirming", async () => {
    const api = fakeApi();
    const doc = (text: string) =>
      JSON.stringify({ type: "doc", content: [{ type: "table", content: [{ type: "tableRow", content: [{ type: "tableCell", content: [{ type: "paragraph", content: [{ type: "text", text }] }] }] }] }] });
    for (const [id, text] of [["c1", "first"], ["c2", "second"]] as const)
      api.containers.set(id, { id, pageId: "p1", x: 0, y: id === "c1" ? 0 : 300, width: 400, z: 1, content: doc(text), rev: 1, recovered: null });
    const { container: root } = render(<App backend={api} />);
    await screen.findByText("first");
    const block = (id: string) => root.querySelector(`[data-container="${id}"]`) as HTMLElement;

    // Button → confirm dialog; Cancel keeps it, Delete removes it.
    fireEvent.click(within(block("c1")).getByRole("button", { name: "Delete block" }));
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(api.containers.has("c1")).toBe(true);
    fireEvent.click(within(block("c1")).getByRole("button", { name: "Delete block" }));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.containers.has("c1")).toBe(false));
    expect(block("c1")).toBeNull();

    // Right-click inside a table: row/column actions plus "Delete block".
    fireEvent.contextMenu(screen.getByText("second"));
    const menu = await screen.findByRole("menu");
    for (const name of ["Insert row above", "Insert column right", "Delete row", "Delete column", "Delete table", "Delete block"])
      expect(within(menu).getByRole("menuitem", { name })).toBeTruthy();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Delete block" }));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.containers.has("c2")).toBe(false));
  });

  it("UI-12 widening an image grows its block to fit; opening the page does not", async () => {
    const api = fakeApi();
    const content = JSON.stringify({ type: "doc", content: [{ type: "image", attrs: { hash: "b".repeat(64), width: 1000 } }, { type: "paragraph" }] });
    api.containers.set("c1", { id: "c1", pageId: "p1", x: 0, y: 0, width: 300, z: 1, content, rev: 1, recovered: null });
    const { container: root } = render(<App backend={api} />);
    const img = await waitFor(() => {
      const i = root.querySelector('[data-container="c1"] .note-image img');
      if (!i) throw new Error("no image yet");
      return i;
    });
    const block = root.querySelector('[data-container="c1"]') as HTMLElement;
    expect(block.style.width).toBe("300px"); // an over-wide stored image does not resize the block on open
    act(() => void img.dispatchEvent(new CustomEvent("note-image-width", { bubbles: true, detail: { width: 900 } })));
    expect(Number.parseInt(block.style.width, 10)).toBeGreaterThanOrEqual(900);
    act(() => void img.dispatchEvent(new CustomEvent("note-image-width", { bubbles: true, detail: { width: 100 } })));
    expect(Number.parseInt(block.style.width, 10)).toBeGreaterThanOrEqual(900); // never shrinks
  });
});
