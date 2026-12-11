import type { Editor } from "@tiptap/core";
import { useEditorState } from "@tiptap/react";
import { useRef, useState, type ReactNode } from "react";
import { FONT_FAMILIES, FONT_SIZES } from "../editor/extensions";
import { chooseTypingFont } from "../editor/fonts";
import { DEFAULT_FONT_SIZE_PT } from "../lib/typingFont";
import { removeTags, toggleTag } from "../editor/tags";
import { normaliseUrlInput } from "../lib/links";
import { IMAGE_TYPES } from "../lib/paste";
import type { PageSort } from "../lib/tree";
import { useWs } from "../state/workspace";
import { useOverlays } from "../ui/overlays";
import { Icon, type IconName } from "./Icon";
import { SearchBox } from "./SearchBox";
import { TablePicker } from "./TablePicker";
import { canTableAction, runTableAction, TABLE_ACTIONS, type TableGroup } from "../editor/tableCommands";
import { parseTableSize, tableSizeError, type TableSize } from "../lib/tableSize";
import { clampImageWidth, MAX_IMAGE_WIDTH, MIN_IMAGE_WIDTH, parseImageWidth, stepImageWidth } from "../lib/imageSize";
import { Swatches } from "./Swatches";

type Tab = "File" | "Home" | "Insert" | "View" | "Table" | "Picture" | "Help";

export function Ribbon() {
  const ws = useWs();
  const ed = ws.activeEditor && !ws.activeEditor.isDestroyed ? ws.activeEditor : null;
  const ctx = useEditorState({
    editor: ed,
    selector: ({ editor }) =>
      editor ? { inTable: editor.isActive("table"), onImage: editor.isActive("image") } : { inTable: false, onImage: false },
  }) ?? { inTable: false, onImage: false };
  const [tab, setTab] = useState<Tab>("Home");
  const tabs: Tab[] = ["File", "Home", "Insert", "View", ...(ctx.inTable ? (["Table"] as Tab[]) : []), ...(ctx.onImage ? (["Picture"] as Tab[]) : []), "Help"];
  const shown = tabs.includes(tab) ? tab : "Home";

  return (
    <header className="ribbon">
      <div className="ribbon-tabs" role="tablist" aria-label="Ribbon">
        {tabs.map((t) => (
          <button
            key={t}
            role="tab"
            aria-selected={shown === t}
            className={`ribbon-tab${t === "File" ? " ribbon-tab-file" : ""}${t === "Table" || t === "Picture" ? " ribbon-tab-context" : ""}`}
            onClick={() => setTab(t)}
          >
            {t}
          </button>
        ))}
        <div className="ribbon-spacer" />
        <SearchBox />
      </div>
      <div className="ribbon-body" role="tabpanel" aria-label={shown}>
        {shown === "File" && <FileTab />}
        {shown === "Home" && <HomeTab editor={ed} />}
        {shown === "Insert" && <InsertTab editor={ed} />}
        {shown === "View" && <ViewTab />}
        {shown === "Table" && ed && <TableTab editor={ed} />}
        {shown === "Picture" && ed && <PictureTab editor={ed} />}
        {shown === "Help" && <HelpTab />}
      </div>
    </header>
  );
}

function Group({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="ribbon-group" role="group" aria-label={label}>
      <div className="ribbon-group-items">{children}</div>
      <div className="ribbon-group-label">{label}</div>
    </div>
  );
}

interface BtnProps {
  icon: IconName;
  label: string;
  onClick?: (() => void) | undefined;
  pressed?: boolean | undefined;
  disabled?: boolean | undefined;
  small?: boolean;
  shortcut?: string;
}

function Btn({ icon, label, onClick, pressed, disabled, small, shortcut }: BtnProps) {
  return (
    <button
      className={`ribbon-btn${small ? " ribbon-btn-small" : ""}`}
      onClick={onClick}
      disabled={disabled}
      aria-pressed={pressed}
      title={shortcut ? `${label} (${shortcut})` : label}
      onMouseDown={(e) => e.preventDefault() /* keep editor selection */}
    >
      <Icon name={icon} size={small ? 16 : 18} />
      {!small && <span>{label}</span>}
    </button>
  );
}

