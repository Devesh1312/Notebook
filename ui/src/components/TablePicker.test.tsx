// @vitest-environment jsdom
// UI-10: Insert → Table picks any size (hover grid, keyboard, or "Insert table…").

import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { GRID_COLS, GRID_ROWS } from "../lib/tableSize";
import { TablePicker } from "./TablePicker";

afterEach(cleanup);

function setup() {
  const onInsert = vi.fn();
  const onCustom = vi.fn();
  render(<TablePicker disabled={false} onInsert={onInsert} onCustom={onCustom} />);
  fireEvent.click(screen.getByTitle("Table"));
  return { onInsert, onCustom };
}

describe("TablePicker (UI-10)", () => {
  it("shows a size grid; hovering highlights and labels the size, clicking inserts it", () => {
    const { onInsert } = setup();
    const menu = screen.getByRole("menu", { name: "Insert table" });
    expect(menu.querySelectorAll(".table-grid-cell")).toHaveLength(GRID_ROWS * GRID_COLS);
    const cell = screen.getByLabelText("5 × 4 Table");
    fireEvent.mouseEnter(cell);
    expect(menu.querySelectorAll(".table-grid-cell.on")).toHaveLength(20);
    expect(screen.getByText("5 × 4 Table", { selector: ".table-picker-label" })).toBeTruthy();
    fireEvent.click(cell);
    expect(onInsert).toHaveBeenCalledWith({ rows: 4, cols: 5 });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("arrow keys choose a size within the grid, Enter inserts", () => {
    const { onInsert } = setup();
    const grid = screen.getByRole("grid");
    for (let i = 0; i < 20; i++) fireEvent.keyDown(grid, { key: "ArrowRight" });
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    fireEvent.keyDown(grid, { key: "ArrowUp" });
    fireEvent.keyDown(grid, { key: "Enter" });
    expect(onInsert).toHaveBeenCalledWith({ rows: 2, cols: GRID_COLS });
  });

  it("'Insert table…' asks for a custom size; Escape closes", () => {
    const { onCustom, onInsert } = setup();
    fireEvent.click(screen.getByRole("menuitem", { name: "Insert table…" }));
    expect(onCustom).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByTitle("Table"));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(onInsert).not.toHaveBeenCalled();
  });
});
