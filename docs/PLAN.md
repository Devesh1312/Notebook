# Notebook — OneNote-style offline note app in Rust

## Context
This is a new project. The goal is **Notebook**: an offline desktop note-taking app with no login, laid out like modern OneNote. It stores data in its own `.note` format, saved by default under `Documents\Notebook\`. It needs:
- light and dark themes that follow the system
- paste from the clipboard for text, HTML, URLs and images of any size
- its own icon.

Decisions confirmed with the user:
- **UI stack:** Tauri 2, with a Rust core and a TypeScript web UI.
- **Platforms:** Windows 10/11 first, written so it can move to other OSes. All OS-specific code sits behind traits.
- **File layout:** one `.note` file per notebook, holding its sections, pages and images.
- **v1 scope:** core features only. Ink, encryption, attachments, PDF printouts, audio and OCR are deferred.

Engineering rules from the user:
- SOLID design
- composition instead of inheritance
- loose coupling
- the judgment of an engineer with 15 years' experience
- a regression test suite that must pass every time a feature is added
- a security review
- detailed logging in development
- every state machine listed, with all of its states handled.

---

## 1. Feature list (offline, no login)

**v1 (in scope)**

| Area | Features |
|---|---|
| Organisation | Multiple open notebooks. Section groups (nested). Sections with colours. Pages and subpages (2 levels, as in OneNote). Create, rename, delete, reorder, move and copy, with drag and drop. Sort pages by date or title. |
| Page canvas | OneNote-style free-form canvas: click anywhere to create a text container. Containers can be moved and resized. Page title, plus a created date and time stamp. |
| Rich text | Font family and size. Bold, italic, underline, strikethrough, sub- and superscript. Font colour and highlight. Clear formatting. Styles (Heading 1–6, Normal, Quote, Code). Alignment, indent and outdent. |
| Lists and tables | Bulleted, numbered and checkbox (to-do) lists. Tables: insert, add or delete rows and columns, resize columns, cell shading, header row. |
| Images | Paste (any size), insert from file, drag and drop from Explorer. Resize, rotate 90°, alt text, copy image, save image as. Content-addressed dedup. |
| URLs and links | URLs are detected automatically while typing and pasting. Insert or edit a link (Ctrl+K). Ctrl+click opens it in the system browser. Internal links to other pages and sections (`note://` links). |
| Clipboard | Paste rich HTML (sanitized), plain text, images, image files and URLs. Paste as plain text (Ctrl+Shift+V). Copy out as HTML + plain text, and copy images as images. |
| Tags | To Do, Important, Question, Idea, plus custom tags. A tag summary pane lists all tagged items. |
| Search | Ctrl+E searches every open notebook (SQLite FTS5, ranked, with highlighted snippets). Ctrl+F finds text on the current page. Recent pages list. |
| Safety | Autosave (no Save button, as in OneNote). Undo and redo. Recycle bin (60-day retention). Daily automatic backups (keeps the last 7). Crash recovery. Integrity check when a file is opened. |
| View | System, light or dark theme. Zoom. Full-page view (Ctrl+Shift+F). Collapsible navigation panes. The window remembers its size and position. Built-in spell check from the webview. |
| OS integration | `.note` file association (double-click opens it). Single instance: a second launch passes the file to the running app. Recent notebooks list. |
| Productivity | OneNote-compatible keyboard shortcuts. Insert date or time. Print the current page. |

**Deferred (future):** ink and drawing, password-protected sections, file attachments and PDF printouts, audio, OCR, page templates, page version history, math equations, export to PDF/DOCX, sync. The schema leaves room for these: there are `kind` columns and a versioned format.

---

## 2. Architecture