export function useMarks(editor: Editor | null) {
  return (
    useEditorState({
      editor,
      selector: ({ editor: e }) =>
        e
          ? {
              bold: e.isActive("bold"),
              italic: e.isActive("italic"),
              underline: e.isActive("underline"),
              strike: e.isActive("strike"),
              sub: e.isActive("subscript"),
              sup: e.isActive("superscript"),
              bullet: e.isActive("bulletList"),
              ordered: e.isActive("orderedList"),
              task: e.isActive("taskList"),
              h1: e.isActive("heading", { level: 1 }),
              h2: e.isActive("heading", { level: 2 }),
              h3: e.isActive("heading", { level: 3 }),
              quote: e.isActive("blockquote"),
              code: e.isActive("codeBlock"),
              left: e.isActive({ textAlign: "left" }),
              center: e.isActive({ textAlign: "center" }),
              right: e.isActive({ textAlign: "right" }),
              justify: e.isActive({ textAlign: "justify" }),
              font: (e.getAttributes("textStyle")["fontFamily"] as string | undefined) ?? "",
              size: ((e.getAttributes("textStyle")["fontSize"] as string | undefined) ?? "").replace("pt", ""),
              tag: ((e.getAttributes("paragraph")["tag"] ?? e.getAttributes("heading")["tag"]) as string | undefined) ?? "",
              editable: e.isEditable,
            }
          : null,
    }) ?? null
  );
}

