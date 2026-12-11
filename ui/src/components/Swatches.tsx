import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { PALETTE, PALETTE_COLUMNS } from "../editor/extensions";
import { loadCustomColors, normaliseHex, rememberCustomColor } from "../lib/customColors";
import { Icon, type IconName } from "./Icon";

/** Chromium's EyeDropper API (WebView2 has it; jsdom and older engines do not). */
interface EyeDropperCtor {
  new (): { open(): Promise<{ sRGBHex: string }> };
}
function eyeDropper(): EyeDropperCtor | undefined {
  return (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;
}

const MARGIN = 8;

interface Props {
  icon: IconName;
  label: string;
  onPick: (c: string) => void;
  onClear?: () => void;
  disabled: boolean;
  colors?: readonly string[];
}

/**
 * Colour dropdown: a 10-column palette grid of round swatches, an optional "None",
 * and a Custom row (recently used custom colours, a colour picker and — where the
 * engine supports it — an eyedropper).
 *
 * The popup is `position: fixed` at the trigger's on-screen position: `.ribbon-body`
 * scrolls horizontally (so it clips overflow), and an absolutely positioned popup
 * would be cut off at the ribbon's bottom edge. It is kept inside the window
 * horizontally. While open, scrolling (e.g. the ribbon itself) or resizing closes
 * it so it never drifts away from its button.
 */
export function Swatches({ icon, label, onPick, onClear, disabled, colors = PALETTE }: Props) {
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const [custom, setCustom] = useState<string[]>([]);
  const open = pos !== null;
  const ref = useRef<HTMLDivElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  const pickerRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setPos(null);
    const close = (e: Event) => {
      // Scrolling inside the popup itself must not close it.
      if (e.type === "scroll" && ref.current?.contains(e.target as Node)) return;
      setPos(null);
    };
    window.addEventListener("mousedown", closeOutside);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", closeOutside);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  // Keep the popup inside the window (it is wider than its button).
  useLayoutEffect(() => {
    const el = popRef.current;
    if (!pos || !el) return;
    const maxLeft = window.innerWidth - el.offsetWidth - MARGIN;
    if (pos.left > maxLeft && maxLeft >= MARGIN) setPos({ ...pos, left: maxLeft });
  }, [pos]);

  const apply = (c: string, remember: boolean) => {
    const n = normaliseHex(c);
    if (!n) return;
    if (remember) setCustom(rememberCustomColor(n));
    onPick(n);
    setPos(null);
  };

  // The native colour input fires `input` while dragging; only `change` commits.
  useEffect(() => {
    const input = pickerRef.current;
    if (!open || !input) return;
    const onChange = () => apply(input.value, true);
    input.addEventListener("change", onChange);
    return () => input.removeEventListener("change", onChange);
  });

  const toggle = () => {
    if (open) return setPos(null);
    const r = btnRef.current?.getBoundingClientRect();
    setCustom(loadCustomColors());
    setPos({ top: r?.bottom ?? 0, left: r?.left ?? 0 });
  };

  const openPicker = () => {
    const input = pickerRef.current;
    if (!input) return;
    if (typeof input.showPicker === "function") {
      try {
        input.showPicker();
        return;
      } catch {
        /* fall back to click() */
      }
    }
    input.click();
  };

  const Dropper = eyeDropper();
  const sampleScreen = async () => {
    if (!Dropper) return;
    setPos(null);
    try {
      const { sRGBHex } = await new Dropper().open();
      const n = normaliseHex(sRGBHex);
      if (n) {
        setCustom(rememberCustomColor(n));
        onPick(n);
      }
    } catch {
      /* cancelled with Esc */
    }
  };

  const keep = (e: ReactMouseEvent) => e.preventDefault(); /* keep editor selection */

  const swatch = (c: string, key: string) => (
    <button
      key={key}
      role="menuitem"
      className="swatch"
      style={{ background: c }}
      title={c}
      aria-label={c}
      onMouseDown={keep}
      onClick={() => apply(c, false)}
    />
  );

  return (
    <div className="swatch-wrap" ref={ref}>
      <button
        ref={btnRef}
        className="ribbon-btn ribbon-btn-small"
        title={label}
        aria-haspopup="true"
        aria-expanded={open}
        disabled={disabled}
        onMouseDown={keep}
        onClick={toggle}
      >
        <Icon name={icon} size={16} />
        <Icon name="chevronDown" size={10} />
      </button>
      {pos && (
        <div ref={popRef} className="swatches" role="menu" aria-label={label} style={{ top: pos.top, left: pos.left }}>
          {onClear && (
            <button
              role="menuitem"
              className="swatch-clear"
              onMouseDown={keep}
              onClick={() => {
                onClear();
                setPos(null);
              }}
            >
              None
            </button>
          )}
          <div className="swatch-grid" style={{ gridTemplateColumns: `repeat(${PALETTE_COLUMNS}, var(--swatch-size))` }}>
            {colors.map((c, i) => swatch(c, `p${i}`))}
          </div>
          <div className="swatch-custom-label">Custom</div>
          {custom.length > 0 && (
            <div className="swatch-grid" style={{ gridTemplateColumns: `repeat(${PALETTE_COLUMNS}, var(--swatch-size))` }}>
              {custom.map((c) => swatch(c, `c${c}`))}
            </div>
          )}
          <div className="swatch-custom-actions">
            <button role="menuitem" className="swatch-action" title="Custom colour…" aria-label="Custom colour" onMouseDown={keep} onClick={openPicker}>
              <Icon name="plusCircle" size={18} />
            </button>
            {Dropper && (
              <button role="menuitem" className="swatch-action" title="Pick a colour from the screen" aria-label="Eyedropper" onMouseDown={keep} onClick={() => void sampleScreen()}>
                <Icon name="eyedropper" size={18} />
              </button>
            )}
            <input ref={pickerRef} type="color" className="swatch-picker" tabIndex={-1} aria-hidden="true" defaultValue={custom[0] ?? "#000000"} />
          </div>
        </div>
      )}
    </div>
  );
}