### 2.1 Workspace layout
```
notebook/
├─ Cargo.toml                      # workspace; shared lints (forbid unsafe, deny unwrap_used)
├─ crates/
│  ├─ notebook-domain/             # entities, value objects, invariants, state machines. No I/O, no deps on others
│  ├─ notebook-app/                # use cases (services) + PORTS (traits). Depends only on domain
│  ├─ notebook-storage-sqlite/     # adapter: .note format (NotebookRepository, BlobStore, SearchIndex)
│  ├─ notebook-media/              # adapter: image sniff/decode/limits/renditions (ImageProcessor)
│  ├─ notebook-platform/           # adapter: clipboard, known folders, theme, URL opener, file lock (per-OS impls)
│  ├─ notebook-sanitize/           # HTML → safe ProseMirror JSON (ammonia + allowlist)
│  └─ notebook-testkit/            # fakes, builders, fixtures, shared contract-test suites
├─ src-tauri/                      # composition root ONLY: wiring + thin #[tauri::command] controllers
├─ ui/                             # Vite + TypeScript + React + TipTap (ProseMirror) + XState
├─ fuzz/                           # cargo-fuzz targets
├─ xtask/                          # `cargo xtask ci|icon|fixtures`
├─ assets/icon/notebook.svg        # icon source
└─ docs/adr/                       # architecture decision records
```

### 2.2 How each principle is applied
- **Single responsibility:** each crate and service does one thing. Examples are `PageService`, `PasteService`, `SearchService`, `AutosaveCoordinator` and `BackupService`. Tauri commands only parse input, call one service and map errors.
- **Open/closed:** paste handling is a `Vec<Box<dyn PasteHandler>>` chain (Image, Files, Html, Url, PlainText). A new clipboard format is a new handler, so existing code doesn't change. The same pattern applies to `Migration` steps and `ExportFormat`.
- **Liskov substitution:** every port has a **shared contract test suite** in `notebook-testkit`. Both the real adapter and the in-memory fake must pass it.
- **Interface segregation:** ports are small, for example `PageReader`, `PageWriter`, `BlobStore`, `SearchIndex`, `Clipboard`, `Clock`, `IdGen`, `UrlOpener`, `KnownFolders`, `ThemeProvider` and `EventSink`. There is no single "god repository".
- **Dependency inversion:** `notebook-app` defines the traits and adapters implement them. `src-tauri/src/wiring.rs` builds the object graph (`Arc<dyn Port>`). It is the only place that names concrete types.
- **Composition, not inheritance:** services hold their dependencies as struct fields, for example `PasteService { handlers, blobs, images, clock, log }`. Behaviour is shared through small traits and decorators, for example `LoggingRepository<R>` and `RetryingRepository<R>`, which wrap a repository to add logging or retries. There are no base-class hierarchies. In the UI, React components are composed and logic lives in hooks and machines.
- **Loose coupling:**
  - The UI only knows a typed API layer, generated with `tauri-specta`, so Rust↔TS types can't drift.
  - The backend pushes changes as domain events (`PageSaved`, `NotebookClosed`, `ThemeChanged`) through `EventSink`. Nothing is called directly.
  - Storage is an **actor**: a single-writer thread per open notebook with a command channel. There are no shared locks across layers.

### 2.3 Key crates
- **Rust:**
  - `tauri 2`, `tauri-plugin-single-instance`, `-window-state`, `-dialog`, `-opener`
  - `rusqlite` (bundled, with FTS5)
  - `image` (with `Limits`), `infer` (magic-byte sniffing)
  - `arboard` (clipboard fallback)
  - `ammonia`
  - `dirs` / the Windows `SHGetKnownFolderPath`, which handles OneDrive-redirected Documents folders
  - `uuid v7`, `sha2`, `thiserror`
  - `tracing`, `tracing-subscriber`, `tracing-appender`
  - `serde`, `specta`
  - Dev only: `proptest`, `insta`, `tempfile`, `criterion`
- **UI:** `@tiptap/*`, `xstate`, `dompurify` (second layer of defence), `vitest`, `@testing-library`, WebdriverIO with `tauri-driver` for end-to-end tests.

---

## 3. The `.note` file format
A `.note` file is a **single SQLite database file** with a custom extension and a custom identifier. It gets ACID transactions, crash safety and incremental writes, and large notebooks don't have to be rewritten on every save. It is the same approach as many professional formats (Apple Photos libraries, Lightroom catalogs).

- **Identity:**
  - `PRAGMA application_id = 0x4E4F5445` ("NOTE"). Files with any other ID are rejected.
  - `PRAGMA user_version = <schema version>`.
  - A `meta` table holds `format_version`, `app_version_created` and `notebook_id`.
- **Durability:**
  - `journal_mode=DELETE` + `synchronous=FULL`, so it stays a true single file with no `-wal`/`-shm` sidecars.
  - `locking_mode=EXCLUSIVE` while open, to stop two processes corrupting the file.
  - `foreign_keys=ON`.
