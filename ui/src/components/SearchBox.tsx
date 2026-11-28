// Ctrl+E — search all open notebooks (machine #7).

import { useEffect, useReducer, useRef, useState } from "react";
import type { SearchHit } from "../api/types";
import { SEARCH_DEBOUNCE_MS, searchReducer, snippetRuns, type SearchState } from "../lib/search";
import { useWs } from "../state/workspace";
import { Icon } from "./Icon";

export const FOCUS_SEARCH_EVENT = "notebook:focus-search";

export function SearchBox() {
  const ws = useWs();
  const [state, send] = useReducer(searchReducer<SearchHit>, { kind: "idle" } as SearchState<SearchHit>);
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [cursor, setCursor] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const focus = () => {
      input.current?.focus();
      input.current?.select();
      setOpen(true);
    };
    window.addEventListener(FOCUS_SEARCH_EVENT, focus);
    return () => window.removeEventListener(FOCUS_SEARCH_EVENT, focus);
  }, []);

  useEffect(() => {
    if (state.kind !== "debouncing") return;
    const t = setTimeout(() => send({ type: "due" }), SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(t);
  }, [state]);

  useEffect(() => {
    if (state.kind !== "querying") return;
    const gen = state.gen;
    ws.api.search(state.query).then(
      (items) => send({ type: "results", gen, items }),
      (e: unknown) => send({ type: "failed", gen, message: (e as { message?: string }).message ?? "Search failed" }),
    );
  }, [state, ws.api]);

  // Results go stale when content changes; re-run the current query.
  useEffect(() => {
    if (text.trim()) send({ type: "input", query: text });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ws.contentVersion]);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  const items = state.kind === "results" ? state.items : [];
  const go = (h: SearchHit) => {
    setOpen(false);
    void ws.navigate(h.notebookId, h.sectionId, h.pageId);
  };

  return (
    <div className="search" ref={box}>
      <Icon name="search" size={16} />
      <input
        ref={input}
        aria-label="Search notebooks (Ctrl+E)"
        placeholder="Search (Ctrl+E)"
        value={text}
        maxLength={500}
        onFocus={() => setOpen(true)}
        onChange={(e) => {
          setText(e.target.value);
          setCursor(0);
          setOpen(true);
          send({ type: "input", query: e.target.value });
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            setOpen(false);
            input.current?.blur();
          }
          if (e.key === "ArrowDown") setCursor((c) => Math.min(c + 1, items.length - 1));
          if (e.key === "ArrowUp") setCursor((c) => Math.max(c - 1, 0));
          if (e.key === "Enter" && items[cursor]) go(items[cursor]);
        }}
      />
      {open && state.kind !== "idle" && (
        <div className="search-results" role="listbox" aria-label="Search results">
          {(state.kind === "debouncing" || state.kind === "querying") && <div className="search-status">Searching…</div>}
          {state.kind === "empty" && <div className="search-status">No matches for “{state.query}”.</div>}
          {state.kind === "error" && <div className="search-status error">{state.message}</div>}
          {items.map((h, i) => (
            <button
              key={`${h.notebookId}:${h.pageId}`}
              role="option"
              aria-selected={i === cursor}
              className="search-hit"
              onMouseEnter={() => setCursor(i)}
              onClick={() => go(h)}
            >
              <span className="search-hit-title">{h.title}</span>
              <span className="search-hit-where">{h.notebookName}</span>
              <span className="search-hit-snippet">
                {snippetRuns(h.snippet).map((r, j) => (r.mark ? <mark key={j}>{r.text}</mark> : <span key={j}>{r.text}</span>))}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
