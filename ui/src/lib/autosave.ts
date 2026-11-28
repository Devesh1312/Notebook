// State machine #3 — autosave, UI side. Mirrors
// crates/notebook-domain/src/machines/autosave.rs (same states, events,
// effects and policy) so behaviour is identical and tested the same way.

export interface AutosavePolicy {
  debounceMs: number;
  maxWaitMs: number;
  maxAttempts: number;
  backoffBaseMs: number;
}

export const DEFAULT_POLICY: AutosavePolicy = { debounceMs: 600, maxWaitMs: 5000, maxAttempts: 5, backoffBaseMs: 500 };

export function backoffMs(p: AutosavePolicy, attempt: number): number {
  const exp = Math.min(Math.max(attempt - 1, 0), 16);
  return Math.min(p.backoffBaseMs * 2 ** exp, 30_000);
}

export type SaveStatus = "saved" | "saving" | "retrying" | "notSaved" | "conflict";

export type AutosaveState =
  | { kind: "clean" }
  | { kind: "dirty"; firstEdit: number; lastEdit: number }
  | { kind: "saving"; attempt: number; editedDuring: boolean }
  | { kind: "retryWait"; attempt: number; retryAt: number }
  | { kind: "gaveUp"; attempt: number }
  | { kind: "conflict" };

export type AutosaveEvent =
  | { type: "edited"; now: number }
  | { type: "tick"; now: number }
  | { type: "flush" }
  | { type: "saveSucceeded"; now: number }
  | { type: "saveFailed"; now: number }
  | { type: "conflictDetected" }
  | { type: "conflictResolved"; now: number };

export type AutosaveEffect =
  | { type: "startSave" }
  | { type: "writeCrashJournal" }
  | { type: "clearCrashJournal" }
  | { type: "showStatus"; status: SaveStatus };

export type Transition = { state: AutosaveState; effects: AutosaveEffect[] } | { error: string };

const start = (attempt: number): Transition => ({
  state: { kind: "saving", attempt, editedDuring: false },
  effects: [{ type: "startSave" }, { type: "showStatus", status: "saving" }],
});
const stay = (state: AutosaveState, effects: AutosaveEffect[] = []): Transition => ({ state, effects });

export function transition(s: AutosaveState, e: AutosaveEvent, p: AutosavePolicy = DEFAULT_POLICY): Transition {
  switch (s.kind) {
    case "clean":
      if (e.type === "edited") return stay({ kind: "dirty", firstEdit: e.now, lastEdit: e.now });
      if (e.type === "tick" || e.type === "flush") return stay(s);
      break;
    case "dirty":
      if (e.type === "edited") return stay({ kind: "dirty", firstEdit: s.firstEdit, lastEdit: e.now });
      if (e.type === "tick") {
        const idle = e.now - s.lastEdit >= p.debounceMs;
        const tooOld = e.now - s.firstEdit >= p.maxWaitMs;
        return idle || tooOld ? start(1) : stay(s);
      }
      if (e.type === "flush") return start(1);
      break;
    case "saving":
      if (e.type === "edited") return stay({ ...s, editedDuring: true });
      if (e.type === "tick" || e.type === "flush") return stay(s);
      if (e.type === "saveSucceeded")
        return s.editedDuring
          ? stay({ kind: "dirty", firstEdit: e.now, lastEdit: e.now })
          : stay({ kind: "clean" }, [{ type: "clearCrashJournal" }, { type: "showStatus", status: "saved" }]);
      if (e.type === "saveFailed")
        return s.attempt >= p.maxAttempts
          ? stay({ kind: "gaveUp", attempt: s.attempt }, [{ type: "writeCrashJournal" }, { type: "showStatus", status: "notSaved" }])
          : stay({ kind: "retryWait", attempt: s.attempt, retryAt: e.now + backoffMs(p, s.attempt) }, [
              { type: "writeCrashJournal" },
              { type: "showStatus", status: "retrying" },
            ]);
      if (e.type === "conflictDetected")
        return stay({ kind: "conflict" }, [{ type: "writeCrashJournal" }, { type: "showStatus", status: "conflict" }]);
      break;
    case "retryWait":
      if (e.type === "tick") return e.now >= s.retryAt ? start(s.attempt + 1) : stay(s);
      if (e.type === "flush") return start(s.attempt + 1);
      if (e.type === "edited") return stay(s);
      break;
    case "gaveUp":
      if (e.type === "flush") return start(1);
      if (e.type === "edited" || e.type === "tick") return stay(s, e.type === "edited" ? [{ type: "writeCrashJournal" }] : []);
      break;
    case "conflict":
      if (e.type === "conflictResolved") return stay({ kind: "dirty", firstEdit: e.now, lastEdit: e.now });
      if (e.type === "edited" || e.type === "tick" || e.type === "flush") return stay(s);
      break;
  }
  return { error: `autosave: event ${e.type} not valid in state ${s.kind}` };
}
