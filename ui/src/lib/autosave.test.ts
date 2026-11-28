import { describe, expect, it } from "vitest";
import { DEFAULT_POLICY, backoffMs, transition, type AutosaveEvent, type AutosaveState } from "./autosave";

function run(events: AutosaveEvent[], s: AutosaveState = { kind: "clean" }) {
  const effects: string[] = [];
  for (const e of events) {
    const t = transition(s, e);
    if ("error" in t) throw new Error(t.error);
    s = t.state;
    effects.push(...t.effects.map((f) => f.type));
  }
  return { s, effects };
}

describe("SM-AUTOSAVE (machine #3, UI mirror)", () => {
  it("debounces until 600 ms idle", () => {
    const { s, effects } = run([{ type: "edited", now: 0 }, { type: "edited", now: 300 }, { type: "tick", now: 800 }]);
    expect(s.kind).toBe("dirty");
    expect(effects).not.toContain("startSave");
    expect(run([{ type: "tick", now: 900 }], s).s).toEqual({ kind: "saving", attempt: 1, editedDuring: false });
  });

  it("forces a save after 5 s of continuous typing", () => {
    const events: AutosaveEvent[] = Array.from({ length: 51 }, (_, i) => ({ type: "edited", now: i * 100 }));
    events.push({ type: "tick", now: 5000 });
    expect(run(events).s.kind).toBe("saving");
  });

  it("never loses an edit made during a save", () => {
    const { s } = run([{ type: "edited", now: 0 }, { type: "flush" }, { type: "edited", now: 10 }, { type: "saveSucceeded", now: 20 }]);
    expect(s.kind).toBe("dirty");
  });

  it("retries with backoff, then gives up and journals", () => {
    let s: AutosaveState = { kind: "saving", attempt: 1, editedDuring: false };
    let now = 0;
    for (let attempt = 1; attempt < DEFAULT_POLICY.maxAttempts; attempt++) {
      const t = transition(s, { type: "saveFailed", now });
      if ("error" in t) throw new Error();
      expect(t.effects.map((f) => f.type)).toContain("writeCrashJournal");
      expect(t.state).toEqual({ kind: "retryWait", attempt, retryAt: now + backoffMs(DEFAULT_POLICY, attempt) });
      now += backoffMs(DEFAULT_POLICY, attempt);
      s = run([{ type: "tick", now }], t.state).s;
    }
    const { s: last, effects } = run([{ type: "saveFailed", now }], s);
    expect(last.kind).toBe("gaveUp");
    expect(effects).toContain("showStatus");
    expect(run([{ type: "flush" }], last).s).toEqual({ kind: "saving", attempt: 1, editedDuring: false });
  });

  it("conflict path", () => {
    const { s } = run([{ type: "edited", now: 0 }, { type: "flush" }, { type: "conflictDetected" }]);
    expect(s.kind).toBe("conflict");
    expect(run([{ type: "conflictResolved", now: 5 }], s).s.kind).toBe("dirty");
  });

  it("rejects results without a save in flight (never throws)", () => {
    for (const s of [{ kind: "clean" }, { kind: "dirty", firstEdit: 0, lastEdit: 0 }, { kind: "conflict" }] as AutosaveState[]) {
      expect("error" in transition(s, { type: "saveSucceeded", now: 0 })).toBe(true);
      expect("error" in transition(s, { type: "saveFailed", now: 0 })).toBe(true);
    }
  });

  it("random event sequences never reach 'clean' with unsaved edits", () => {
    let seed = 42;
    const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
    const kinds = ["edited", "tick", "flush", "saveSucceeded", "saveFailed", "conflictDetected", "conflictResolved"] as const;
    for (let run = 0; run < 300; run++) {
      let s: AutosaveState = { kind: "clean" };
      let unsaved = false;
      for (let i = 0; i < 100; i++) {
        const type = kinds[Math.floor(rnd() * kinds.length)]!;
        const now = Math.floor(rnd() * 100_000);
        const e = (type === "flush" || type === "conflictDetected" ? { type } : { type, now }) as AutosaveEvent;
        const t = transition(s, e);
        if ("error" in t) continue;
        if (e.type === "edited") unsaved = true;
        if (t.effects.some((f) => f.type === "startSave")) unsaved = false;
        if (t.state.kind === "clean" && s.kind !== "clean") expect(unsaved).toBe(false);
        s = t.state;
      }
    }
  });
});