- **Tables:**
  - `notebook(id, name, color, created_at, modified_at)`
  - `section_group(id, parent_id, name, sort_key, deleted_at)`
  - `section(id, group_id, name, color, sort_key, deleted_at)`
  - `page(id, section_id, parent_page_id, level, title, sort_key, created_at, modified_at, deleted_at, rev)`
  - `container(id, page_id, kind['text'|'image'], x, y, width, z, content_json, rev)`: free-form canvas blocks. The content is ProseMirror JSON, **never HTML**.
  - `blob(hash PK sha256, mime, byte_len, width, height, created_at)` + `blob_chunk(hash, idx, data)`: 4 MiB chunks. This allows **images of any size** and streaming writes, and avoids SQLite's 1 GB blob limit.
  - `rendition(hash, max_dim, mime, data)`: cached thumbnails and display-size versions (256 px and 2048 px) for fast rendering.
  - `blob_ref(container_id, hash)`: reference counting, used to remove images nothing points to.
  - `tag_def(id, name, icon, color)` and `tag_use(container_id, node_path, tag_id, done)`.
  - `page_fts`: an FTS5 virtual table (title, body_text) that powers search.
- **Ordering:** fractional `sort_key` strings (LexoRank style), so moving an item doesn't renumber the whole list.
- **Migrations:** an ordered list of `Migration` objects, run inside one transaction. Before a migration, the file is backed up to `*.pre-vN.note`. A file with a newer version than the app supports opens in the **ReadOnly / VersionTooNew** state and is never altered.
- **Locations:**
  - Notebook data: `Documents\Notebook\<Name>.note` by default; the user can change this in settings.
  - Settings: `%APPDATA%\Notebook\settings.json`, written atomically (temp file + rename).
  - Logs: `%LOCALAPPDATA%\Notebook\logs\`.
  - Backups: `Documents\Notebook\Backups\`.

---

## 4. Main flows
- **Paste:**
  1. The UI `paste` event gives the `ClipboardEvent` items. Images and files go to Rust as **raw binary IPC** (`InvokeBody::Raw`, no base64), in chunks of 8 MiB or less.
  2. `PasteService` picks the right handler in priority order: image → files → html → url → text.
  3. Images: format is detected from magic bytes; decoding has limits (dimensions and allocation); the image is hashed into the blob store; renditions are made on a blocking pool; then a `container` is inserted.
  4. HTML: `notebook-sanitize` turns it into allowed ProseMirror nodes. Remote `<img>` tags are **not fetched**, because the app is offline-only; they become a placeholder. Inline `data:` images are imported.
  5. A single URL becomes a link. If `navigator.clipboard` is blocked, the `arboard` fallback reads the OS clipboard (for example, Win+Shift+S screenshots).
- **Image display:** a custom async URI scheme, `note-asset://<notebookId>/<hash>?w=2048`, serves renditions from Rust. It checks the hash format (64 hex characters) and that the notebook is open. The original image is used only for "Save image as" and "Copy".
- **Autosave:** editor changes are debounced (600 ms after the user stops typing, at most 5 s apart). A `SavePage` command goes to the storage actor and one transaction updates the container, page `rev`, FTS row and blob references. A `rev` check (optimistic concurrency) catches stale writes.

---

## 5. UI (OneNote-like)
- **Title bar:** a custom title bar with the app icon, a search box (Ctrl+E) and window controls.
- **Ribbon:** tabs for **File | Home | Insert | View | Help**.
  - Home: clipboard, fonts, paragraph, styles, tags.
  - Insert: table, image, link, date/time.
  - View: theme, zoom, full-page view, navigation toggle.
- **Left navigation:**
  - notebook picker and list
  - **sections pane**: coloured, nested groups, drag and drop
  - **pages pane**: titles with subpage indentation, plus "+ Add page".
- **Canvas:** a scrollable white (or dark) page with a large title, a date line and free-positioned containers.
- **Theme:**
  - The default follows the system: Tauri window theme plus CSS `prefers-color-scheme`, updated live when the OS theme changes.
  - The user can override it with System, Light or Dark (stored in settings).
  - Design tokens are CSS variables, with one token set per theme.
  - WCAG AA contrast is checked in tests.
- **Accessibility:** keyboard navigation, ARIA roles on the tree and lists, visible focus rings.

---

