// State machine #7 — search as you type.
//
//   idle ─input(q)─▶ debouncing ─due─▶ querying(gen) ─results(gen)─▶ results | empty
//                                         └─failed(gen)─▶ error
//   any ─input─▶ debouncing (new generation: late answers are ignored)
//   any ─clear─▶ idle
//
// Generations make stale responses harmless: a reply whose gen ≠ current is dropped.

export type SearchState<R> =
  | { kind: "idle" }
  | { kind: "debouncing"; query: string; gen: number }
  | { kind: "querying"; query: string; gen: number }
  | { kind: "results"; query: string; gen: number; items: R[] }
  | { kind: "empty"; query: string; gen: number }
  | { kind: "error"; query: string; gen: number; message: string };

export type SearchEvent<R> =
  | { type: "input"; query: string }
  | { type: "due" }
  | { type: "results"; gen: number; items: R[] }
  | { type: "failed"; gen: number; message: string }
  | { type: "clear" };

export const SEARCH_DEBOUNCE_MS = 200;

function gen<R>(s: SearchState<R>): number {
  return s.kind === "idle" ? 0 : s.gen;
}

export function searchReducer<R>(s: SearchState<R>, e: SearchEvent<R>): SearchState<R> {
  switch (e.type) {
    case "clear":
      return { kind: "idle" };
    case "input": {
      const q = e.query.trim();
      return q ? { kind: "debouncing", query: q, gen: gen(s) + 1 } : { kind: "idle" };
    }
    case "due":
      return s.kind === "debouncing" ? { kind: "querying", query: s.query, gen: s.gen } : s;
    case "results":
      if (s.kind !== "querying" || e.gen !== s.gen) return s; // stale/cancelled
      return e.items.length
        ? { kind: "results", query: s.query, gen: s.gen, items: e.items }
        : { kind: "empty", query: s.query, gen: s.gen };
    case "failed":
      if (s.kind !== "querying" || e.gen !== s.gen) return s;
      return { kind: "error", query: s.query, gen: s.gen, message: e.message };
  }
}

/** Split a backend snippet (`…[match]…`) into text/highlight runs — rendered as text, never HTML. */
export function snippetRuns(snippet: string): { text: string; mark: boolean }[] {
  const runs: { text: string; mark: boolean }[] = [];
  const re = /\[([^\]]*)\]/g;
  let last = 0;
  for (let m = re.exec(snippet); m; m = re.exec(snippet)) {
    if (m.index > last) runs.push({ text: snippet.slice(last, m.index), mark: false });
    runs.push({ text: m[1] ?? "", mark: true });
    last = m.index + m[0].length;
  }
  if (last < snippet.length) runs.push({ text: snippet.slice(last), mark: false });
  return runs;
}
