// Drives the autosave machine (#3) for one container: ticks, executes effects.

import { useCallback, useEffect, useRef, useState } from "react";
import { transition, type AutosaveEvent, type AutosaveState, type SaveStatus } from "../lib/autosave";

export type SaveOutcome = "ok" | "conflict" | "failed";

export interface AutosaveIo {
  save: () => Promise<SaveOutcome>;
  journal: () => void;
  log: (msg: string) => void;
}

const TICK_MS = 200;

export function useAutosave(io: AutosaveIo) {
  const state = useRef<AutosaveState>({ kind: "clean" });
  const ioRef = useRef(io);
  ioRef.current = io;
  const [status, setStatus] = useState<SaveStatus>("saved");
  const waiters = useRef<(() => void)[]>([]);

  const dispatch = useCallback((e: AutosaveEvent) => {
    const t = transition(state.current, e);
    if ("error" in t) {
      ioRef.current.log(t.error);
      return;
    }
    state.current = t.state;
    if (t.state.kind === "clean" || t.state.kind === "gaveUp" || t.state.kind === "conflict") {
      waiters.current.splice(0).forEach((w) => w());
    }
    for (const fx of t.effects) {
      switch (fx.type) {
        case "startSave":
          void ioRef.current.save().then(
            (r) =>
              dispatch(
                r === "ok"
                  ? { type: "saveSucceeded", now: Date.now() }
                  : r === "conflict"
                    ? { type: "conflictDetected" }
                    : { type: "saveFailed", now: Date.now() },
              ),
            () => dispatch({ type: "saveFailed", now: Date.now() }),
          );
          break;
        case "writeCrashJournal":
          ioRef.current.journal();
          break;
        case "clearCrashJournal":
          break; // the backend clears the journal on a successful save
        case "showStatus":
          setStatus(fx.status);
          break;
      }
    }
  }, []);

  useEffect(() => {
    const t = setInterval(() => dispatch({ type: "tick", now: Date.now() }), TICK_MS);
    return () => clearInterval(t);
  }, [dispatch]);

  const edited = useCallback(() => {
    dispatch({ type: "edited", now: Date.now() });
    setStatus((s) => (s === "saved" ? "saving" : s));
  }, [dispatch]);

  /** Save now; resolves once clean (or when saving gives up). */
  const flush = useCallback(() => {
    if (state.current.kind === "clean") return Promise.resolve();
    const p = new Promise<void>((resolve) => {
      waiters.current.push(resolve);
      setTimeout(resolve, 5000); // never hang shutdown
    });
    dispatch({ type: "flush" });
    return p;
  }, [dispatch]);

  const resolveConflict = useCallback(() => dispatch({ type: "conflictResolved", now: Date.now() }), [dispatch]);
  const isDirty = () => state.current.kind !== "clean";

  return { status, edited, flush, resolveConflict, isDirty };
}