export function HomeTab({ editor }: { editor: Editor | null }) {
  const ws = useWs();
  const { toasts, menus, dialogs } = useOverlays();
  const m = useMarks(editor);
  const off = !editor || !m?.editable;
  const chain = () => editor!.chain().focus();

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

  const clipboard = async (kind: "cut" | "copy" | "paste") => {
    if (!editor) return;
    editor.commands.focus();
    if (kind === "paste") {
      toasts.show("Use Ctrl+V to paste (or Ctrl+Shift+V for plain text).");
      return;
    }
    document.execCommand(kind);
  };

  return (
    <>
      <Group label="Clipboard">
        <Btn icon="paste" label="Paste" onClick={() => void clipboard("paste")} disabled={off} shortcut="Ctrl+V" />
        <div className="ribbon-stack">
          <Btn small icon="cut" label="Cut" onClick={() => void clipboard("cut")} disabled={off} shortcut="Ctrl+X" />
          <Btn small icon="copy" label="Copy" onClick={() => void clipboard("copy")} disabled={!editor} shortcut="Ctrl+C" />
        </div>
      </Group>
      <Group label="Basic Text">
        <div className="ribbon-rows">
          <div className="ribbon-row">
            <select
              className="ribbon-select font-select"
              aria-label="Font"
              disabled={off}
              value={m?.font ?? ""}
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
              className="ribbon-select size-select"
              aria-label="Font size"
              disabled={off}
              value={m?.size ?? ""}
              onChange={(e) => pickSize(e.target.value)}
            >
              <option value="">{DEFAULT_FONT_SIZE_PT}</option>
              {FONT_SIZES.map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
            <Btn small icon="list" label="Bullets" pressed={m?.bullet} disabled={off} onClick={() => chain().toggleBulletList().run()} shortcut="Ctrl+Shift+8" />
            <Btn small icon="numbered" label="Numbering" pressed={m?.ordered} disabled={off} onClick={() => chain().toggleOrderedList().run()} shortcut="Ctrl+Shift+7" />
            <Btn small icon="outdent" label="Decrease indent" disabled={off} onClick={() => chain().liftListItem(editor!.isActive("taskItem") ? "taskItem" : "listItem").run()} shortcut="Shift+Tab" />
            <Btn small icon="indent" label="Increase indent" disabled={off} onClick={() => chain().sinkListItem(editor!.isActive("taskItem") ? "taskItem" : "listItem").run()} shortcut="Tab" />
          </div>
          <div className="ribbon-row">
            <Btn small icon="bold" label="Bold" pressed={m?.bold} disabled={off} onClick={() => chain().toggleBold().run()} shortcut="Ctrl+B" />
            <Btn small icon="italic" label="Italic" pressed={m?.italic} disabled={off} onClick={() => chain().toggleItalic().run()} shortcut="Ctrl+I" />
            <Btn small icon="underline" label="Underline" pressed={m?.underline} disabled={off} onClick={() => chain().toggleUnderline().run()} shortcut="Ctrl+U" />
            <Btn small icon="strike" label="Strikethrough" pressed={m?.strike} disabled={off} onClick={() => chain().toggleStrike().run()} shortcut="Ctrl+Shift+S" />
            <Btn small icon="sub" label="Subscript" pressed={m?.sub} disabled={off} onClick={() => chain().toggleSubscript().run()} shortcut="Ctrl+," />
            <Btn small icon="sup" label="Superscript" pressed={m?.sup} disabled={off} onClick={() => chain().toggleSuperscript().run()} shortcut="Ctrl+." />
            <Swatches icon="highlight" label="Highlight" disabled={off} onPick={(c) => chain().setHighlight({ color: c }).run()} onClear={() => chain().unsetHighlight().run()} />
            <Swatches icon="color" label="Font color" disabled={off} onPick={(c) => chain().setColor(c).run()} onClear={() => chain().unsetColor().run()} />
            <Btn small icon="clear" label="Clear formatting" disabled={off} onClick={() => chain().unsetAllMarks().clearNodes().run()} shortcut="Ctrl+Shift+N" />
            <Btn small icon="alignLeft" label="Align left" pressed={m?.left} disabled={off} onClick={() => chain().setTextAlign("left").run()} shortcut="Ctrl+Shift+L" />
            <Btn small icon="alignCenter" label="Center" pressed={m?.center} disabled={off} onClick={() => chain().setTextAlign("center").run()} shortcut="Ctrl+Shift+E" />
            <Btn small icon="alignRight" label="Align right" pressed={m?.right} disabled={off} onClick={() => chain().setTextAlign("right").run()} shortcut="Ctrl+Shift+R" />
          </div>
        </div>
      </Group>
      <Group label="Styles">
        <div className="ribbon-styles">
          <button className={`style-chip h1${m?.h1 ? " on" : ""}`} disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().toggleHeading({ level: 1 }).run()} title="Heading 1 (Ctrl+Alt+1)">Heading 1</button>
          <button className={`style-chip h2${m?.h2 ? " on" : ""}`} disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().toggleHeading({ level: 2 }).run()} title="Heading 2 (Ctrl+Alt+2)">Heading 2</button>
          <button className={`style-chip h3${m?.h3 ? " on" : ""}`} disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().toggleHeading({ level: 3 }).run()} title="Heading 3 (Ctrl+Alt+3)">Heading 3</button>
          <button className="style-chip" disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().setParagraph().run()} title="Normal (Ctrl+Shift+N)">Normal</button>
          <button className={`style-chip quote${m?.quote ? " on" : ""}`} disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().toggleBlockquote().run()}>Quote</button>
          <button className={`style-chip code${m?.code ? " on" : ""}`} disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => chain().toggleCodeBlock().run()}>Code</button>
        </div>
      </Group>
      <Group label="Tags">
        <div className="ribbon-tags">
          {ws.tagDefs.map((d, i) => (
            <button
              key={d.id}
              className={`tag-chip${(d.id === "todo" ? m?.task : m?.tag === d.id) ? " on" : ""}`}
              disabled={off}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => editor && toggleTag(editor, d.id)}
              onContextMenu={(e) =>
                d.id.startsWith("c-") &&
                ws.notebookId &&
                !ws.readOnly &&
                menus.open(e, [
                  {
                    label: `Delete tag "${d.name}"`,
                    danger: true,
                    run: async () => {
                      const nb = ws.notebookId;
                      if (!nb) return;
                      const ok = await dialogs.confirm("Delete tag", `Delete the custom tag "${d.name}"? Notes keep their text; the tag mark is shown as •.`, { okLabel: "Delete", danger: true });
                      if (ok) await ws.api.deleteTag(nb, d.id).then(ws.actions.refreshTree, ws.fail);
                    },
                  },
                ])
              }
              title={(i < 9 ? `${d.name} (Ctrl+${i + 1})` : d.name) + (d.id.startsWith("c-") ? " — right-click to delete" : "")}
            >
              <span style={{ color: d.color }}>{d.icon}</span> {d.name}
            </button>
          ))}
          <button className="tag-chip" disabled={!ws.notebookId || ws.readOnly} onClick={() => void ws.actions.createTag()}>
            + New tag…
          </button>
          <button className="tag-chip" disabled={off} onMouseDown={(e) => e.preventDefault()} onClick={() => editor && removeTags(editor)}>
            Remove tag
          </button>
        </div>
      </Group>
    </>
  );
}

