// State machine #9 (page level) — undo for structural actions (delete page,
// delete section, move, reorder). Text editing undo lives in each editor
// (ProseMirror history). Command pattern: every entry carries its inverse.

export interface UndoEntry {
  label: string;
  undo: () => Promise<void>;
}

export class CommandStack {
  private entries: UndoEntry[] = [];
  private busy = false;

  constructor(private readonly limit = 50) {}

  push(entry: UndoEntry): void {
    this.entries.push(entry);
    if (this.entries.length > this.limit) this.entries.shift();
  }

  peek(): UndoEntry | undefined {
    return this.entries[this.entries.length - 1];
  }

  get size(): number {
    return this.entries.length;
  }

  /** Undo the latest action. Re-entrancy safe; a failed undo is dropped, not retried. */
  async undo(): Promise<string | null> {
    if (this.busy) return null;
    const e = this.entries.pop();
    if (!e) return null;
    this.busy = true;
    try {
      await e.undo();
      return e.label;
    } finally {
      this.busy = false;
    }
  }

  clear(): void {
    this.entries = [];
  }
}
