import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from "react";
import { GRID_COLS, GRID_ROWS, tableSizeLabel, type TableSize } from "../lib/tableSize";
import { Icon } from "./Icon";

interface Props {
  disabled: boolean;
  onInsert: (s: TableSize) => void;
  /** "Insert table…": asks for any size. */
  onCustom: () => void;
}

/**
 * The Insert tab's Table button: a dropdown grid (hover or arrow-key to choose
 * columns × rows, click/Enter to insert) plus "Insert table…" for larger tables.
 * Like the colour dropdowns, the popup is `position: fixed` at its trigger so the
 * ribbon does not clip it, and closes on outside click, scroll or resize.
 */
export function TablePicker({ disabled, onInsert, onCustom }: Props) {
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const [hover, setHover] = useState<TableSize>({ rows: 1, cols: 1 });
  const ref = useRef<HTMLDivElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);
  const open = pos !== null;

  useEffect(() => {
    if (!open) return;
    const closeOutside = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setPos(null);
    const close = (e: Event) => {
      if (e.type === "scroll" && ref.current?.contains(e.target as Node)) return;
      setPos(null);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setPos(null);
    window.addEventListener("mousedown", closeOutside);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", closeOutside);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const toggle = () => {
    if (open) return setPos(null);
    const r = btnRef.current?.getBoundingClientRect();
    setHover({ rows: 1, cols: 1 });
    setPos({ top: r?.bottom ?? 0, left: r?.left ?? 0 });
  };
  const insert = (s: TableSize) => {
    setPos(null);
    onInsert(s);
  };
  const keep = (e: ReactMouseEvent) => e.preventDefault(); /* keep the editor's cursor */

  const onGridKey = (e: ReactKeyboardEvent) => {
    const step: Record<string, [number, number]> = { ArrowRight: [0, 1], ArrowLeft: [0, -1], ArrowDown: [1, 0], ArrowUp: [-1, 0] };
    const d = step[e.key];
    if (d) {
      e.preventDefault();
      setHover((h) => ({ rows: Math.min(GRID_ROWS, Math.max(1, h.rows + d[0])), cols: Math.min(GRID_COLS, Math.max(1, h.cols + d[1])) }));
    } else if (e.key === "Enter") {
      e.preventDefault();
      insert(hover);
    }
  };

  const cells = [];
  for (let r = 1; r <= GRID_ROWS; r++)
    for (let c = 1; c <= GRID_COLS; c++)
      cells.push(
        <button
          key={`${r}-${c}`}
          className={`table-grid-cell${r <= hover.rows && c <= hover.cols ? " on" : ""}`}
          aria-label={tableSizeLabel({ rows: r, cols: c })}
          tabIndex={-1}
          onMouseDown={keep}
          onMouseEnter={() => setHover({ rows: r, cols: c })}
          onClick={() => insert({ rows: r, cols: c })}
        />,
      );

  return (
    <div className="swatch-wrap" ref={ref}>
      <button
        ref={btnRef}
        className="ribbon-btn"
        title="Table"
        aria-haspopup="true"
        aria-expanded={open}
        disabled={disabled}
        onMouseDown={keep}
        onClick={toggle}
      >
        <Icon name="table" size={18} />
        <span>
          Table <Icon name="chevronDown" size={10} />
        </span>
      </button>
      {pos && (
        <div className="swatches table-picker" role="menu" aria-label="Insert table" style={{ top: pos.top, left: pos.left }}>
          <div className="table-picker-label" aria-live="polite">
            {tableSizeLabel(hover)}
          </div>
          <div
            className="table-grid"
            role="grid"
            tabIndex={0}
            aria-label="Choose table size (arrow keys, Enter)"
            style={{ gridTemplateColumns: `repeat(${GRID_COLS}, var(--table-cell))` }}
            onKeyDown={onGridKey}
          >
            {cells}
          </div>
          <button
            role="menuitem"
            className="swatch-clear"
            onMouseDown={keep}
            onClick={() => {
              setPos(null);
              onCustom();
            }}
          >
            Insert table…
          </button>
        </div>
      )}
    </div>
  );
}