## 6. Icon — "Notebook"
An original design, distinct from OneNote's purple "N" tile:
- a squircle tile with a deep-teal → indigo gradient (`#0E7C7B` → `#3B3FB6`)
- a white notebook page tilted slightly, with three binding rings on the left edge and a folded corner
- a single coral (`#FF7A59`) pen stroke on the page that loops into a lowercase "n".

Source: `assets/icon/notebook.svg` (1024×1024), written by hand. `cargo xtask icon` runs `tauri icon`, which produces `.ico`, `.icns` and PNG sizes (16–512) for the window, taskbar and `.note` file association. A smaller variant (rings and "n" only, no page shadow) is used at 16/32 px so it stays legible.

---

## 7. State machines (complete list)
Every machine is implemented the same way:
- **Rust:** an `enum State` + `enum Event` + a pure `fn transition(&self, Event) -> Result<(State, Vec<Effect>), TransitionError>`.
- **UI:** an XState machine.

Rules for all machines:
- **Effects are data** (Elm/MVU style), which keeps transitions pure and testable.
- Invalid (state, event) pairs return a `TransitionError`, which is logged at WARN and **never panics**.
- Every machine has an exhaustive test over all (state × event) pairs.

| # | Machine | States | Graceful handling |
|---|---|---|---|
| 1 | **App lifecycle** | Starting → LoadingSettings → RestoringSession → Ready → ShuttingDown(Flushing) → Exited; plus Recovery | Corrupt settings: fall back to defaults and keep a `.bak` copy. Flush times out after 5 s: force-checkpoint, then log. |
| 2 | **Notebook session** (per file) | Closed → Opening → IntegrityCheck → Migrating → Open(ReadWrite \| ReadOnly) → Closing → Closed; plus Locked, Corrupt, VersionTooNew, NotFound, AccessDenied | Each error state shows a specific dialog: retry, open read-only, open latest backup, or salvage (`.recover`). |
| 3 | **Page save / autosave** | Clean → Dirty → Debouncing → Saving → Clean; plus SaveFailed → RetryBackoff(n) → Saving; plus Conflict | Up to 5 retries with exponential backoff, then a persistent "Not saved" banner. Edits are kept in memory and in a crash journal (`%LOCALAPPDATA%\Notebook\recovery\`). |
| 4 | **Page editor** | Unloaded → Loading → Editing \| ReadOnly → Unloading; plus LoadError | Switching pages while Dirty flushes the save first. A load error shows an inline error with a retry option. |
| 5 | **Paste pipeline** | Idle → Reading → Classifying → Processing(Sanitize \| Decode \| Store \| Render) → Inserting → Done; plus Rejected(reason), Failed, Cancelled | Progress toast for large images, which the user can cancel. Rejection reasons: unsupported, exceeds limits, corrupt. Plain-text fallback. |
| 6 | **Image asset** | Pending → Streaming(chunk k/n) → Stored → Rendering → Ready; plus Failed | If rendering fails, the image is still stored and shown at original size. Orphan chunks are cleaned up when the file is opened. |
| 7 | **Search** | Idle → Debouncing → Querying → Results \| Empty; plus Error, Cancelled | A new keystroke cancels the query in flight (generation token). FTS syntax is escaped. |
| 8 | **Theme** | FollowSystem(Light\|Dark) \| ForcedLight \| ForcedDark | If OS detection fails, Light is used. |
| 9 | **Undo/redo** | ProseMirror history inside the editor, plus a page-level command stack (Command pattern: move, delete, reorder) | Every command has an `inverse()`. The stack is cleared when the page is unloaded. |
| 10 | **Drag and drop** | Idle → Dragging → Over(target, valid \| invalid) → Dropping → Idle; plus Cancelled(Esc) | Invalid drops are prevented: a section can't go into its own subtree, and a subpage can't go deeper than 2 levels. |
| 11 | **Inline rename** | Viewing → Editing → Validating → Committing → Viewing; plus Invalid | Empty names, names over 255 characters and control characters are rejected. Esc reverts the change. |
| 12 | **Recycle bin item** | Active → Deleted(t) → Restored \| Purged | Items are purged automatically after 60 days when the file opens. Restoring an item whose parent is gone puts it in a "Restored" section. |
| 13 | **Backup** | Idle → Due → Copying (SQLite Online Backup API) → Rotating → Idle; plus Failed | Runs in the background and never blocks editing. On failure it logs a WARN and retries on the next launch. |
| 14 | **External open** (file association / second instance) | Received → Validating → Focusing \| Opening → Done; plus Rejected | Not a `.note` file: a clear error. Already open: focus the existing window. |

`docs/state-machines.md` will be generated with a Mermaid diagram for each machine.

---

## 8. Security review checklist (built into design and CI)
1. **Untrusted `.note` files** (users share them):
   - check `application_id` and version
   - run `integrity_check` on open
   - set limits on row and blob sizes
   - validate content JSON against the ProseMirror schema when loaded; unknown nodes are dropped.
2. **XSS:**
   - Content is ProseMirror JSON rendered through the schema, never `innerHTML`.
   - Pasted HTML goes through ammonia in Rust, then the schema, then DOMPurify in the UI.
   - Strict CSP: `default-src 'self'; img-src 'self' note-asset: blob: data:; script-src 'self'; connect-src ipc: http://ipc.localhost; object-src 'none'`.
   - The UI makes no remote requests at all.
3. **Tauri capabilities:** least privilege. There is no `shell` plugin, and the `fs` plugin is not exposed to the UI. All file access goes through Rust commands that canonicalize paths and only use paths the user picked in a dialog or the configured data folder.
4. **Links:** `UrlOpener` only allows `http`, `https` and `mailto`. It blocks `javascript:`, `file:`, `data:`, UNC paths and custom protocols, and shows a confirmation dialog with the full URL. Internal `note://` links resolve only to IDs.
5. **Images:**
   - format detected from magic bytes, not the file extension
   - `image::Limits` on dimensions and memory, against decompression bombs
   - SVG is never treated as a raster image (it is pasted as text, or rejected)
   - EXIF is stripped from renditions.
6. **SQL / FTS:** only parameterized queries. FTS5 user input is quoted and escaped.
7. **Memory and panics:**
   - `#![forbid(unsafe_code)]` in our crates
   - clippy `unwrap_used`, `expect_used`, `panic` and `indexing_slicing` set to deny outside tests
   - a panic hook logs and writes the crash journal.
8. **Integrity:** exclusive locking, transactions, atomic settings writes, backups before migrations.
9. **Privacy:** logs **never contain note content** by default (titles and body are redacted as `len=…, hash=…`). Opt-in `NOTEBOOK_LOG_CONTENT=1` exists only in debug builds.
10. **Supply chain:** `cargo audit`, `cargo deny` (licenses and advisories), `npm audit`, lockfiles committed and pinned versions.
11. **Ongoing work:** fuzzing (format open, HTML sanitizer, image decoder), plus a `SECURITY.md` threat model updated with each feature.

---

## 9. Logging
- **Library:** `tracing` with `#[instrument]` spans on every command and service method. Spans record a duration, `notebook_id`, `page_id` and a correlation ID that is carried from the UI request into the backend.
- **Development:**
  - level `TRACE` for our crates and `INFO` for dependencies
  - pretty, coloured console output plus a rolling file in `logs/`
  - UI `console.*` calls and uncaught errors are forwarded through a `log_frontend` command
  - every state machine transition is logged as `from → event → to`
  - slow operations (over 100 ms) are logged at WARN.
- **Release:** `INFO`, JSON lines, daily rolling, 14 files kept. Logs can be opened from Help → "Open logs folder".
- **Override:** the `NOTEBOOK_LOG=…` environment variable uses `EnvFilter` syntax.

---

## 10. Testing strategy (regression gate: must stay green on every feature)
- **Gate command:** `cargo xtask ci` runs, in order:
  1. `fmt --check`
  2. `clippy -D warnings`
  3. unit and integration tests
  4. contract suites
  5. `proptest`
  6. `insta` snapshots
  7. `cargo-llvm-cov` (fails below 85% on domain/app, 75% overall)
  8. `cargo audit` / `cargo deny`
  9. `vitest`, `tsc --noEmit`, `eslint`
  10. end-to-end smoke tests.

  It also runs as a git pre-push hook and on CI (GitHub Actions, `windows-latest`, with Linux and macOS in a matrix to check portability).
- **Rule:** every feature PR adds tests in the catalogue below. Old fixture files are **never deleted**, so backward compatibility is checked forever.

**Test catalogue (initial, grows with features)**
- **DOM-\*** (domain): name validation, subpage depth ≤ 2, sort-key generation between any two keys, recycle-bin retention maths, tag toggling.
- **SM-\*** (state machines): exhaustive (state × event) tables for all 14 machines; proptest random event sequences that never panic and always end in a valid state.
- **FMT-\*** (format):
  - create → save → reopen round trip is identical (proptest over random notebooks)
  - wrong `application_id` is rejected
  - `VersionTooNew` opens read-only and leaves the file's bytes unchanged
  - a truncated or corrupt file goes to the Corrupt state
  - migrations from every golden fixture `fixtures/v1.note … vN.note`
  - a 2 GB chunked blob round-trips (ignored by default, nightly only)
  - orphan cleanup.
- **CON-\*** (contract): each port's suite runs against both the real adapter and the fake.
- **PASTE-\***:
  - plain text
  - HTML from Word, Chrome and Edge (snapshot tests)
  - URL becomes a link
  - PNG, JPEG, GIF, WebP and BMP
  - 100-megapixel image → renditions made, original preserved
  - decompression bomb rejected
  - SVG not treated as a raster image
  - remote `<img>` not fetched
  - `data:` image imported.
- **SEC-\***:
  - an XSS corpus (OWASP cheat sheet payloads) pasted and loaded from `.note` produces no script, event handler or `javascript:` URL
  - the link allowlist
  - path traversal in "save image as"
  - FTS injection strings
  - log redaction (asserts no content appears in captured logs).
- **SRCH-\***: ranking, snippets, deleted pages excluded, cancellation.
- **SAVE-\***: debounce timing (fake clock), retry and backoff, conflict on stale `rev`, crash-journal replay.
- **PLAT-\***: Documents folder resolution (including the OneDrive-redirected case), theme detection fake, single-instance forwarding.
- **UI-\*** (vitest): XState machines, ribbon commands, keyboard shortcuts, theme tokens' contrast ratio.
- **E2E-\*** (WebdriverIO + tauri-driver):
  - launch → create notebook → section → page → type → paste image → restart → content persists
  - dark mode toggle
  - search finds the page.
- **PERF-\*** (criterion, nightly): opening a notebook with 10k pages takes less than 500 ms; a 50 MB image paste finishes in less than 3 s; search over 10k pages takes less than 50 ms.
- **FUZZ-\***: `open_note_file`, `sanitize_html` and `decode_image`, each run for a fixed time in nightly CI.

---

## 11. Implementation milestones
1. **Foundation:** workspace, lints, `xtask ci`, tracing setup, Tauri shell with CSP and capabilities, icon, theme following the system, settings, Documents path.
2. **Domain + format:** entities, state machines 1, 2 and 12, SQLite adapter, migrations framework, contract suites, fixtures.
3. **Navigation UI:** notebooks, section groups, sections, pages and subpages with create, rename, delete, reorder and drag and drop; recycle bin.
4. **Editor:** TipTap canvas containers, rich text, lists, tables, autosave machine (3, 4), undo/redo.
5. **Clipboard and images:** paste pipeline (5, 6), sanitizer, `note-asset://` protocol, renditions, large-image streaming, URL auto-link and opener.
6. **Search and tags:** FTS5, Ctrl+E / Ctrl+F, tag pane.
7. **Hardening:** backups (13), crash recovery, file association and single instance (14), fuzzing, performance budgets, security checklist sign-off, MSI/NSIS installer.

Each milestone ends with `cargo xtask ci` passing and the new test IDs added to the catalogue.

---

## 12. Verification
- Run `cargo xtask ci` locally and in CI on Windows; it must pass completely.
- `cargo tauri dev`, then check by hand:
  - first launch creates `Documents\Notebook\My Notebook.note`
  - toggling the Windows theme (Settings → Personalization → Colors) switches the app live
  - pasting a Win+Shift+S screenshot, a large photo (over 50 MB), a web page selection and a URL all work
  - closing and reopening keeps everything
  - double-clicking a `.note` file in Explorer opens it in the running instance.
- Open a deliberately corrupted `.note` and a copy whose `user_version` was raised: each should show the right recovery dialog, and the original file's bytes should be unchanged.
- Check `%LOCALAPPDATA%\Notebook\logs\` for state-transition logs and confirm no note content appears in them.
