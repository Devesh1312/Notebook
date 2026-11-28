// In-app dialogs, toasts and context menus. Native window.prompt/confirm are
// not used: they are unavailable or unstyled in WebView2 and can't be themed.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

// ── Dialogs ────────────────────────────────────────────────

type DialogSpec =
  | { kind: "prompt"; title: string; label: string; initial: string; okLabel: string; validate?: (v: string) => string | null; resolve: (v: string | null) => void }
  | { kind: "confirm"; title: string; message: string; okLabel: string; danger: boolean; resolve: (v: boolean) => void }
  | { kind: "choose"; title: string; options: { id: string; label: string; hint?: string }[]; resolve: (v: string | null) => void };

export interface Dialogs {
  prompt(title: string, label: string, initial?: string, opts?: { okLabel?: string; validate?: (v: string) => string | null }): Promise<string | null>;
  confirm(title: string, message: string, opts?: { okLabel?: string; danger?: boolean }): Promise<boolean>;
  choose(title: string, options: { id: string; label: string; hint?: string }[]): Promise<string | null>;
}

// ── Toasts ─────────────────────────────────────────────────

export interface Toast {
  id: number;
  message: string;
  kind: "info" | "error" | "progress";
  action?: { label: string; run: () => void };
}

export interface Toasts {
  show(message: string, opts?: { kind?: Toast["kind"]; action?: Toast["action"]; ms?: number }): number;
  update(id: number, message: string, kind?: Toast["kind"]): void;
  dismiss(id: number): void;
}

// ── Context menu ───────────────────────────────────────────

export interface MenuItem {
  label: string;
  run?: () => void;
  danger?: boolean;
  disabled?: boolean;
  children?: MenuItem[];
  separator?: boolean;
}

export interface Menus {
  open(e: { clientX: number; clientY: number; preventDefault(): void }, items: MenuItem[]): void;
}

interface Overlays {
  dialogs: Dialogs;
  toasts: Toasts;
  menus: Menus;
}

const Ctx = createContext<Overlays | null>(null);

export function useOverlays(): Overlays {
  const v = useContext(Ctx);
  if (!v) throw new Error("useOverlays outside <OverlayProvider>");
  return v;
}

