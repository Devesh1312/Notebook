# State machines

Every machine is a **pure** transition function — `(state, event) → (next state, effects)` —
with effects returned as data and executed by a thin runner. Invalid events are
rejected (logged at WARN in Rust, ignored in the UI) and **never panic**; every
machine has a test over all (state × event) pairs.

| # | Machine | Code | Runner | Tests |
|---|---|---|---|---|
| 1 | App lifecycle | `crates/notebook-domain/src/machines/lifecycle.rs` | `src-tauri/src/bootstrap.rs` | exact transition table |
| 2 | Notebook session (open/close a file) | `machines/session.rs` | `crates/notebook-storage-sqlite/src/open.rs` | exhaustive + `fmt_*` integration |
| 3 | Autosave | `machines/autosave.rs` + UI mirror `ui/src/lib/autosave.ts` | `ui/src/editor/useAutosave.ts` | proptest / randomised "never forgets an edit" (both) |
| 4 | Page editor | `ui/src/components/PageCanvas.tsx` (`loading → ready / error`) | same | UI integration |
| 5 | Paste pipeline | `ui/src/editor/pastePipeline.ts` | `ContainerEditor` | exhaustive + async runner tests |
| 6 | Image asset (store → renditions) | `ImageService::import` (`crates/notebook-app/src/services.rs`) | storage actor | `svc_images_*`, `paste_*` |
| 7 | Search | `ui/src/lib/search.ts` | `ui/src/components/SearchBox.tsx` | stale-result cancellation |
| 8 | Theme | `machines/theme.rs` | `src-tauri/src/theme.rs` | exhaustive |
| 9 | Undo (structural) | `ui/src/lib/commandStack.ts` (+ ProseMirror history per editor) | workspace | LIFO / failure / re-entry |
| 10 | Drag & drop | `ui/src/lib/dnd.ts` | `NotebookPane`, `PageList` | exhaustive + validity rules |
| 11 | Inline rename | `ui/src/lib/inlineEdit.ts` | `InlineEdit.tsx` | exhaustive |
| 12 | Recycle-bin item | `machines/recycle.rs` | `PageService`, `SectionService` | terminal state, retention |
| 13 | Automatic backup | `machines/backup.rs` | `src-tauri/src/notebooks.rs::run_backup` | cadence, failure retry |
| 14 | External open (Explorer / 2nd instance) | `machines/external_open.rs` | `notebooks::handle_external` | all paths, terminal states |

## How each state is handled gracefully

| Machine | Failure / unusual states | What the user sees |
|---|---|---|
| Lifecycle | `Recovery` (corrupt settings) | defaults; bad file kept as `settings.json.bak` |
| Lifecycle | `ShuttingDown` timeout | exits after 5 s; UI got 3 s to save first (handshake) |
| Session | `Locked`, `NotFound`, `AccessDenied`, `NotANoteFile`, `Corrupt`, `MigrationFailed` | specific message naming the file; original file untouched |
| Session | `Open(ReadOnlyVersionTooNew)` | banner; editing disabled; file never written |
| Autosave | `RetryWait`, `GaveUp` | "Retrying save…", then "Not saved — Retry"; content kept in crash journal |
| Autosave | `Conflict` | "Changed elsewhere — Keep mine" |
| Page editor | `error` | message + "Try again" |
| Paste | `rejected`, `failed`, `cancelled` | toast with reason; nothing half-inserted |
| Search | `error`, `empty`, stale replies | message; old answers ignored |
| Drag & drop | `over(invalid)` | red outline, drop refused |
| Rename | `invalid`, failed commit | inline error, draft kept |
| Recycle | `Restore` with deleted parent | re-homed to first section / top level |
| Backup | `Failed` | logged, retried next launch; editing never blocked |
| External open | `Rejected` | toast ("not a .note file", "copy of open notebook", …) |

## Notebook session (#2)

```mermaid
stateDiagram-v2
  [*] --> Closed
  Closed --> Opening: OpenRequested
  Opening --> Failed: OpenFailed(reason)
  Opening --> IntegrityCheck: HeaderRead(v ≤ supported)
  Opening --> OpenReadOnly: HeaderRead(v > supported)
  IntegrityCheck --> OpenReadWrite: IntegrityOk (v = supported)
  IntegrityCheck --> Migrating: IntegrityOk (v < supported) / backup first
  IntegrityCheck --> Failed: IntegrityFailed (Corrupt)
  Migrating --> OpenReadWrite: MigrationSucceeded
  Migrating --> Failed: MigrationFailed (rolled back)
  OpenReadWrite --> Closing: CloseRequested / flush
  OpenReadOnly --> Closing: CloseRequested
  Closing --> Closed: FileClosed
  Failed --> Opening: Retry
  Failed --> Closed: Dismiss
```

## Autosave (#3)

```mermaid
stateDiagram-v2
  [*] --> Clean
  Clean --> Dirty: Edited
  Dirty --> Saving: Tick(idle ≥ 600ms or age ≥ 5s) / Flush
  Saving --> Clean: SaveSucceeded
  Saving --> Dirty: SaveSucceeded (edited during save)
  Saving --> RetryWait: SaveFailed (attempt < 5) / crash journal
  Saving --> GaveUp: SaveFailed (attempt = 5) / "Not saved"
  Saving --> Conflict: ConflictDetected
  RetryWait --> Saving: Tick(due) / Flush
  GaveUp --> Saving: Flush (user retry)
  Conflict --> Dirty: ConflictResolved
```

## Paste pipeline (#5)

```mermaid
stateDiagram-v2
  [*] --> idle
  idle --> classifying: read
  classifying --> importing: images(n)
  classifying --> inserting: html / text / url
  classifying --> done: empty
  importing --> importing: imported (k < n)
  importing --> inserting: imported (k = n)
  importing --> rejected: rejected(reason)
  importing --> failed: failed
  importing --> cancelled: cancel
  inserting --> done: inserted
```