export async function insertLink(editor: Editor, dialogs: ReturnType<typeof useOverlays>["dialogs"]) {
  const current = (editor.getAttributes("link")["href"] as string | undefined) ?? "";
  const raw = await dialogs.prompt("Link", "Address (web page, e-mail or note://page link)", current, {
    okLabel: "OK",
    validate: (v) => (v.trim() === "" || normaliseUrlInput(v) ? null : "Enter a web address (https://…), an e-mail address or a page link."),
  });
  if (raw === null) return;
  const href = normaliseUrlInput(raw);
  const chain = editor.chain().focus().extendMarkRange("link");
  if (!href) return void chain.unsetLink().run();
  if (editor.state.selection.empty && !editor.isActive("link")) {
    editor.chain().focus().insertContent({ type: "text", text: href, marks: [{ type: "link", attrs: { href } }] }).run();
  } else chain.setLink({ href }).run();
}

function InsertTab({ editor }: { editor: Editor | null }) {
  const ws = useWs();
  const { dialogs } = useOverlays();
  const file = useRef<HTMLInputElement>(null);
  const off = !editor || !editor.isEditable;
  const now = new Date();
  const dateStr = now.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
  const timeStr = now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const insertText = (t: string) => editor?.chain().focus().insertContent(t).run();
  const insertTable = ({ rows, cols }: TableSize) => editor?.chain().focus().insertTable({ rows, cols, withHeaderRow: true }).run();

  return (
    <>
      <Group label="Pages">
        <Btn icon="page" label="New Page" onClick={() => void ws.actions.addPage()} disabled={!ws.sectionId || ws.readOnly} shortcut="Ctrl+N" />
        <Btn icon="section" label="New Section" onClick={() => void ws.actions.addSection()} disabled={!ws.notebookId || ws.readOnly} shortcut="Ctrl+T" />
        <Btn icon="folder" label="Section Group" onClick={() => void ws.actions.addGroup()} disabled={!ws.notebookId || ws.readOnly} />
      </Group>
      <Group label="Tables">
        <TablePicker
          disabled={off}
          onInsert={insertTable}
          onCustom={async () => {
            const v = await dialogs.prompt("Insert table", "Columns × rows (e.g. 4 x 6)", "3 x 3", { okLabel: "Insert", validate: tableSizeError });
            const size = v === null ? null : parseTableSize(v);
            if (size) insertTable(size);
          }}
        />
      </Group>
      <Group label="Images">
        <Btn icon="image" label="Picture" disabled={off} onClick={() => file.current?.click()} />
        <input
          ref={file}
          type="file"
          hidden
          multiple
          accept={IMAGE_TYPES.join(",")}
          onChange={(e) => {
            const files = Array.from(e.target.files ?? []);
            e.target.value = "";
            if (!editor || !ws.notebookId || !files.length) return;
            const nb = ws.notebookId;
            void (async () => {
              try {
                const imgs = [];
                for (const f of files) imgs.push(await ws.api.importImage(nb, new Uint8Array(await f.arrayBuffer())));
                editor
                  .chain()
                  .focus()
                  .insertContent(imgs.flatMap((i) => [{ type: "image", attrs: { hash: i.hash, width: Math.min(i.width, 600) } }, { type: "paragraph" }]))
                  .run();
              } catch (err) {
                ws.fail(err);
              }
            })();
          }}
        />
      </Group>
      <Group label="Links">
        <Btn icon="link" label="Link" disabled={off} onClick={() => editor && void insertLink(editor, dialogs)} shortcut="Ctrl+K" />
      </Group>
      <Group label="Time Stamp">
        <div className="ribbon-stack">
          <Btn small icon="calendar" label="Date" disabled={off} onClick={() => insertText(dateStr)} shortcut="Alt+Shift+D" />
          <Btn small icon="clock" label="Time" disabled={off} onClick={() => insertText(timeStr)} shortcut="Alt+Shift+T" />
        </div>
        <Btn icon="calendar" label="Date & Time" disabled={off} onClick={() => insertText(`${dateStr} ${timeStr}`)} shortcut="Alt+Shift+F" />
      </Group>
      <Group label="Symbols">
        <Btn icon="rule" label="Line" disabled={off} onClick={() => editor?.chain().focus().setHorizontalRule().run()} />
      </Group>
    </>
  );
}

