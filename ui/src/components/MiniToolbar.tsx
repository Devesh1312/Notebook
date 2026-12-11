import type { Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { FONT_FAMILIES, FONT_SIZES } from "../editor/extensions";
import { chooseTypingFont } from "../editor/fonts";
import { DEFAULT_FONT_SIZE_PT } from "../lib/typingFont";
import { placeToolbar, stepFontSize, type Rect } from "../lib/miniToolbar";
import { Icon, type IconName } from "./Icon";
import { useMarks } from "./Ribbon";
import { Swatches } from "./Swatches";

const keep = (e: ReactMouseEvent) => e.preventDefault(); /* keep editor selection */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta"]);

function hasTextSelection(editor: Editor): boolean {
  const s = editor.state.selection;
  return editor.isEditable && !s.empty && s instanceof TextSelection;
}

/** Viewport rect of the current selection, or null if it cannot be measured / is off-screen. */
function selectionRect(editor: Editor): Rect | null {
  try {
    const { from, to } = editor.state.selection;
    const a = editor.view.coordsAtPos(from);
    const b = editor.view.coordsAtPos(to);
    const r = { top: Math.min(a.top, b.top), bottom: Math.max(a.bottom, b.bottom), left: a.top <= b.top ? a.left : b.left, right: Math.max(a.right, b.right) };
    if (r.bottom < 0 || r.top > window.innerHeight) return null;
    return r;
  } catch {
    return null;
  }
}

function MiniBtn({ icon, label, onClick, pressed }: { icon: IconName; label: string; onClick: () => void; pressed?: boolean | undefined }) {
  return (
    <button className="ribbon-btn ribbon-btn-small" title={label} aria-label={label} aria-pressed={pressed} onMouseDown={keep} onClick={onClick}>
      <Icon name={icon} size={16} />
    </button>
  );
}

/**
 * Floating formatting toolbar shown just above a text selection made with the mouse
 * (drag or double-click), like a "mini toolbar". It hides when the selection
 * collapses, on typing, on a new click in the editor, or when focus leaves both the
 * editor and the toolbar. Positioned `fixed` and repositioned on scroll/resize and
 * after every edit (formatting can move the text).
 */
export function MiniToolbar({ editor }: { editor: Editor | null }) {
  const [visible, setVisible] = useState(false);
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const barRef = useRef<HTMLDivElement>(null);
  const m = useMarks(editor);

  // Show / hide.
  useEffect(() => {
    setVisible(false);
    if (!editor || editor.isDestroyed) return;
    const dom = editor.view.dom;
    let downInEditor = false;
    let timer: number | undefined;
    const onDown = () => {
      downInEditor = true;
      setVisible(false);
    };
    const onUp = () => {
      if (!downInEditor) return;
      downInEditor = false;
      // Let ProseMirror settle the (double-click) selection first.
      window.clearTimeout(timer);
      timer = window.setTimeout(() => !editor.isDestroyed && setVisible(hasTextSelection(editor)), 0);
    };
    const onKey = (e: KeyboardEvent) => {
      if (MODIFIERS.has(e.key) || e.ctrlKey || e.metaKey) return; // shortcuts keep it
      setVisible(false);
    };
    const onWindowDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!dom.contains(t) && !barRef.current?.contains(t)) setVisible(false);
    };
    const onSelection = () => !hasTextSelection(editor) && setVisible(false);
    const onBlur = ({ event }: { event: FocusEvent }) => {
      const to = event.relatedTarget as Node | null;
      if (!to || !barRef.current?.contains(to)) setVisible(false);
    };
    dom.addEventListener("mousedown", onDown);
    dom.addEventListener("keydown", onKey);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("mousedown", onWindowDown);
    editor.on("selectionUpdate", onSelection);
    editor.on("blur", onBlur);
    return () => {
      window.clearTimeout(timer);
      dom.removeEventListener("mousedown", onDown);
      dom.removeEventListener("keydown", onKey);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("mousedown", onWindowDown);
      editor.off("selectionUpdate", onSelection);
      editor.off("blur", onBlur);
    };
  }, [editor]);

  // Position.
  const place = useCallback(() => {
    const bar = barRef.current;
    if (!editor || editor.isDestroyed || !bar) return;
    const sel = selectionRect(editor);
    if (!sel) return setPos(null);
    setPos(placeToolbar(sel, { w: bar.offsetWidth, h: bar.offsetHeight }, { w: window.innerWidth, h: window.innerHeight }));
  }, [editor]);

  useLayoutEffect(() => {
    if (!visible || !editor) return setPos(null);
    place();
    const onScroll = (e: Event) => !barRef.current?.contains(e.target as Node) && place();
    editor.on("transaction", place);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", place);
    return () => {
      editor.off("transaction", place);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", place);
    };
  }, [visible, editor, place]);

  if (!visible || !editor || !m) return null;
  const chain = () => editor.chain().focus();

  /** Applies a font pick and remembers it as the typing font, so new text keeps it. */
  const pickFamily = (f: string) => {
    chooseTypingFont({ family: f });
    if (f) chain().setFontFamily(f).run();
    else chain().unsetFontFamily().run();
  };
  const pickSize = (s: string) => {
    chooseTypingFont({ size: s });
    if (s) chain().setFontSize(`${s}pt`).run();
    else chain().unsetFontSize().run();
  };
  const grow = (dir: 1 | -1) => {
    const next = stepFontSize(FONT_SIZES, m.size, dir);
    if (next) chain().setFontSize(`${next}pt`).run();
  };

  return (
    <div
      ref={barRef}
      className="mini-toolbar"
      role="toolbar"
      aria-label="Formatting"
      style={pos ? { top: pos.top, left: pos.left } : { visibility: "hidden", top: 0, left: 0 }}
    >
      <div className="mini-row">
        <select
          className="ribbon-select mini-font"
          aria-label="Font"
          value={m.font}
          onChange={(e) => pickFamily(e.target.value)}
        >
          <option value="">Default font</option>
          {FONT_FAMILIES.map((f) => (
            <option key={f} value={f} style={{ fontFamily: f }}>
              {f}
            </option>
          ))}
        </select>
        <select
          className="ribbon-select mini-size"
          aria-label="Font size"
          value={m.size}
          onChange={(e) => pickSize(e.target.value)}
        >
          <option value="">{DEFAULT_FONT_SIZE_PT}</option>
          {FONT_SIZES.map((s) => (
            <option key={s} value={s}>
              {s}
            </option>
          ))}
        </select>
        <MiniBtn icon="fontGrow" label="Grow font" onClick={() => grow(1)} />
        <MiniBtn icon="fontShrink" label="Shrink font" onClick={() => grow(-1)} />
      </div>
      <div className="mini-row">
        <MiniBtn icon="bold" label="Bold" pressed={m.bold} onClick={() => chain().toggleBold().run()} />
        <MiniBtn icon="italic" label="Italic" pressed={m.italic} onClick={() => chain().toggleItalic().run()} />
        <MiniBtn icon="underline" label="Underline" pressed={m.underline} onClick={() => chain().toggleUnderline().run()} />
        <MiniBtn icon="strike" label="Strikethrough" pressed={m.strike} onClick={() => chain().toggleStrike().run()} />
        <span className="mini-sep" />
        <Swatches icon="highlight" label="Highlight" disabled={false} onPick={(c) => chain().setHighlight({ color: c }).run()} onClear={() => chain().unsetHighlight().run()} />
        <Swatches icon="color" label="Font color" disabled={false} onPick={(c) => chain().setColor(c).run()} onClear={() => chain().unsetColor().run()} />
        <span className="mini-sep" />
        <MiniBtn icon="alignLeft" label="Align left" pressed={m.left} onClick={() => chain().setTextAlign("left").run()} />
        <MiniBtn icon="alignCenter" label="Center" pressed={m.center} onClick={() => chain().setTextAlign("center").run()} />
        <MiniBtn icon="alignRight" label="Align right" pressed={m.right} onClick={() => chain().setTextAlign("right").run()} />
        <MiniBtn icon="alignJustify" label="Justify" pressed={m.justify} onClick={() => chain().setTextAlign("justify").run()} />
      </div>
    </div>
  );
}
