// @vitest-environment jsdom
// UI-07: the ribbon's colour dropdown must not be clipped by the horizontally
// scrolling `.ribbon-body` (overflow hidden on Y), so it is fixed-positioned at
// its trigger and closes when anything scrolls or the window resizes.
// UI-08: full 10×8 palette, "None", and a Custom row (picker + remembered colours
// + eyedropper where supported).

import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PALETTE, PALETTE_COLUMNS } from "../editor/extensions";
import { Swatches } from "./Swatches";

afterEach(() => {
  cleanup();
  localStorage.clear();
  delete (window as unknown as { EyeDropper?: unknown }).EyeDropper;
});

function setup(onPick = vi.fn(), onClear = vi.fn()) {
  render(
    <div className="ribbon-body" data-testid="ribbon">
      <Swatches icon="color" label="Font color" onPick={onPick} onClear={onClear} disabled={false} />
    </div>,
  );
  const btn = screen.getByTitle("Font color");
  btn.getBoundingClientRect = () => new DOMRect(240, 100, 30, 26);
  return { btn, onPick, onClear };
}

const openMenu = (btn: HTMLElement) => {
  fireEvent.click(btn);
  return screen.getByRole("menu", { name: "Font color" });
};

describe("Swatches (UI-07 positioning)", () => {
  it("opens at the trigger's viewport position", () => {
    const { btn } = setup();
    const menu = openMenu(btn);
    expect(menu.style.top).toBe("126px");
    expect(menu.style.left).toBe("240px");
    expect(btn.getAttribute("aria-expanded")).toBe("true");
  });

  it("closes on ribbon scroll, window resize and outside click; toggles on its button", () => {
    const { btn } = setup();
    openMenu(btn);
    act(() => void fireEvent.scroll(screen.getByTestId("ribbon")));
    expect(screen.queryByRole("menu")).toBeNull();

    openMenu(btn);
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(screen.queryByRole("menu")).toBeNull();

    openMenu(btn);
    act(() => void fireEvent.mouseDown(document.body));
    expect(screen.queryByRole("menu")).toBeNull();

    openMenu(btn);
    fireEvent.click(btn);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("scrolling inside the popup does not close it", () => {
    const { btn } = setup();
    const menu = openMenu(btn);
    act(() => void fireEvent.scroll(menu));
    expect(screen.queryByRole("menu")).not.toBeNull();
  });
});

describe("Swatches (UI-08 palette)", () => {
  it("palette is 10 columns × 8 rows of distinct #rrggbb colours", () => {
    expect(PALETTE_COLUMNS).toBe(10);
    expect(PALETTE).toHaveLength(80);
    expect(new Set(PALETTE).size).toBe(80);
    for (const c of PALETTE) expect(c).toMatch(/^#[0-9a-f]{6}$/);
  });

  it("shows every palette colour; picking one applies it and closes", () => {
    const { btn, onPick } = setup();
    const menu = openMenu(btn);
    for (const c of PALETTE) expect(within(menu).getByRole("menuitem", { name: c })).toBeTruthy();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "#3c78d8" }));
    expect(onPick).toHaveBeenCalledWith("#3c78d8");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("None clears and closes", () => {
    const { btn, onClear } = setup();
    fireEvent.click(within(openMenu(btn)).getByRole("menuitem", { name: "None" }));
    expect(onClear).toHaveBeenCalledOnce();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("custom colour from the picker is applied, remembered, and shown next time", () => {
    const { btn, onPick } = setup();
    const menu = openMenu(btn);
    expect(within(menu).getByRole("menuitem", { name: "Custom colour" })).toBeTruthy();
    const input = menu.querySelector<HTMLInputElement>('input[type="color"]');
    if (!input) throw new Error("no colour input");
    fireEvent.input(input, { target: { value: "#123abc" } }); // dragging: not committed
    expect(onPick).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: "#123abc" } });
    expect(onPick).toHaveBeenCalledWith("#123abc");
    expect(screen.queryByRole("menu")).toBeNull();

    const again = openMenu(btn);
    fireEvent.click(within(again).getByRole("menuitem", { name: "#123abc" }));
    expect(onPick).toHaveBeenLastCalledWith("#123abc");
  });

  it("eyedropper is offered only when supported, and applies the sampled colour", async () => {
    const { btn, onPick } = setup();
    expect(within(openMenu(btn)).queryByRole("menuitem", { name: "Eyedropper" })).toBeNull();
    fireEvent.click(btn);

    (window as unknown as { EyeDropper: unknown }).EyeDropper = class {
      open() {
        return Promise.resolve({ sRGBHex: "#ABCDEF" });
      }
    };
    const menu = openMenu(btn);
    await act(async () => void fireEvent.click(within(menu).getByRole("menuitem", { name: "Eyedropper" })));
    expect(onPick).toHaveBeenCalledWith("#abcdef");
  });
});