function TableTab({ editor }: { editor: Editor }) {
  // Re-render on selection changes so "can this apply here?" stays current.
  useEditorState({ editor, selector: ({ editor: e }) => e.state.selection });
  const groups: TableGroup[] = ["Insert", "Delete", "Format"];
  const off = !editor.isEditable;
  return (
    <>
      {groups.map((g) => (
        <Group key={g} label={g}>
          {TABLE_ACTIONS.filter((a) => a.group === g).map((a) => (
            <Btn key={a.id} icon={a.icon} label={a.label} disabled={!canTableAction(editor, a)} onClick={() => runTableAction(editor, a)} />
          ))}
          {g === "Format" && (
            <Swatches
              icon="fill"
              label="Shading"
              disabled={off}
              onPick={(col) => editor.chain().focus().setCellAttribute("backgroundColor", col).run()}
              onClear={() => editor.chain().focus().setCellAttribute("backgroundColor", null).run()}
            />
          )}
        </Group>
      ))}
    </>
  );
}

function PictureTab({ editor }: { editor: Editor }) {
  const ws = useWs();
  const { dialogs, toasts } = useOverlays();
  const attrs = editor.getAttributes("image") as { hash?: string; alt?: string; rotate?: number };
  const off = !editor.isEditable;

  const copyImage = async () => {
    if (!attrs.hash || !ws.notebookId) return;
    try {
      const { assetUrl } = await import("../lib/links");
      const blob = await (await fetch(assetUrl(ws.notebookId, attrs.hash))).blob();
      const png = blob.type === "image/png" ? blob : await toPng(blob);
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
      toasts.show("Image copied.");
    } catch (e) {
      ws.api.log("warn", `copy image failed: ${String(e)}`);
      toasts.show("The image could not be copied.", { kind: "error" });
    }
  };

  return (
    <>
      <Group label="Picture">
        <Btn icon="rotate" label="Rotate" disabled={off} onClick={() => editor.chain().focus().updateAttributes("image", { rotate: ((attrs.rotate ?? 0) + 90) % 360 || null }).run()} />
        <Btn
          icon="alt"
          label="Alt Text"
          disabled={off}
          onClick={async () => {
            const alt = await dialogs.prompt("Alt text", "Describe the picture (read by screen readers, searchable)", attrs.alt ?? "");
            if (alt !== null) editor.chain().focus().updateAttributes("image", { alt: alt.trim() || null }).run();
          }}
        />
        <Btn icon="copy" label="Copy" onClick={() => void copyImage()} />
        <Btn icon="save" label="Save As…" onClick={() => ws.notebookId && attrs.hash && void ws.api.saveImageAs(ws.notebookId, attrs.hash).catch(ws.fail)} />
        <Btn icon="trash" label="Delete" disabled={off} onClick={() => editor.chain().focus().deleteSelection().run()} />
      </Group>
      <ImageSizeGroup editor={editor} />
    </>
  );
}

/** The selected image's <img>, for its displayed/natural width. */
function selectedImg(editor: Editor): HTMLImageElement | null {
  const dom = editor.view.nodeDOM(editor.state.selection.from);
  return dom instanceof HTMLElement ? dom.querySelector("img") : null;
}