export function OverlayProvider({ children }: { children: ReactNode }) {
  const [dialog, setDialog] = useState<DialogSpec | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const nextId = useRef(1);

  const dismiss = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);

  const value = useMemo<Overlays>(
    () => ({
      dialogs: {
        prompt: (title, label, initial = "", opts) =>
          new Promise((resolve) =>
            setDialog({ kind: "prompt", title, label, initial, okLabel: opts?.okLabel ?? "OK", ...(opts?.validate ? { validate: opts.validate } : {}), resolve }),
          ),
        confirm: (title, message, opts) =>
          new Promise((resolve) => setDialog({ kind: "confirm", title, message, okLabel: opts?.okLabel ?? "OK", danger: opts?.danger ?? false, resolve })),
        choose: (title, options) => new Promise((resolve) => setDialog({ kind: "choose", title, options, resolve })),
      },
      toasts: {
        show: (message, opts) => {
          const id = nextId.current++;
          const t: Toast = { id, message, kind: opts?.kind ?? "info", ...(opts?.action ? { action: opts.action } : {}) };
          setToasts((ts) => [...ts.slice(-3), t]);
          const ms = opts?.ms ?? (t.kind === "progress" ? 0 : t.kind === "error" ? 8000 : 4500);
          if (ms > 0) setTimeout(() => dismiss(id), ms);
          return id;
        },
        update: (id, message, kind) => {
          setToasts((ts) => ts.map((t) => (t.id === id ? { ...t, message, kind: kind ?? t.kind } : t)));
          if (kind && kind !== "progress") setTimeout(() => dismiss(id), 4500);
        },
        dismiss,
      },
      menus: {
        open: (e, items) => {
          e.preventDefault();
          setMenu({ x: e.clientX, y: e.clientY, items });
        },
      },
    }),
    [dismiss],
  );

  return (
    <Ctx.Provider value={value}>
      {children}
      {dialog && <DialogView spec={dialog} close={() => setDialog(null)} />}
      {menu && <ContextMenu x={menu.x} y={menu.y} items={menu.items} close={() => setMenu(null)} />}
      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.kind}`}>
            {t.kind === "progress" && <span className="spinner" aria-hidden="true" />}
            <span>{t.message}</span>
            {t.action && (
              <button
                className="toast-action"
                onClick={() => {
                  t.action?.run();
                  dismiss(t.id);
                }}
              >
                {t.action.label}
              </button>
            )}
            <button className="toast-close" aria-label="Dismiss" onClick={() => dismiss(t.id)}>
              ×
            </button>
          </div>
        ))}
      </div>
    </Ctx.Provider>
  );
}

function DialogView({ spec, close }: { spec: DialogSpec; close: () => void }) {
  const [value, setValue] = useState(spec.kind === "prompt" ? spec.initial : "");
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);

  const cancel = () => {
    if (spec.kind === "confirm") spec.resolve(false);
    else spec.resolve(null);
    close();
  };
  const ok = () => {
    if (spec.kind === "prompt") {
      const err = spec.validate?.(value) ?? null;
      if (err) return setError(err);
      spec.resolve(value);
    } else if (spec.kind === "confirm") spec.resolve(true);
    close();
  };

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && cancel()}>
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label={spec.title}
        onKeyDown={(e) => {
          if (e.key === "Escape") cancel();
          if (e.key === "Enter" && spec.kind !== "choose") ok();
        }}
      >
        <h2>{spec.title}</h2>
        {spec.kind === "prompt" && (
          <label className="modal-field">
            <span>{spec.label}</span>
            <input ref={input} value={value} maxLength={4096} onChange={(e) => (setValue(e.target.value), setError(null))} aria-invalid={!!error} />
            {error && <span className="modal-error">{error}</span>}
          </label>
        )}
        {spec.kind === "confirm" && <p>{spec.message}</p>}
        {spec.kind === "choose" && (
          <ul className="modal-choices">
            {spec.options.map((o, i) => (
              <li key={o.id}>
                <button
                  autoFocus={i === 0}
                  onClick={() => {
                    spec.resolve(o.id);
                    close();
                  }}
                >
                  <span>{o.label}</span>
                  {o.hint && <small>{o.hint}</small>}
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="modal-actions">
          <button onClick={cancel}>Cancel</button>
          {spec.kind !== "choose" && (
            <button className={spec.kind === "confirm" && spec.danger ? "btn-danger" : "btn-primary"} onClick={ok}>
              {spec.okLabel}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

function ContextMenu({ x, y, items, close }: { x: number; y: number; items: MenuItem[]; close: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });
  const [sub, setSub] = useState<number | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (el) {
      const r = el.getBoundingClientRect();
      setPos({ x: Math.min(x, window.innerWidth - r.width - 8), y: Math.min(y, window.innerHeight - r.height - 8) });
      el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    }
    const onDown = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && close();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("blur", close);
    };
  }, [x, y, close]);

  return (
    <div ref={ref} className="context-menu" role="menu" style={{ left: pos.x, top: pos.y }}>
      {items.map((it, i) =>
        it.separator ? (
          <hr key={i} />
        ) : (
          <div key={i} className="menu-row" onMouseEnter={() => setSub(it.children ? i : null)}>
            <button
              role="menuitem"
              disabled={it.disabled}
              className={it.danger ? "danger" : ""}
              onClick={() => {
                if (it.children) return setSub(i);
                close();
                it.run?.();
              }}
            >
              {it.label}
              {it.children && <span className="menu-arrow">›</span>}
            </button>
            {it.children && sub === i && (
              <div className="context-menu submenu" role="menu">
                {it.children.map((c, j) => (
                  <button
                    key={j}
                    role="menuitem"
                    disabled={c.disabled}
                    onClick={() => {
                      close();
                      c.run?.();
                    }}
                  >
                    {c.label}
                  </button>
                ))}
              </div>
            )}
          </div>
        ),
      )}
    </div>
  );
}
