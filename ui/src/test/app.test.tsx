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
});