export function ImageSizeGroup({ editor }: { editor: Editor }) {
  const width = useEditorState({ editor, selector: ({ editor: e }) => (e.getAttributes("image")["width"] as number | null | undefined) ?? null });
  const [draft, setDraft] = useState<string | null>(null);
  const off = !editor.isEditable;
  /** Width as shown: the stored width, or the image's displayed width when it has none. */
  const current = () => width ?? (selectedImg(editor)?.offsetWidth || 300);
  const setWidth = (w: number | null) => editor.chain().focus().updateAttributes("image", { width: w }).run();
  const commit = () => {
    if (draft === null) return;
    const w = parseImageWidth(draft);
    setDraft(null);
    if (w !== null && w !== width) setWidth(w);
  };

  return (
    <Group label="Size">
      <label className="ribbon-field">
        <span>Width</span>
        <input
          className="ribbon-select ribbon-number"
          type="number"
          aria-label="Image width (px)"
          min={MIN_IMAGE_WIDTH}
          max={MAX_IMAGE_WIDTH}
          disabled={off}
          value={draft ?? String(width ?? "")}
          placeholder="Auto"
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") commit();
            if (e.key === "Escape") setDraft(null);
          }}
        />
        <span>px</span>
      </label>
      <Btn icon="zoomOut" label="Smaller" disabled={off} onClick={() => setWidth(stepImageWidth(current(), -1))} />
      <Btn icon="zoomIn" label="Larger" disabled={off} onClick={() => setWidth(stepImageWidth(current(), 1))} />
      <Btn icon="expand" label="Original size" disabled={off} onClick={() => setWidth(clampImageWidth(selectedImg(editor)?.naturalWidth || current()))} />
    </Group>
  );
}

async function toPng(blob: Blob): Promise<Blob> {
  const bmp = await createImageBitmap(blob);
  const canvas = new OffscreenCanvas(bmp.width, bmp.height);
  canvas.getContext("2d")?.drawImage(bmp, 0, 0);
  return canvas.convertToBlob({ type: "image/png" });
}

function ViewTab() {
  const ws = useWs();
  const mode = ws.app?.theme.mode ?? "system";
  const sorts: { id: PageSort; label: string }[] = [
    { id: "custom", label: "Custom" },
    { id: "title", label: "Title" },
    { id: "created", label: "Created" },
    { id: "modified", label: "Modified" },
  ];
  return (
    <>
      <Group label="Theme">
        <Btn icon="system" label="System" pressed={mode === "system"} onClick={() => void ws.actions.setThemeMode("system")} />
        <Btn icon="sun" label="Light" pressed={mode === "light"} onClick={() => void ws.actions.setThemeMode("light")} />
        <Btn icon="moon" label="Dark" pressed={mode === "dark"} onClick={() => void ws.actions.setThemeMode("dark")} />
      </Group>
      <Group label="Zoom">
        <Btn icon="zoomOut" label="Zoom Out" onClick={() => ws.setZoom(ws.zoom - 0.1)} shortcut="Ctrl+-" />
        <Btn icon="zoomIn" label="Zoom In" onClick={() => ws.setZoom(ws.zoom + 0.1)} shortcut="Ctrl+=" />
        <Btn icon="search" label={`${Math.round(ws.zoom * 100)}%`} onClick={() => ws.setZoom(1)} />
      </Group>
      <Group label="Views">
        <Btn icon="expand" label="Full Page" pressed={ws.fullPage} onClick={() => ws.setFullPage(!ws.fullPage)} shortcut="F11" />
        <Btn icon="tag" label="Tags" pressed={ws.panel === "tags"} onClick={() => ws.setPanel(ws.panel === "tags" ? "none" : "tags")} />
        <Btn icon="trash" label="Recycle Bin" pressed={ws.panel === "recycle"} onClick={() => ws.setPanel(ws.panel === "recycle" ? "none" : "recycle")} />
      </Group>
      <Group label="Sort pages">
        <div className="ribbon-stack">
          {sorts.map((s) => (
            <label key={s.id} className="ribbon-radio">
              <input type="radio" name="sort" checked={ws.pageSort === s.id} onChange={() => ws.setPageSort(s.id)} /> {s.label}
            </label>
          ))}
        </div>
      </Group>
    </>
  );
}

function FileTab() {
  const ws = useWs();
  const app = ws.app;
  return (
    <>
      <Group label="Notebooks">
        <Btn icon="notebook" label="New" onClick={() => void ws.actions.newNotebook()} />
        <Btn icon="open" label="Open" onClick={() => void ws.actions.openNotebook()} />
        <Btn icon="close" label="Close" disabled={!ws.notebookId} onClick={() => ws.notebookId && void ws.actions.closeNotebook(ws.notebookId)} />
        <Btn icon="text" label="Rename" disabled={!ws.notebookId || ws.readOnly} onClick={() => ws.notebookId && void ws.actions.renameNotebook(ws.notebookId)} />
      </Group>
      <Group label="Recent">
        <ul className="recent-list">
          {(app?.recent ?? []).slice(0, 5).map((p) => (
            <li key={p}>
              <button title={p} onClick={() => void ws.actions.openRecent(p)}>
                {p.split(/[\\/]/).pop()}
              </button>
            </li>
          ))}
          {!app?.recent.length && <li className="muted">No recent notebooks</li>}
        </ul>
      </Group>
      <Group label="Print">
        <Btn icon="print" label="Print Page" disabled={!ws.page} onClick={() => window.print()} shortcut="Ctrl+P" />
      </Group>
      <Group label="Folders">
        <div className="ribbon-stack">
          <Btn small icon="folder" label="Notebooks folder" onClick={() => void ws.api.openFolder("notebooks").catch(ws.fail)} />
          <Btn small icon="restore" label="Backups folder" onClick={() => void ws.api.openFolder("backups").catch(ws.fail)} />
        </div>
        <dl className="ribbon-info">
          <dt>Notebook</dt>
          <dd title={ws.notebook?.path}>{ws.notebook?.path ?? "—"}</dd>
          <dt>Location</dt>
          <dd title={app?.notebooksDir}>{app?.notebooksDir}</dd>
        </dl>
      </Group>
    </>
  );
}

const SHORTCUTS: [string, string][] = [
  ["Ctrl+N", "New page"],
  ["Ctrl+Shift+Alt+N", "New subpage"],
  ["Ctrl+T", "New section"],
  ["Ctrl+E", "Search all notebooks"],
  ["Ctrl+F", "Find on page"],
  ["Ctrl+K", "Insert link"],
  ["Ctrl+1 … 6", "Apply tag"],
  ["Ctrl+Alt+1 … 3", "Heading 1 … 3"],
  ["Ctrl+Shift+8 / 7", "Bullets / numbering"],
  ["Ctrl+B / I / U", "Bold / italic / underline"],
  ["Ctrl+Shift+H", "Highlight"],
  ["Ctrl+Shift+L / E / R", "Align left / center / right"],
  ["Ctrl+Shift+N", "Clear formatting"],
  ["Ctrl+Z / Ctrl+Y", "Undo / redo"],
  ["Ctrl+Shift+V", "Paste as plain text"],
  ["Alt+Shift+D / T", "Insert date / time"],
  ["Ctrl+click", "Open link"],
  ["F11", "Full page view"],
  ["Ctrl+= / Ctrl+-", "Zoom in / out (outside text)"],
  ["Ctrl+P", "Print page"],
];

function HelpTab() {
  const ws = useWs();
  return (
    <>
      <Group label="Shortcuts">
        <dl className="shortcut-grid">
          {SHORTCUTS.map(([k, v]) => (
            <div key={k}>
              <dt>{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
      </Group>
      <Group label="About">
        <dl className="ribbon-info">
          <dt>Version</dt>
          <dd>Notebook {ws.app?.version}</dd>
          <dt>Logs</dt>
          <dd title={ws.app?.logsDir}>{ws.app?.logsDir}</dd>
        </dl>
        <Btn small icon="help" label="Open logs folder" onClick={() => void ws.api.openFolder("logs").catch(ws.fail)} />
      </Group>
    </>
  );
}
